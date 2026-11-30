//! Turns (preset + game + settings + environment) into a `LaunchPlan`: the exact programs,
//! arguments, environment and working directory. Pure apart from reading the file system to
//! check what exists; nothing is written or started here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::coolfox::{check_game_exe, ensure_outside_repo, CoolFoxInstall, GameExeCheck, ResolvedRunner, GAME_EXE_NAME};
use crate::env::{EnvSource, MapEnv};
use crate::paths::{resolve_paths, ResolvedPaths};
use crate::preset::{self, Action, Cwd, EnvMode, EnvSpec, Inherit, LogTarget, Preset, KEPT_PATH_VARS};
use crate::settings::{validate_env_key, GameProfile, LauncherSettings};
use crate::util::expand_placeholders;
use crate::victory_toml::VictoryToml;

/// Owned inputs of a launch (so a session can run on its own thread).
#[derive(Debug, Clone)]
pub struct LaunchContext {
    pub install: CoolFoxInstall,
    pub toml: Option<VictoryToml>,
    /// Set when victory.toml exists but does not parse.
    pub toml_error: Option<String>,
    pub settings: LauncherSettings,
}

#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub game: GameProfile,
    pub preset_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IssueLevel {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationIssue {
    pub code: &'static str,
    pub level: IssueLevel,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationReport {
    pub ok: bool,
    pub errors: Vec<ValidationIssue>,
    pub warnings: Vec<ValidationIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepKind {
    Warm,
    Main,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanStep {
    pub kind: StepKind,
    pub label: String,
    pub program: PathBuf,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LaunchPlan {
    pub preset_id: String,
    pub preset_name: String,
    pub experimental: bool,
    pub action: Action,
    pub game_id: String,
    pub runner: ResolvedRunner,
    /// `(from, to)`: copy victory.exe to victory_sm.exe before launching (nvidia preset).
    pub smooth_motion_copy: Option<(PathBuf, PathBuf)>,
    pub steps: Vec<PlanStep>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub paths: ResolvedPaths,
    pub log_target: Option<LogTarget>,
    pub log_file: Option<PathBuf>,
    pub warnings: Vec<ValidationIssue>,
}

pub struct EnvContext<'a> {
    pub local_app_data: &'a Path,
    pub temp: &'a Path,
}

/// Applies a preset's `EnvSpec` to a base environment, with the scripts' own semantics.
pub fn build_env(spec: &EnvSpec, base: &dyn EnvSource, ctx: &EnvContext, read_file: &dyn Fn(&str) -> Option<String>) -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = base.all().into_iter().filter(|(_, v)| !v.is_empty()).collect();
    if spec.inherit == Inherit::ClearVictoryExceptPaths {
        env.retain(|k, _| !k.to_ascii_uppercase().starts_with("VICTORY_") || KEPT_PATH_VARS.contains(&k.to_ascii_uppercase().as_str()));
    }
    for k in &spec.unset {
        env.remove(k);
    }
    for v in &spec.vars {
        let apply = match &v.mode {
            EnvMode::Force => true,
            EnvMode::IfUnset => !env.contains_key(&v.key),
            EnvMode::IfUnsetAndNot(other) => !env.contains_key(&v.key) && !env.contains_key(other),
        };
        if apply {
            env.insert(v.key.clone(), expand_placeholders(&v.value, ctx.local_app_data, ctx.temp));
        }
    }
    for f in &spec.from_files {
        if let Some(content) = read_file(&f.file).map(|c| c.trim().to_string()).filter(|c| !c.is_empty()) {
            env.insert(f.key.clone(), content);
        }
    }
    env
}

/// `victory` arguments for the main step. Title arguments go after `--`, one argv entry each.
pub fn main_args(preset: &Preset, game_exe: &Path, game_dir: &Path, title_args: &[String]) -> Vec<String> {
    match preset.arguments.action {
        Action::Run => {
            let mut a = vec!["run".to_string(), game_exe.to_string_lossy().into_owned(), "--execute".into()];
            if let Some(c) = preset.arguments.console {
                a.push("--console".into());
                a.push(c.as_arg().into());
            }
            if !title_args.is_empty() {
                a.push("--".into());
                a.extend(title_args.iter().cloned());
            }
            a
        }
        Action::PrecompileShaders => vec!["shaders".into(), game_dir.to_string_lossy().into_owned()],
    }
}

fn issue(code: &'static str, level: IssueLevel, message: impl Into<String>) -> ValidationIssue {
    ValidationIssue { code, level, message: message.into() }
}

/// Preset environment, then the launcher's explicit overrides (all forced).
fn compose_env(
    ctx: &LaunchContext,
    game: &GameProfile,
    game_dir: &Path,
    preset: &Preset,
    base: &dyn EnvSource,
    dirs: &EnvContext,
) -> (BTreeMap<String, String>, Vec<ValidationIssue>) {
    let root = &ctx.install.root;
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).ok();
    let mut env = build_env(&preset.environment, base, dirs, &read);
    let mut issues = vec![];
    env.insert("VICTORY_GAME_DIR".into(), game_dir.to_string_lossy().into_owned());
    if let Some(c) = &ctx.settings.cache_dir {
        env.insert("VICTORY_CACHE_DIR".into(), c.to_string_lossy().into_owned());
    }
    if let Some(d) = &ctx.settings.data_dir {
        env.insert("VICTORY_DATA_DIR".into(), d.to_string_lossy().into_owned());
    }
    for (k, v) in &game.environment {
        match validate_env_key(k) {
            Ok(()) => {
                env.insert(k.clone(), v.clone());
            }
            Err(e) => issues.push(issue("env_not_allowed", IssueLevel::Error, e.to_string())),
        }
    }
    (env, issues)
}

/// The cache/data/game folders a launch of `game` with `preset_id` would use (no validation).
pub fn effective_paths(ctx: &LaunchContext, game: &GameProfile, preset_id: &str, base: &dyn EnvSource, dirs: &EnvContext) -> Option<ResolvedPaths> {
    let preset = preset::preset(preset_id, &game.settings.preset_options)?;
    let game_dir = game.executable.parent().map(Path::to_path_buf).unwrap_or_else(|| game.directory.clone());
    let (env, _) = compose_env(ctx, game, &game_dir, &preset, base, dirs);
    Some(resolve_paths(&MapEnv(env), ctx.toml.as_ref(), dirs.local_app_data))
}

pub fn build_plan(
    ctx: &LaunchContext,
    req: &LaunchRequest,
    base: &dyn EnvSource,
    dirs: &EnvContext,
) -> Result<LaunchPlan, Vec<ValidationIssue>> {
    let mut errors: Vec<ValidationIssue> = vec![];
    let mut warnings: Vec<ValidationIssue> = vec![];
    let game = &req.game;
    let root = &ctx.install.root;

    let preset = preset::preset(&req.preset_id, &game.settings.preset_options);
    if preset.is_none() {
        errors.push(issue("unknown_preset", IssueLevel::Error, format!("\"{}\" is not a CoolFox preset", req.preset_id)));
    }
    if let Some(e) = &ctx.toml_error {
        errors.push(issue("config_invalid", IssueLevel::Error, format!("victory.toml is not valid: {e}")));
    }
    if let Err(e) = game.validate() {
        errors.push(issue("game_invalid", IssueLevel::Error, e.to_string()));
    }
    match check_game_exe(&game.executable) {
        GameExeCheck::Valid => {}
        GameExeCheck::Missing => errors.push(issue("game_exe_missing", IssueLevel::Error, format!("The game executable could not be found: {}", game.executable.display()))),
        GameExeCheck::NotAFile => errors.push(issue("game_exe_missing", IssueLevel::Error, format!("{} is not a file", game.executable.display()))),
        GameExeCheck::WrongName { found } => errors.push(issue("game_exe_name", IssueLevel::Error, format!("CoolFox needs {GAME_EXE_NAME}, but the file is called {found}"))),
    }
    let game_dir = game.executable.parent().map(Path::to_path_buf).unwrap_or_else(|| game.directory.clone());
    if let Err(e) = ensure_outside_repo(&game_dir, root) {
        errors.push(issue("game_inside_repo", IssueLevel::Error, e.to_string()));
    }
    let Some(preset) = preset else { return Err(errors) };

    let runner = match ctx.install.resolve_runner(base, &preset.runner) {
        Ok(r) => Some(r),
        Err(tried) => {
            let list = tried.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("; ");
            errors.push(issue("runner_missing", IssueLevel::Error, format!("victory.exe was not found (looked in: {list})")));
            None
        }
    };

    let (env, env_issues) = compose_env(ctx, game, &game_dir, &preset, base, dirs);
    errors.extend(env_issues);
    let paths = resolve_paths(&MapEnv(env.clone()), ctx.toml.as_ref(), dirs.local_app_data);
    for (code, label, p) in [("cache_inside_repo", "cache", &paths.cache_dir.path), ("data_inside_repo", "data", &paths.data_dir.path)] {
        if let Some(p) = p {
            if let Err(e) = ensure_outside_repo(p, root) {
                errors.push(issue(code, IssueLevel::Error, format!("The {label} folder is not allowed: {e}")));
            }
        }
    }
    if preset.experimental() {
        warnings.push(issue("experimental", IssueLevel::Warning, format!("Preset \"{}\" is {:?}: {}", preset.id, preset.stability, preset.source.note)));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let runner = runner.expect("runner resolved when there are no errors");

    // nvidia: a copy named victory_sm.exe is what actually runs.
    let (exec_path, smooth) = if preset.smooth_motion_copy {
        let to = runner.path.with_file_name("victory_sm.exe");
        (to.clone(), Some((runner.path.clone(), to)))
    } else {
        (runner.path.clone(), None)
    };

    let cwd = match preset.cwd {
        Cwd::CheckoutRoot => root.clone(),
        Cwd::RunnerDir => runner.path.parent().map(Path::to_path_buf).unwrap_or_else(|| root.clone()),
    };

    let mut steps = vec![];
    if let (Some(w), Action::Run) = (&preset.warm, preset.arguments.action) {
        // Same condition as the scripts: warm only when a previous run recorded a pipeline book.
        let book = paths.cache_dir.path.as_ref().map(|c| c.join("pipelines").join("known-pipelines.bin"));
        if book.map(|b| b.is_file()).unwrap_or(false) {
            steps.push(PlanStep {
                kind: StepKind::Warm,
                label: "Warming previously used pipelines".into(),
                program: exec_path.clone(),
                args: vec!["warm".into(), "--used".into(), "--jobs".into(), w.jobs.to_string()],
            });
        }
    }
    steps.push(PlanStep {
        kind: StepKind::Main,
        label: if preset.arguments.action == Action::Run { "Launching the game".into() } else { "Precompiling shaders".into() },
        program: exec_path,
        args: main_args(&preset, &game.executable, &game_dir, &game.arguments),
    });

    let log_file = preset.log_target.as_ref().map(|t| match t {
        LogTarget::CheckoutFile { rel } => root.join(rel),
        LogTarget::TempFile { name } => dirs.temp.join(name),
    });

    Ok(LaunchPlan {
        preset_id: preset.id.clone(),
        preset_name: preset.name.clone(),
        experimental: preset.experimental(),
        action: preset.arguments.action,
        game_id: game.id.clone(),
        runner,
        smooth_motion_copy: smooth,
        steps,
        cwd,
        env,
        paths,
        log_target: preset.log_target.clone(),
        log_file,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::MapEnv;
    use crate::preset::{FileEnv, PresetOptions};
    use crate::util::testutil::TempDir;

    struct Fx {
        t: TempDir,
        ctx: LaunchContext,
        game: GameProfile,
    }

    fn fx() -> Fx {
        let t = TempDir::new();
        t.file("repo/Play-VIctory.cmd", "");
        t.file("repo/target/release/victory.exe", "x");
        t.file("repo/target/diag/victory.exe", "x");
        let exe = t.file("game/game_scarlett_master.exe", "x");
        let install = CoolFoxInstall::detect(&t.path().join("repo")).unwrap();
        let game = GameProfile { id: "g".into(), name: "G".into(), executable: exe, directory: t.path().join("game"), ..Default::default() };
        Fx { t, ctx: LaunchContext { install, toml: None, toml_error: None, settings: LauncherSettings::default() }, game }
    }

    fn plan(f: &Fx, preset: &str, env: &MapEnv) -> Result<LaunchPlan, Vec<ValidationIssue>> {
        let lad = f.t.path().join("lad");
        let tmp = f.t.path().join("tmp");
        build_plan(&f.ctx, &LaunchRequest { game: f.game.clone(), preset_id: preset.into() }, env, &EnvContext { local_app_data: &lad, temp: &tmp })
    }

    #[test]
    fn pareto_plan_matches_play_victory_cmd() {
        let f = fx();
        let p = plan(&f, "pareto-residency", &MapEnv::default()).unwrap();
        let main = p.steps.last().unwrap();
        assert_eq!(main.args[0], "run");
        assert_eq!(&main.args[2..], ["--execute", "--console", "series-s"]);
        assert_eq!(p.steps.len(), 1, "no warm step without a pipeline book");
        assert_eq!(p.cwd, f.ctx.install.root);
        assert_eq!(p.env["VICTORY_GAME_DIR"], f.t.path().join("game").to_string_lossy());
        assert_eq!(p.env["VICTORY_JOIN_PARTS"], "8");
        assert_eq!(p.env["VICTORY_LOG"], "warn");
        assert_eq!(p.paths.cache_dir.path.as_ref().unwrap(), &f.t.path().join("lad/VIctory/cache-pareto"));
        assert!(p.runner.path.ends_with("target/release/victory.exe"));
    }

    #[test]
    fn a_pipeline_book_adds_the_warm_step_first() {
        let f = fx();
        f.t.file("lad/VIctory/cache-pareto/pipelines/known-pipelines.bin", "b");
        let p = plan(&f, "pareto-residency", &MapEnv::default()).unwrap();
        assert_eq!(p.steps.len(), 2);
        assert_eq!(p.steps[0].kind, StepKind::Warm);
        assert_eq!(p.steps[0].args, ["warm", "--used", "--jobs", "2"]);
        assert_eq!(p.steps[1].kind, StepKind::Main);
    }

    #[test]
    fn user_environment_wins_over_cmd_defaults_like_if_not_defined() {
        let f = fx();
        let env = MapEnv::default().with("VICTORY_JOIN_PARTS", "4").with("RUST_LOG", "debug");
        let p = plan(&f, "pareto-residency", &env).unwrap();
        assert_eq!(p.env["VICTORY_JOIN_PARTS"], "4");
        assert!(!p.env.contains_key("VICTORY_LOG"), "RUST_LOG defined => VICTORY_LOG not defaulted");
    }

    #[test]
    fn measure_forces_info_even_if_the_user_set_warn() {
        let f = fx();
        let p = plan(&f, "measure", &MapEnv::default().with("VICTORY_LOG", "warn")).unwrap();
        assert_eq!(p.env["VICTORY_LOG"], "info");
        assert_eq!(p.log_file.unwrap(), f.ctx.install.root.join("debugs/victory-measure.log"));
    }

    #[test]
    fn shaders_runs_the_shaders_subcommand_on_the_game_folder_without_warm() {
        let f = fx();
        f.t.file("lad/VIctory/cache-pareto/pipelines/known-pipelines.bin", "b");
        let p = plan(&f, "shaders", &MapEnv::default()).unwrap();
        assert_eq!(p.steps.len(), 1);
        assert_eq!(p.steps[0].args, vec!["shaders".to_string(), f.t.path().join("game").to_string_lossy().into_owned()]);
    }

    #[test]
    fn safe_clears_stray_victory_vars_but_keeps_paths_and_uses_the_diag_build() {
        let f = fx();
        let env = MapEnv::default().with("VICTORY_PANEL", "1").with("VICTORY_CACHE_DIR", &f.t.path().join("mycache").to_string_lossy()).with("PATH", "/bin");
        let p = plan(&f, "safe", &env).unwrap();
        assert!(!p.env.contains_key("VICTORY_PANEL"));
        assert_eq!(p.env["VICTORY_CACHE_DIR"], f.t.path().join("mycache").to_string_lossy());
        assert_eq!(p.env["PATH"], "/bin");
        assert_eq!(p.env["VICTORY_UNDER_WIDE"], "0");
        assert!(p.runner.path.ends_with("target/diag/victory.exe"));
        assert_eq!(p.steps.last().unwrap().args, ["run", &f.game.executable.to_string_lossy(), "--execute"]);
    }

    #[test]
    fn nvidia_runs_the_smooth_motion_copy_and_warns_it_is_unverified() {
        let f = fx();
        let p = plan(&f, "nvidia", &MapEnv::default()).unwrap();
        let (from, to) = p.smooth_motion_copy.clone().unwrap();
        assert!(from.ends_with("target/diag/victory.exe") && to.ends_with("target/diag/victory_sm.exe"));
        assert_eq!(p.steps.last().unwrap().program, to);
        assert!(p.warnings.iter().any(|w| w.code == "experimental"));
    }

    #[test]
    fn six_gb_runs_in_the_runner_dir_logs_to_temp_and_reads_the_rt_hash_file() {
        let f = fx();
        f.t.file("repo/scripts/rt_off_hashes.txt", "  abcd1234abcd1234  \n");
        let p = plan(&f, "6gb", &MapEnv::default().with("VICTORY_CAPTURE", "x").with("VICTORY_KEYS", "1:A")).unwrap();
        assert_eq!(p.cwd, f.ctx.install.root.join("target/release"));
        assert_eq!(p.env["VICTORY_SKIP_PIPELINES"], "abcd1234abcd1234");
        assert!(!p.env.contains_key("VICTORY_CAPTURE"));
        assert_eq!(p.env["VICTORY_KEYS"], "1:A");
        assert_eq!(p.log_file.unwrap(), f.t.path().join("tmp/coolfox-ochin-nvidia-6gb.log"));
        assert_eq!(p.paths.cache_dir.path.unwrap(), f.t.path().join("lad/coolfox-ochin-nvidia/cache-opt"));
    }

    #[test]
    fn game_arguments_go_after_double_dash_as_separate_entries() {
        let mut f = fx();
        f.game.arguments = vec!["--windowed".into(), "a b".into()];
        let p = plan(&f, "pareto-residency", &MapEnv::default()).unwrap();
        assert_eq!(&p.steps.last().unwrap().args[5..], ["--", "--windowed", "a b"]);
    }

    #[test]
    fn launcher_overrides_beat_preset_defaults() {
        let mut f = fx();
        f.ctx.settings.cache_dir = Some(f.t.path().join("c"));
        f.game.environment.insert("VICTORY_PANEL".into(), "1".into());
        let p = plan(&f, "pareto-residency", &MapEnv::default()).unwrap();
        assert_eq!(p.paths.cache_dir.path.unwrap(), f.t.path().join("c"));
        assert_eq!(p.env["VICTORY_PANEL"], "1");
    }

    #[test]
    fn dangerous_environment_keys_are_refused() {
        let mut f = fx();
        f.game.environment.insert("PATH".into(), "C:\\evil".into());
        let e = plan(&f, "pareto-residency", &MapEnv::default()).unwrap_err();
        assert!(e.iter().any(|i| i.code == "env_not_allowed"));
    }

    #[test]
    fn collects_every_blocking_problem_at_once() {
        let mut f = fx();
        f.game.executable = f.t.path().join("game/missing.exe");
        std::fs::remove_file(f.t.path().join("repo/target/release/victory.exe")).unwrap();
        let e = plan(&f, "pareto-residency", &MapEnv::default()).unwrap_err();
        let codes: Vec<_> = e.iter().map(|i| i.code).collect();
        assert!(codes.contains(&"game_exe_missing") || codes.contains(&"game_exe_name"));
        assert!(codes.contains(&"runner_missing"));
    }

    #[test]
    fn paths_inside_the_checkout_are_refused() {
        let mut f = fx();
        f.ctx.settings.cache_dir = Some(f.ctx.install.root.join("cache"));
        let e = plan(&f, "pareto-residency", &MapEnv::default()).unwrap_err();
        assert!(e.iter().any(|i| i.code == "cache_inside_repo"));
    }

    #[test]
    fn unknown_preset_is_an_error_not_a_fallback() {
        let f = fx();
        let e = plan(&f, "turbo", &MapEnv::default()).unwrap_err();
        assert_eq!(e[0].code, "unknown_preset");
    }

    #[test]
    fn invalid_victory_toml_blocks_the_launch() {
        let mut f = fx();
        f.ctx.toml_error = Some("unknown field `x`".into());
        assert!(plan(&f, "safe", &MapEnv::default()).unwrap_err().iter().any(|i| i.code == "config_invalid"));
    }

    #[test]
    fn build_env_handles_from_files_and_unset_directly() {
        let spec = EnvSpec { inherit: Inherit::All, unset: vec!["A".into()], vars: vec![], from_files: vec![FileEnv { key: "B".into(), file: "f.txt".into() }] };
        let base = MapEnv::default().with("A", "1").with("B", "old");
        let ctx = EnvContext { local_app_data: Path::new("/l"), temp: Path::new("/t") };
        let env = build_env(&spec, &base, &ctx, &|_| Some(" new \n".into()));
        assert!(!env.contains_key("A"));
        assert_eq!(env["B"], "new");
        let env = build_env(&spec, &base, &ctx, &|_| None);
        assert_eq!(env["B"], "old");
        let _ = PresetOptions::default();
    }
}
