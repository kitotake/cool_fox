//! `LaunchEngine`: validate -> prepare -> warm -> launch -> monitor -> stop.
//!
//! It reproduces what `Play-VIctory.cmd` / `scripts/play*.ps1` do (environment, optional warm-up,
//! `victory run ... --execute`), but runs `victory.exe` directly: no PowerShell, no execution
//! policy, no shell string is ever built. The existing scripts are left untouched.

pub mod plan;
pub mod process;

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

pub use plan::{
    build_env, build_plan, main_args, EnvContext, IssueLevel, LaunchContext, LaunchPlan, LaunchRequest, PlanStep, StepKind,
    ValidationIssue, ValidationReport,
};
pub use process::{CommandSpec, ExitInfo, OutputLine, ProcessHandle, ProcessRunner, StdRunner};

use crate::env::EnvSource;
use crate::logs::{LogLevel, LogStore};
use crate::preset::{Action, LogTarget};
use crate::util::{format_utc, lock, now_unix};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LaunchState {
    Idle,
    Validating,
    Preparing,
    Warming,
    Launching,
    Running,
    Stopping,
    /// Ended because the user asked to stop it.
    Stopped,
    /// Ended by itself with exit code 0.
    Exited,
    Failed,
}

impl LaunchState {
    pub fn is_busy(self) -> bool {
        !matches!(self, LaunchState::Idle | LaunchState::Stopped | LaunchState::Exited | LaunchState::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Pending,
    Active,
    Done,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct StepInfo {
    pub label: String,
    pub state: StepState,
}

/// What the UI may show. Technical text stays in `technical_details` ("View technical details").
#[derive(Debug, Clone, Serialize)]
pub struct UserError {
    pub title: String,
    pub message: String,
    pub causes: Vec<String>,
    pub technical_details: String,
    /// UI buttons to offer: "view_logs", "run_diagnostics".
    pub actions: Vec<&'static str>,
}

impl UserError {
    fn from_issues(issues: &[ValidationIssue]) -> Self {
        UserError {
            title: "Unable to start CoolFox".into(),
            message: "CoolFox could not be started because something needs your attention.".into(),
            causes: issues.iter().map(|i| i.message.clone()).collect(),
            technical_details: issues.iter().map(|i| format!("[{}] {}", i.code, i.message)).collect::<Vec<_>>().join("\n"),
            actions: vec!["run_diagnostics", "view_logs"],
        }
    }
    fn spawn(program: &std::path::Path, e: &std::io::Error) -> Self {
        UserError {
            title: "Unable to start CoolFox".into(),
            message: "CoolFox could not be started.".into(),
            causes: vec!["Missing runtime files".into(), "Invalid configuration".into(), "Permission issue (for example an antivirus blocking victory.exe)".into()],
            technical_details: format!("spawning {}: {e}", program.display()),
            actions: vec!["view_logs", "run_diagnostics"],
        }
    }
    fn panicked(what: &str) -> Self {
        UserError {
            title: "CoolFox stopped unexpectedly".into(),
            message: "The launcher hit an internal error while running CoolFox. You can start it again.".into(),
            causes: vec!["A bug in the launcher".into()],
            technical_details: format!("internal error: {what}"),
            actions: vec!["view_logs", "run_diagnostics"],
        }
    }
    fn io(what: &str, e: &dyn std::fmt::Display) -> Self {
        UserError {
            title: "Unable to prepare CoolFox".into(),
            message: "The launcher could not prepare the files CoolFox needs.".into(),
            causes: vec!["A folder is read-only or protected".into(), "The disk is full or the path is invalid".into()],
            technical_details: format!("{what}: {e}"),
            actions: vec!["run_diagnostics", "view_logs"],
        }
    }
    fn warm_failed(code: Option<i32>) -> Self {
        UserError {
            title: "CoolFox could not prepare its pipelines".into(),
            message: "The warm-up step ended with an error, so the game was not started.".into(),
            causes: vec!["The pipeline cache may be damaged (clearing the cache can help)".into(), "A shader or driver problem".into()],
            technical_details: format!("`victory warm` exit code: {}", code.map(|c| c.to_string()).unwrap_or_else(|| "none".into())),
            actions: vec!["view_logs", "run_diagnostics"],
        }
    }
    fn crashed(code: Option<i32>) -> Self {
        UserError {
            title: "CoolFox stopped unexpectedly".into(),
            message: "The game ended with an error.".into(),
            causes: vec!["A graphics driver or device problem".into(), "Not enough memory".into(), "A setting that does not suit this machine (try the Safe preset)".into()],
            technical_details: format!("`victory run` exit code: {}", code.map(|c| c.to_string()).unwrap_or_else(|| "none".into())),
            actions: vec!["view_logs", "run_diagnostics"],
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LaunchStatus {
    pub state: LaunchState,
    pub current_step: Option<String>,
    pub steps: Vec<StepInfo>,
    pub game_id: Option<String>,
    pub preset_id: Option<String>,
    pub pid: Option<u32>,
    pub exit_code: Option<i32>,
    pub started_at: Option<u64>,
    pub error: Option<UserError>,
}

impl LaunchStatus {
    fn idle() -> Self {
        LaunchStatus { state: LaunchState::Idle, current_step: None, steps: vec![], game_id: None, preset_id: None, pid: None, exit_code: None, started_at: None, error: None }
    }
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub local_app_data: PathBuf,
    pub temp_dir: PathBuf,
    /// How often `run` polls the process.
    pub poll: Duration,
    /// How long a requested stop may take before the process is killed.
    pub grace: Duration,
}

impl EngineConfig {
    pub fn new(local_app_data: PathBuf, temp_dir: PathBuf) -> Self {
        Self { local_app_data, temp_dir, poll: Duration::from_millis(200), grace: Duration::from_secs(8) }
    }
}

struct Session {
    handle: Box<dyn ProcessHandle>,
    stop_deadline: Option<Instant>,
}

pub struct LaunchEngine {
    runner: Arc<dyn ProcessRunner>,
    env: Arc<dyn EnvSource>,
    logs: Arc<LogStore>,
    cfg: EngineConfig,
    status: Mutex<LaunchStatus>,
    stop_flag: AtomicBool,
    session: Mutex<Option<Session>>,
    sink: Mutex<Option<File>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarmOutcome {
    Done,
    Skipped,
    Stopped,
}

impl LaunchEngine {
    pub fn new(runner: Arc<dyn ProcessRunner>, env: Arc<dyn EnvSource>, logs: Arc<LogStore>, cfg: EngineConfig) -> Self {
        Self { runner, env, logs, cfg, status: Mutex::new(LaunchStatus::idle()), stop_flag: AtomicBool::new(false), session: Mutex::new(None), sink: Mutex::new(None) }
    }

    pub fn status(&self) -> LaunchStatus {
        lock(&self.status).clone()
    }

    fn update(&self, f: impl FnOnce(&mut LaunchStatus)) {
        f(&mut lock(&self.status));
    }

    fn set_state(&self, state: LaunchState, step: Option<&str>) {
        self.update(|s| {
            s.state = state;
            s.current_step = step.map(str::to_string);
        });
    }

    fn mark_step(&self, idx: usize, state: StepState) {
        self.update(|s| {
            if let Some(st) = s.steps.get_mut(idx) {
                st.state = state;
            }
        });
    }

    fn env_ctx(&self) -> EnvContext<'_> {
        EnvContext { local_app_data: &self.cfg.local_app_data, temp: &self.cfg.temp_dir }
    }

    // ------------------------------------------------------------------ validate

    /// Checks everything that can be checked without starting anything.
    pub fn validate(&self, ctx: &LaunchContext, req: &LaunchRequest) -> ValidationReport {
        match build_plan(ctx, req, self.env.as_ref(), &self.env_ctx()) {
            Ok(p) => ValidationReport { ok: true, errors: vec![], warnings: p.warnings },
            Err(errors) => ValidationReport { ok: false, errors, warnings: vec![] },
        }
    }

    // ------------------------------------------------------------------ prepare

    /// Builds the plan and does the small amount of preparation the scripts do: create the
    /// cache/data/log folders, refresh the Smooth Motion copy, open the log file.
    pub fn prepare(&self, ctx: &LaunchContext, req: &LaunchRequest) -> Result<LaunchPlan, UserError> {
        let plan = build_plan(ctx, req, self.env.as_ref(), &self.env_ctx()).map_err(|i| UserError::from_issues(&i))?;
        for dir in [&plan.paths.cache_dir.path, &plan.paths.data_dir.path].into_iter().flatten() {
            std::fs::create_dir_all(dir).map_err(|e| UserError::io(&format!("creating {}", dir.display()), &e))?;
        }
        if let Some((from, to)) = &plan.smooth_motion_copy {
            let stale = match (std::fs::metadata(from).and_then(|m| m.modified()), std::fs::metadata(to).and_then(|m| m.modified())) {
                (Ok(f), Ok(t)) => f > t,
                (_, Err(_)) => true,
                _ => false,
            };
            if stale {
                std::fs::copy(from, to).map_err(|e| UserError::io(&format!("copying {} to {}", from.display(), to.display()), &e))?;
                self.logs.launcher(LogLevel::Info, format!("Created {} for Smooth Motion", to.display()));
            }
        }
        *lock(&self.sink) = match (&plan.log_file, &plan.log_target) {
            (Some(path), Some(target)) => Some(open_sink(path, target).map_err(|e| UserError::io(&format!("opening {}", path.display()), &e))?),
            _ => None,
        };
        Ok(plan)
    }

    // ------------------------------------------------------------------ process plumbing

    fn spec(&self, plan: &LaunchPlan, step: &PlanStep) -> CommandSpec {
        CommandSpec { program: step.program.clone(), args: step.args.clone(), cwd: plan.cwd.clone(), env: plan.env.clone() }
    }

    fn pump(&self, h: &mut dyn ProcessHandle) {
        for line in h.drain_output() {
            self.logs.coolfox_line(&line.text);
            if let Some(f) = lock(&self.sink).as_mut() {
                let _ = writeln!(f, "{}", line.text);
            }
        }
    }

    // ------------------------------------------------------------------ warm

    /// Runs the warm-up step if the plan has one (blocks until it ends or a stop is requested).
    pub fn warm(&self, plan: &LaunchPlan) -> Result<WarmOutcome, UserError> {
        let Some(step) = plan.steps.iter().find(|s| s.kind == StepKind::Warm) else { return Ok(WarmOutcome::Skipped) };
        self.logs.launcher(LogLevel::Info, format!("Warming pipelines: {} {}", step.program.display(), step.args.join(" ")));
        let mut h = self.runner.spawn(&self.spec(plan, step)).map_err(|e| UserError::spawn(&step.program, &e))?;
        let mut stop_deadline: Option<Instant> = None;
        loop {
            self.pump(h.as_mut());
            if self.stop_flag.load(Ordering::SeqCst) && stop_deadline.is_none() {
                let _ = h.request_stop();
                stop_deadline = Some(Instant::now() + self.cfg.grace);
            }
            if stop_deadline.map(|d| Instant::now() >= d).unwrap_or(false) {
                let _ = h.kill();
            }
            match h.try_wait() {
                Ok(Some(exit)) => {
                    self.pump(h.as_mut());
                    return if stop_deadline.is_some() {
                        Ok(WarmOutcome::Stopped)
                    } else if exit.success() {
                        Ok(WarmOutcome::Done)
                    } else {
                        Err(UserError::warm_failed(exit.code))
                    };
                }
                Ok(None) => std::thread::sleep(self.cfg.poll),
                Err(e) => return Err(UserError::io("waiting for the warm-up", &e)),
            }
        }
    }

    // ------------------------------------------------------------------ launch

    pub fn launch(&self, plan: &LaunchPlan) -> Result<(), UserError> {
        let step = plan.steps.iter().find(|s| s.kind == StepKind::Main).expect("every plan has a main step");
        self.logs.launcher(LogLevel::Info, format!("Starting: {} {}", step.program.display(), step.args.join(" ")));
        let handle = self.runner.spawn(&self.spec(plan, step)).map_err(|e| UserError::spawn(&step.program, &e))?;
        let pid = handle.id();
        *lock(&self.session) = Some(Session { handle, stop_deadline: None });
        self.update(|s| {
            s.state = LaunchState::Running;
            s.current_step = Some(if plan.action == Action::Run { "Running".into() } else { "Precompiling shaders".into() });
            s.pid = pid;
            s.started_at = Some(now_unix());
        });
        Ok(())
    }

    // ------------------------------------------------------------------ monitor / stop

    /// One polling pass: forwards output, applies a pending stop, detects exit.
    pub fn monitor(&self) -> LaunchStatus {
        let mut guard = lock(&self.session);
        let Some(sess) = guard.as_mut() else { return self.status() };
        self.pump(sess.handle.as_mut());

        if self.stop_flag.load(Ordering::SeqCst) && sess.stop_deadline.is_none() {
            begin_stop(sess, &self.cfg, &self.logs);
            self.set_state(LaunchState::Stopping, Some("Stopping"));
        }
        if sess.stop_deadline.map(|d| Instant::now() >= d).unwrap_or(false) {
            self.logs.launcher(LogLevel::Warning, "CoolFox did not close in time; ending the process");
            let _ = sess.handle.kill();
            sess.stop_deadline = Some(Instant::now() + Duration::from_secs(3600));
        }
        match sess.handle.try_wait() {
            Ok(None) => {}
            Ok(Some(exit)) => {
                self.pump(sess.handle.as_mut());
                let stopping = self.stop_flag.load(Ordering::SeqCst);
                *guard = None;
                self.finish(exit, stopping);
            }
            Err(e) => {
                *guard = None;
                self.fail(UserError::io("monitoring CoolFox", &e));
            }
        }
        drop(guard);
        self.status()
    }

    fn finish(&self, exit: ExitInfo, stopped_by_user: bool) {
        *lock(&self.sink) = None;
        if stopped_by_user {
            self.logs.launcher(LogLevel::Info, "CoolFox was stopped");
            self.update(|s| {
                s.state = LaunchState::Stopped;
                s.current_step = None;
                s.exit_code = exit.code;
                s.pid = None;
            });
        } else if exit.success() {
            self.logs.launcher(LogLevel::Success, "CoolFox finished");
            self.update(|s| {
                s.state = LaunchState::Exited;
                s.current_step = None;
                s.exit_code = exit.code;
                s.pid = None;
                if let Some(last) = s.steps.last_mut() {
                    last.state = StepState::Done;
                }
            });
        } else {
            self.logs.launcher(LogLevel::Error, format!("CoolFox ended with an error (exit code {:?})", exit.code));
            self.update(|s| s.exit_code = exit.code);
            self.fail(UserError::crashed(exit.code));
        }
    }

    fn fail(&self, err: UserError) {
        *lock(&self.sink) = None;
        self.logs.launcher(LogLevel::Error, format!("{}: {}", err.title, err.technical_details));
        self.update(|s| {
            s.state = LaunchState::Failed;
            s.current_step = None;
            s.pid = None;
            for st in s.steps.iter_mut().filter(|st| st.state == StepState::Active) {
                st.state = StepState::Failed;
            }
            s.error = Some(err);
        });
    }

    /// Asks for a clean stop (close request, then a forced end after `grace`).
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let mut guard = lock(&self.session);
        if let Some(sess) = guard.as_mut() {
            if sess.stop_deadline.is_none() {
                begin_stop(sess, &self.cfg, &self.logs);
                self.set_state(LaunchState::Stopping, Some("Stopping"));
            }
        }
    }

    // ------------------------------------------------------------------ whole session

    /// Reserves the engine for a session (state -> Validating). `false` if one is already active.
    /// The API calls this synchronously, then runs `run_reserved` on a thread, so the status
    /// the UI reads right after "Launch" is never a stale `Idle`.
    pub fn begin(&self, game_id: &str, preset_id: &str) -> bool {
        let mut s = lock(&self.status);
        if s.state.is_busy() {
            return false;
        }
        *s = LaunchStatus::idle();
        s.state = LaunchState::Validating;
        s.current_step = Some("Checking configuration".into());
        s.game_id = Some(game_id.to_string());
        s.preset_id = Some(preset_id.to_string());
        s.steps = ["Configuration checked", "Runtime prepared", "Game launched"].iter().map(|l| StepInfo { label: (*l).into(), state: StepState::Pending }).collect();
        s.steps[0].state = StepState::Active;
        self.stop_flag.store(false, Ordering::SeqCst);
        true
    }

    /// begin + run_reserved. Blocking; returns the final status (or the current one if busy).
    pub fn run(&self, ctx: &LaunchContext, req: &LaunchRequest) -> LaunchStatus {
        if !self.begin(&req.game.id, &req.preset_id) {
            return self.status();
        }
        self.run_reserved(ctx, req)
    }

    /// `run_reserved` for a thread nobody joins; see [`LaunchEngine::contain_panic`].
    pub fn run_detached(&self, ctx: &LaunchContext, req: &LaunchRequest) {
        self.contain_panic(|| self.run_reserved(ctx, req));
    }

    /// Runs `session` (a `run_reserved`). A panic inside it would leave the status busy for good,
    /// so that no launch could start again, and a game it had started running; it is caught
    /// instead, the game is asked to stop, and the session ends as a failure that says so.
    fn contain_panic(&self, session: impl FnOnce() -> LaunchStatus) {
        if let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(session)) {
            let what = payload
                .downcast_ref::<&str>()
                .map(|t| (*t).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a panic with no message".into());
            self.stop();
            self.fail(UserError::panicked(&what));
        }
    }

    /// validate -> prepare -> warm -> launch -> monitor until the process ends (after `begin`).
    pub fn run_reserved(&self, ctx: &LaunchContext, req: &LaunchRequest) -> LaunchStatus {
        self.logs.launcher(LogLevel::Info, format!("Launching \"{}\" with preset {}", req.game.name, req.preset_id));

        let report = self.validate(ctx, req);
        if !report.ok {
            self.fail(UserError::from_issues(&report.errors));
            return self.status();
        }
        self.mark_step(0, StepState::Done);
        self.mark_step(1, StepState::Active);
        self.set_state(LaunchState::Preparing, Some("Preparing CoolFox"));
        let plan = match self.prepare(ctx, req) {
            Ok(p) => p,
            Err(e) => {
                self.fail(e);
                return self.status();
            }
        };
        for w in &plan.warnings {
            self.logs.launcher(LogLevel::Warning, w.message.clone());
        }
        let has_warm = plan.steps.iter().any(|s| s.kind == StepKind::Warm);
        if has_warm {
            self.update(|s| s.steps.insert(2, StepInfo { label: "Pipelines warmed".into(), state: StepState::Pending }));
        }
        if plan.action == Action::PrecompileShaders {
            self.update(|s| {
                if let Some(l) = s.steps.last_mut() {
                    l.label = "Shaders precompiled".into();
                }
            });
        }
        let last = self.status().steps.len() - 1;
        self.mark_step(1, StepState::Done);

        if has_warm {
            self.mark_step(2, StepState::Active);
            self.set_state(LaunchState::Warming, Some("Warming pipelines"));
            match self.warm(&plan) {
                Ok(WarmOutcome::Stopped) => {
                    self.set_state(LaunchState::Stopped, None);
                    *lock(&self.sink) = None;
                    return self.status();
                }
                Ok(_) => self.mark_step(2, StepState::Done),
                Err(e) => {
                    self.fail(e);
                    return self.status();
                }
            }
        }
        if self.stop_flag.load(Ordering::SeqCst) {
            self.set_state(LaunchState::Stopped, None);
            return self.status();
        }
        self.mark_step(last, StepState::Active);
        self.set_state(LaunchState::Launching, Some("Launching"));
        if let Err(e) = self.launch(&plan) {
            self.fail(e);
            return self.status();
        }
        loop {
            let s = self.monitor();
            if !s.state.is_busy() {
                return s;
            }
            std::thread::sleep(self.cfg.poll);
        }
    }
}

fn begin_stop(sess: &mut Session, cfg: &EngineConfig, logs: &LogStore) {
    logs.launcher(LogLevel::Info, "Asking CoolFox to close");
    let _ = sess.handle.request_stop();
    sess.stop_deadline = Some(Instant::now() + cfg.grace);
}

fn open_sink(path: &std::path::Path, target: &LogTarget) -> std::io::Result<File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match target {
        LogTarget::CheckoutFile { .. } => {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
            writeln!(f, "===== {} UTC =====", format_utc(now_unix()))?;
            Ok(f)
        }
        LogTarget::TempFile { .. } => File::create(path),
    }
}

#[cfg(test)]
mod tests {
    use super::process::mock::{MockRunner, Script};
    use super::*;
    use crate::coolfox::CoolFoxInstall;
    use crate::env::MapEnv;
    use crate::settings::{GameProfile, LauncherSettings};
    use crate::util::testutil::TempDir;

    struct Fx {
        t: TempDir,
        ctx: LaunchContext,
        req: LaunchRequest,
    }

    fn fx(preset: &str) -> Fx {
        let t = TempDir::new();
        t.file("repo/Play-VIctory.cmd", "");
        t.file("repo/target/release/victory.exe", "x");
        t.file("repo/target/diag/victory.exe", "x");
        let exe = t.file("game/game_scarlett_master.exe", "x");
        let install = CoolFoxInstall::detect(&t.path().join("repo")).unwrap();
        let game = GameProfile { id: "g".into(), name: "My Game".into(), executable: exe, directory: t.path().join("game"), ..Default::default() };
        Fx { ctx: LaunchContext { install, toml: None, toml_error: None, settings: LauncherSettings::default() }, req: LaunchRequest { game, preset_id: preset.into() }, t }
    }

    fn engine(f: &Fx, scripts: Vec<Script>, grace_ms: u64) -> (Arc<LaunchEngine>, Arc<MockRunner>, Arc<LogStore>) {
        let runner = Arc::new(MockRunner::new(scripts));
        let logs = Arc::new(LogStore::new(500, None));
        let mut cfg = EngineConfig::new(f.t.path().join("lad"), f.t.path().join("tmp"));
        cfg.poll = Duration::from_millis(1);
        cfg.grace = Duration::from_millis(grace_ms);
        let e = Arc::new(LaunchEngine::new(runner.clone(), Arc::new(MapEnv::default()), logs.clone(), cfg));
        (e, runner, logs)
    }

    fn wait_running(e: &LaunchEngine) {
        for _ in 0..3000 {
            match e.status().state {
                LaunchState::Running => return,
                LaunchState::Failed => panic!("launch failed: {:?}", e.status().error),
                _ => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        panic!("never reached Running");
    }

    #[test]
    fn normal_session_warms_then_launches_and_ends_cleanly() {
        let f = fx("pareto-residency");
        f.t.file("lad/VIctory/cache-pareto/pipelines/known-pipelines.bin", "b");
        let (e, runner, logs) = engine(&f, vec![Script::default().lines(&["warmed 12 pipelines"]), Script { polls_before_exit: 3, ..Script::default().lines(&["INFO frame 1", "WARN slow frame"]) }], 50);
        let s = e.run(&f.ctx, &f.req);
        assert_eq!(s.state, LaunchState::Exited);
        assert_eq!(s.exit_code, Some(0));
        assert!(s.steps.iter().all(|st| st.state == StepState::Done), "{:?}", s.steps);
        let spawned = runner.spawned.lock().unwrap();
        assert_eq!(spawned.len(), 2);
        assert_eq!(spawned[0].args[0], "warm");
        assert_eq!(spawned[1].args[0], "run");
        assert_eq!(spawned[1].cwd, f.ctx.install.root);
        assert_eq!(spawned[1].env["VICTORY_GAME_DIR"], f.t.path().join("game").to_string_lossy());
        let texts: Vec<_> = logs.entries_after(0).into_iter().map(|e| (e.text, e.level)).collect();
        assert!(texts.iter().any(|(t, l)| t == "WARN slow frame" && *l == LogLevel::Warning));
        assert!(f.t.path().join("lad/VIctory/cache-pareto").is_dir() && f.t.path().join("lad/VIctory/data-pareto").is_dir());
    }

    #[test]
    fn nonzero_exit_becomes_a_friendly_error_with_technical_details_apart() {
        let f = fx("safe");
        let (e, _, _) = engine(&f, vec![Script::default().exits_with(1)], 50);
        let s = e.run(&f.ctx, &f.req);
        assert_eq!(s.state, LaunchState::Failed);
        assert_eq!(s.exit_code, Some(1));
        let err = s.error.unwrap();
        assert_eq!(err.title, "CoolFox stopped unexpectedly");
        assert!(!err.message.contains("exit code") && err.technical_details.contains("exit code: 1"));
        assert!(err.actions.contains(&"view_logs") && err.actions.contains(&"run_diagnostics"));
    }

    #[test]
    fn failed_warm_up_prevents_the_game_from_starting() {
        let f = fx("pareto-residency");
        f.t.file("lad/VIctory/cache-pareto/pipelines/known-pipelines.bin", "b");
        let (e, runner, _) = engine(&f, vec![Script::default().exits_with(2)], 50);
        let s = e.run(&f.ctx, &f.req);
        assert_eq!(s.state, LaunchState::Failed);
        assert_eq!(runner.spawned.lock().unwrap().len(), 1);
        assert_eq!(s.error.unwrap().title, "CoolFox could not prepare its pipelines");
    }

    #[test]
    fn spawn_failure_lists_possible_causes() {
        let f = fx("safe");
        let (e, _, _) = engine(&f, vec![Script { spawn_error: Some(std::io::ErrorKind::PermissionDenied), ..Default::default() }], 50);
        let s = e.run(&f.ctx, &f.req);
        assert_eq!(s.state, LaunchState::Failed);
        let err = s.error.unwrap();
        assert_eq!(err.title, "Unable to start CoolFox");
        assert!(err.causes.iter().any(|c| c.contains("Permission")));
        assert!(err.technical_details.contains("mock spawn failure"));
    }

    #[test]
    fn invalid_request_never_spawns_anything() {
        let mut f = fx("safe");
        f.req.game.executable = f.t.path().join("game/nope.exe");
        let (e, runner, _) = engine(&f, vec![], 50);
        let s = e.run(&f.ctx, &f.req);
        assert_eq!(s.state, LaunchState::Failed);
        assert!(runner.spawned.lock().unwrap().is_empty());
        assert!(!e.validate(&f.ctx, &f.req).ok);
    }

    #[test]
    fn stop_closes_gracefully_without_killing() {
        let f = fx("safe");
        let (e, runner, _) = engine(&f, vec![Script::default().runs_until_stopped()], 2000);
        let (e2, ctx, req) = (e.clone(), f.ctx.clone(), f.req.clone());
        let th = std::thread::spawn(move || e2.run(&ctx, &req));
        wait_running(&e);
        e.stop();
        let s = th.join().unwrap();
        assert_eq!(s.state, LaunchState::Stopped);
        assert!(s.error.is_none());
        let ev = runner.events.lock().unwrap();
        assert!(ev.contains(&"request_stop".to_string()) && !ev.contains(&"kill".to_string()), "{ev:?}");
    }

    #[test]
    fn a_process_that_ignores_the_stop_request_is_killed_after_the_grace_period() {
        let f = fx("safe");
        let (e, runner, _) = engine(&f, vec![Script { ignore_stop_request: true, ..Script::default().runs_until_stopped() }], 20);
        let (e2, ctx, req) = (e.clone(), f.ctx.clone(), f.req.clone());
        let th = std::thread::spawn(move || e2.run(&ctx, &req));
        wait_running(&e);
        e.stop();
        assert_eq!(th.join().unwrap().state, LaunchState::Stopped);
        assert_eq!(*runner.events.lock().unwrap(), ["request_stop", "kill"]);
    }

    #[test]
    fn a_second_launch_while_busy_is_ignored() {
        let f = fx("safe");
        let (e, runner, _) = engine(&f, vec![Script::default().runs_until_stopped()], 2000);
        let (e2, ctx, req) = (e.clone(), f.ctx.clone(), f.req.clone());
        let th = std::thread::spawn(move || e2.run(&ctx, &req));
        wait_running(&e);
        assert_eq!(e.run(&f.ctx, &f.req).state, LaunchState::Running);
        assert_eq!(runner.spawned.lock().unwrap().len(), 1);
        e.stop();
        th.join().unwrap();
    }

    #[test]
    fn measure_appends_to_debugs_log_with_a_header_and_the_output() {
        let f = fx("measure");
        let (e, _, _) = engine(&f, vec![Script::default().lines(&["frame 1: 48 ms"])], 50);
        assert_eq!(e.run(&f.ctx, &f.req).state, LaunchState::Exited);
        let text = std::fs::read_to_string(f.ctx.install.root.join("debugs/victory-measure.log")).unwrap();
        assert!(text.starts_with("===== ") && text.contains("frame 1: 48 ms"));
        // A second run appends rather than truncating.
        let (e, _, _) = engine(&f, vec![Script::default().lines(&["frame 2"])], 50);
        e.run(&f.ctx, &f.req);
        let text = std::fs::read_to_string(f.ctx.install.root.join("debugs/victory-measure.log")).unwrap();
        assert!(text.contains("frame 1: 48 ms") && text.contains("frame 2"));
    }

    #[test]
    fn nvidia_prepare_creates_the_smooth_motion_copy_and_runs_it() {
        let f = fx("nvidia");
        let (e, runner, _) = engine(&f, vec![Script::default()], 50);
        assert_eq!(e.run(&f.ctx, &f.req).state, LaunchState::Exited);
        assert!(f.t.path().join("repo/target/diag/victory_sm.exe").is_file());
        assert!(runner.spawned.lock().unwrap()[0].program.ends_with("victory_sm.exe"));
    }

    #[test]
    fn shaders_preset_precompiles_and_ends_without_a_game_window() {
        let f = fx("shaders");
        let (e, runner, _) = engine(&f, vec![Script::default()], 50);
        let s = e.run(&f.ctx, &f.req);
        assert_eq!(s.state, LaunchState::Exited);
        assert_eq!(s.steps.last().unwrap().label, "Shaders precompiled");
        assert_eq!(runner.spawned.lock().unwrap()[0].args[0], "shaders");
    }

    #[test]
    fn a_poisoned_lock_does_not_take_the_engine_down() {
        let f = fx("safe");
        let (e, _, _) = engine(&f, vec![], 50);
        let e2 = e.clone();
        let _ = std::thread::spawn(move || {
            let _held = e2.status.lock().unwrap();
            panic!("a panic with the status lock held");
        })
        .join();
        assert!(e.status.is_poisoned());
        assert_eq!(e.status().state, LaunchState::Idle);
        assert!(e.begin("g", "safe"), "a launch can still be reserved");
    }

    #[test]
    fn a_panic_in_a_session_thread_ends_the_session_as_a_failure() {
        let f = fx("safe");
        let (e, _, logs) = engine(&f, vec![], 50);
        assert!(e.begin("g", "safe"));
        e.contain_panic(|| panic!("a bug in a session"));
        let s = e.status();
        assert_eq!(s.state, LaunchState::Failed);
        assert!(!s.state.is_busy());
        let err = s.error.expect("the failure carries an error");
        assert!(err.technical_details.contains("a bug in a session"), "{err:?}");
        assert!(logs.entries_after(0).iter().any(|l| l.level == LogLevel::Error));
        assert!(e.begin("g", "safe"), "a new launch can start");
    }
}
