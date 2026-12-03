//! The only surface the UI talks to. Everything returned is `Serialize`, errors are
//! `ApiError { code, message, details }`, and the UI never sees `victory.exe`, PowerShell or
//! environment variables.
//!
//! get_system_info, get_games, add_game, remove_game, update_game, get_presets,
//! get_recommended_preset, run_diagnostics, get_status, launch_game, stop_game, get_logs,
//! clear_logs, get_cache_info, clear_cache, get_settings, update_settings.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;

use crate::cache::{self, CacheInfo, Protected};
use crate::coolfox::{check_game_exe, ensure_outside_repo, locate_game, CoolFoxInstall, GameExeCheck, ResolvedRunner};
use crate::diagnostics::{self, ConfigState, ConfigStatus, DiagnosticsInput, DiagnosticsReport, RunnerState};
use crate::engine::plan::effective_paths;
use crate::engine::{EngineConfig, EnvContext, LaunchContext, LaunchEngine, LaunchRequest, LaunchState, LaunchStatus, ProcessRunner};
use crate::env::EnvSource;
use crate::error::CoreError;
use crate::hardware::{HardwareInfo, HardwareProbe};
use crate::logs::{LogEntry, LogLevel, LogStore};
use crate::paths::{resolve_paths, ResolvedPaths};
use crate::preset::{self, Preset, PresetOptions, PRESET_IDS};
use crate::recommend::{self, Compat, Recommendation};
use crate::settings::{AppConfig, ConfigStore, GameProfile, LauncherSettings, LoadReport};
use crate::util::{lock, slug};
use crate::victory_toml::VictoryToml;

/// The folders around the cache that a cache action looks at (`None`: not known).
struct CacheTargets {
    cache: Option<PathBuf>,
    data: Option<PathBuf>,
    game: Option<PathBuf>,
    root: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApiError {
    pub code: &'static str,
    pub message: String,
    pub details: Option<String>,
}

impl ApiError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), details: None }
    }
}

impl From<CoreError> for ApiError {
    fn from(e: CoreError) -> Self {
        let code = match &e {
            CoreError::Io { .. } => "io",
            CoreError::Config(_) => "config",
            CoreError::Validation(_) => "validation",
            CoreError::Process(_) => "process",
            CoreError::NotFound(_) => "not_found",
            CoreError::Unsafe(_) => "unsafe",
        };
        ApiError { code, message: e.to_string(), details: None }
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

pub struct ApiDeps {
    pub env: Arc<dyn EnvSource>,
    pub probe: Arc<dyn HardwareProbe>,
    pub runner: Arc<dyn ProcessRunner>,
    /// Holds `config.json` and `logs/launcher.log`.
    pub app_dir: PathBuf,
    pub engine: EngineConfig,
}

#[derive(Debug, Clone, Serialize)]
pub struct CoolFoxStatus {
    pub root: Option<PathBuf>,
    pub configured: bool,
    pub error: Option<String>,
    pub victory_exe: Option<ResolvedRunner>,
    pub config_file: Option<PathBuf>,
    /// Dump folders found next to the checkout (a suggestion, never applied automatically).
    pub suggested_game_dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemInfo {
    pub hardware: HardwareInfo,
    pub coolfox: CoolFoxStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    Ready,
    NotConfigured,
    Missing,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct GameView {
    #[serde(flatten)]
    pub profile: GameProfile,
    pub status: GameStatus,
    pub status_message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PresetView {
    #[serde(flatten)]
    pub preset: Preset,
    pub compatibility: Compat,
}

pub struct LauncherApi {
    deps: ApiDeps,
    store: ConfigStore,
    config: Mutex<AppConfig>,
    logs: Arc<LogStore>,
    engine: Arc<LaunchEngine>,
    hardware: Mutex<Option<HardwareInfo>>,
    pub load_report: LoadReport,
}

impl LauncherApi {
    pub fn new(deps: ApiDeps) -> Self {
        let logs = Arc::new(LogStore::new(5000, Some(deps.app_dir.join("logs").join("launcher.log"))));
        let store = ConfigStore::new(deps.app_dir.join("config.json"));
        let (config, load_report) = store.load();
        for w in &load_report.warnings {
            logs.launcher(LogLevel::Warning, w.clone());
        }
        let engine = Arc::new(LaunchEngine::new(deps.runner.clone(), deps.env.clone(), logs.clone(), deps.engine.clone()));
        Self { deps, store, config: Mutex::new(config), logs, engine, hardware: Mutex::new(None), load_report }
    }

    // ------------------------------------------------------------------ internals

    fn cfg(&self) -> AppConfig {
        lock(&self.config).clone()
    }

    fn mutate<T>(&self, f: impl FnOnce(&mut AppConfig) -> ApiResult<T>) -> ApiResult<T> {
        let mut g = lock(&self.config);
        let mut next = g.clone();
        let out = f(&mut next)?;
        self.store.save(&next)?;
        *g = next;
        Ok(out)
    }

    fn hardware(&self, refresh: bool) -> HardwareInfo {
        let mut g = lock(&self.hardware);
        if refresh || g.is_none() {
            *g = Some(self.deps.probe.probe());
        }
        g.clone().unwrap()
    }

    fn install(&self, settings: &LauncherSettings) -> Result<CoolFoxInstall, ApiError> {
        match &settings.coolfox_root {
            None => Err(ApiError::new("coolfox_not_configured", "The CoolFox folder is not set. Choose it in Settings.")),
            Some(r) => CoolFoxInstall::detect(r).map_err(|e| ApiError { code: "coolfox_invalid", message: "The configured CoolFox folder is not valid.".into(), details: Some(e.to_string()) }),
        }
    }

    fn toml_state(&self, install: &CoolFoxInstall) -> (Option<PathBuf>, bool, Option<VictoryToml>, Option<String>) {
        let (path, explicit) = install.config_file(self.deps.env.as_ref());
        if !path.is_file() {
            return (Some(path), explicit, None, None);
        }
        match VictoryToml::load(&path) {
            Ok(t) => (Some(path), explicit, Some(t), None),
            Err(e) => (Some(path), explicit, None, Some(e.to_string())),
        }
    }

    fn launch_context(&self, settings: &LauncherSettings) -> ApiResult<LaunchContext> {
        let install = self.install(settings)?;
        let (_, _, toml, toml_error) = self.toml_state(&install);
        Ok(LaunchContext { install, toml, toml_error, settings: settings.clone() })
    }

    fn env_ctx(&self) -> EnvContext<'_> {
        EnvContext { local_app_data: &self.deps.engine.local_app_data, temp: &self.deps.engine.temp_dir }
    }

    fn find_game(&self, cfg: &AppConfig, id: Option<&str>) -> ApiResult<GameProfile> {
        let id = id.map(str::to_string).or_else(|| cfg.settings.selected_game.clone()).or_else(|| cfg.games.first().map(|g| g.id.clone()));
        let id = id.ok_or_else(|| ApiError::new("no_game", "No game is configured yet. Add one in Games."))?;
        cfg.games.iter().find(|g| g.id == id).cloned().ok_or_else(|| ApiError::new("game_not_found", format!("Unknown game \"{id}\"")))
    }

    fn resolve_preset_id(&self, game: &GameProfile) -> String {
        game.coolfox_profile
            .clone()
            .filter(|p| PRESET_IDS.contains(&p.as_str()))
            .or_else(|| recommend::recommend(&self.hardware(false)).recommended.map(|r| r.preset.id))
            .unwrap_or_else(|| "safe".into())
    }

    // ------------------------------------------------------------------ system

    pub fn get_system_info(&self, refresh: bool) -> SystemInfo {
        let settings = self.cfg().settings;
        let coolfox = match self.install(&settings) {
            Err(e) => CoolFoxStatus { root: settings.coolfox_root.clone(), configured: false, error: Some(e.details.unwrap_or(e.message)), victory_exe: None, config_file: None, suggested_game_dirs: vec![] },
            Ok(inst) => {
                let runner = inst.resolve_runner(self.deps.env.as_ref(), &preset::preset("pareto-residency", &PresetOptions::default()).unwrap().runner).ok();
                CoolFoxStatus {
                    root: Some(inst.root.clone()),
                    configured: true,
                    error: None,
                    victory_exe: runner,
                    config_file: Some(inst.config_file(self.deps.env.as_ref()).0),
                    suggested_game_dirs: inst.adjacent_game_dirs(),
                }
            }
        };
        SystemInfo { hardware: self.hardware(refresh), coolfox }
    }

    // ------------------------------------------------------------------ games

    pub fn get_games(&self) -> Vec<GameView> {
        let cfg = self.cfg();
        let configured = self.install(&cfg.settings).is_ok();
        cfg.games
            .into_iter()
            .map(|g| {
                let (status, msg) = match check_game_exe(&g.executable) {
                    GameExeCheck::Missing => (GameStatus::Missing, "The executable could not be found".to_string()),
                    GameExeCheck::NotAFile => (GameStatus::Error, "The configured path is not a file".to_string()),
                    GameExeCheck::WrongName { found } => (GameStatus::Error, format!("Expected game_scarlett_master.exe, found {found}")),
                    GameExeCheck::Valid if !configured => (GameStatus::NotConfigured, "Choose the CoolFox folder in Settings".to_string()),
                    GameExeCheck::Valid => (GameStatus::Ready, "Valid".to_string()),
                };
                GameView { profile: g, status, status_message: msg }
            })
            .collect()
    }

    /// `selection` is the executable or its folder.
    pub fn add_game(&self, selection: &Path, name: Option<String>) -> ApiResult<GameProfile> {
        let (dir, exe) = locate_game(selection)?;
        let settings = self.cfg().settings;
        if let Ok(inst) = self.install(&settings) {
            ensure_outside_repo(&dir, &inst.root)?;
        }
        self.mutate(|cfg| {
            if cfg.games.iter().any(|g| g.executable == exe) {
                return Err(ApiError::new("duplicate_game", "This game is already in the list"));
            }
            let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Game".into()));
            let base = slug(&name);
            let mut id = base.clone();
            let mut n = 2;
            while cfg.games.iter().any(|g| g.id == id) {
                id = format!("{base}-{n}");
                n += 1;
            }
            let game = GameProfile { id: id.clone(), name, executable: exe, directory: dir, ..Default::default() };
            game.validate()?;
            cfg.games.push(game.clone());
            cfg.settings.selected_game.get_or_insert(id);
            Ok(game)
        })
    }

    pub fn remove_game(&self, id: &str) -> ApiResult<()> {
        if self.engine.status().state.is_busy() && self.engine.status().game_id.as_deref() == Some(id) {
            return Err(ApiError::new("game_running", "Stop the game before removing it"));
        }
        self.mutate(|cfg| {
            let before = cfg.games.len();
            cfg.games.retain(|g| g.id != id);
            if cfg.games.len() == before {
                return Err(ApiError::new("game_not_found", format!("Unknown game \"{id}\"")));
            }
            if cfg.settings.selected_game.as_deref() == Some(id) {
                cfg.settings.selected_game = cfg.games.first().map(|g| g.id.clone());
            }
            Ok(())
        })
    }

    /// Saves changes to a game (preset, arguments, environment, options). Id and executable are validated.
    pub fn update_game(&self, game: GameProfile) -> ApiResult<GameProfile> {
        game.validate()?;
        if let Some(p) = &game.coolfox_profile {
            if !PRESET_IDS.contains(&p.as_str()) {
                return Err(ApiError::new("unknown_preset", format!("\"{p}\" is not a CoolFox preset")));
            }
        }
        self.mutate(|cfg| {
            let slot = cfg.games.iter_mut().find(|g| g.id == game.id).ok_or_else(|| ApiError::new("game_not_found", format!("Unknown game \"{}\"", game.id)))?;
            *slot = game.clone();
            Ok(game)
        })
    }

    // ------------------------------------------------------------------ presets

    pub fn get_presets(&self) -> Vec<PresetView> {
        let hw = self.hardware(false);
        preset::catalog().into_iter().map(|p| PresetView { compatibility: recommend::compatibility(&p, &hw), preset: p }).collect()
    }

    pub fn get_recommended_preset(&self) -> Recommendation {
        recommend::recommend(&self.hardware(false))
    }

    // ------------------------------------------------------------------ diagnostics

    pub fn run_diagnostics(&self, game_id: Option<&str>) -> DiagnosticsReport {
        let cfg = self.cfg();
        let hw = self.hardware(true);
        let game = self.find_game(&cfg, game_id).ok();
        let install = self.install(&cfg.settings);
        let (inst_ref, inst_err) = match &install {
            Ok(i) => (Some(i), None),
            Err(e) => (None, Some(e.details.clone().unwrap_or_else(|| e.message.clone()))),
        };
        let runner_candidates = game
            .as_ref()
            .and_then(|g| preset::preset(&self.resolve_preset_id(g), &g.settings.preset_options))
            .map(|p| p.runner)
            .unwrap_or_else(|| preset::preset("pareto-residency", &PresetOptions::default()).unwrap().runner);
        let runner = match inst_ref {
            None => RunnerState::NotChecked,
            Some(i) => match i.resolve_runner(self.deps.env.as_ref(), &runner_candidates) {
                Ok(r) => RunnerState::Found(r),
                Err(t) => RunnerState::Missing(t),
            },
        };
        let (cfg_path, explicit, _toml, toml_err) = match inst_ref {
            Some(i) => self.toml_state(i),
            None => (None, false, None, None),
        };
        let config = ConfigState {
            status: match (&toml_err, cfg_path.as_ref().map(|p| p.is_file())) {
                (Some(e), _) => ConfigStatus::Invalid(e.clone()),
                (None, Some(true)) => ConfigStatus::Valid,
                _ => ConfigStatus::Absent,
            },
            path: cfg_path,
            explicit,
        };
        // The same folder resolution a launch would use.
        let paths: ResolvedPaths = match (&game, inst_ref) {
            (Some(g), Some(i)) => {
                let ctx = LaunchContext { install: i.clone(), toml: _toml.clone(), toml_error: None, settings: cfg.settings.clone() };
                effective_paths(&ctx, g, &self.resolve_preset_id(g), self.deps.env.as_ref(), &self.env_ctx()).unwrap_or_else(|| resolve_paths(self.deps.env.as_ref(), _toml.as_ref(), &self.deps.engine.local_app_data))
            }
            _ => resolve_paths(self.deps.env.as_ref(), _toml.as_ref(), &self.deps.engine.local_app_data),
        };
        diagnostics::run(&DiagnosticsInput {
            install: inst_ref,
            install_error: inst_err,
            runner,
            game_exe: game.as_ref().map(|g| g.executable.as_path()),
            config,
            paths: &paths,
            hardware: &hw,
        })
    }

    // ------------------------------------------------------------------ launch

    pub fn get_status(&self) -> LaunchStatus {
        self.engine.status()
    }

    /// Starts a launch on a background thread and returns immediately; poll `get_status`.
    pub fn launch_game(&self, game_id: Option<&str>, preset_id: Option<&str>) -> ApiResult<LaunchStatus> {
        let cfg = self.cfg();
        let game = self.find_game(&cfg, game_id)?;
        let preset_id = preset_id.map(str::to_string).unwrap_or_else(|| self.resolve_preset_id(&game));
        let ctx = self.launch_context(&cfg.settings)?;
        let req = LaunchRequest { game, preset_id };
        if !self.engine.begin(&req.game.id, &req.preset_id) {
            return Err(ApiError::new("already_running", "CoolFox is already running"));
        }
        let engine = self.engine.clone();
        std::thread::spawn(move || engine.run_detached(&ctx, &req));
        Ok(self.engine.status())
    }

    pub fn stop_game(&self) -> LaunchStatus {
        self.engine.stop();
        self.engine.status()
    }

    // ------------------------------------------------------------------ logs

    pub fn get_logs(&self, after: u64) -> Vec<LogEntry> {
        self.logs.entries_after(after)
    }

    pub fn clear_logs(&self) {
        self.logs.clear();
    }

    pub fn logs_as_text(&self) -> String {
        self.logs.as_text()
    }

    pub fn log_folder(&self) -> PathBuf {
        self.deps.app_dir.join("logs")
    }

    // ------------------------------------------------------------------ cache

    fn cache_dir_for(&self, game_id: Option<&str>) -> ApiResult<CacheTargets> {
        let cfg = self.cfg();
        let game = self.find_game(&cfg, game_id)?;
        let ctx = self.launch_context(&cfg.settings)?;
        let paths = effective_paths(&ctx, &game, &self.resolve_preset_id(&game), self.deps.env.as_ref(), &self.env_ctx()).ok_or_else(|| ApiError::new("unknown_preset", "Unknown preset"))?;
        Ok(CacheTargets { cache: paths.cache_dir.path, data: paths.data_dir.path, game: paths.game_dir.path, root: Some(ctx.install.root) })
    }

    pub fn get_cache_info(&self, game_id: Option<&str>) -> ApiResult<CacheInfo> {
        let CacheTargets { cache, .. } = self.cache_dir_for(game_id)?;
        Ok(cache::cache_info(cache.as_deref()))
    }

    /// Returns the bytes freed. The UI asks for confirmation first.
    pub fn clear_cache(&self, game_id: Option<&str>) -> ApiResult<u64> {
        if self.engine.status().state.is_busy() {
            return Err(ApiError::new("busy", "Stop CoolFox before clearing the cache"));
        }
        let CacheTargets { cache, data, game, root } = self.cache_dir_for(game_id)?;
        let cache = cache.ok_or_else(|| ApiError::new("no_cache", "The cache folder could not be determined"))?;
        let user_dirs = cache::well_known_user_dirs(|k| self.deps.env.get(k));
        let freed = cache::clear_cache(&cache, &Protected { repo_root: root.as_deref(), data_dir: data.as_deref(), game_dir: game.as_deref(), user_dirs })?;
        self.logs.launcher(LogLevel::Success, format!("Cache cleared ({freed} bytes freed)"));
        Ok(freed)
    }

    // ------------------------------------------------------------------ settings

    pub fn get_settings(&self) -> LauncherSettings {
        self.cfg().settings
    }

    pub fn update_settings(&self, new: LauncherSettings) -> ApiResult<LauncherSettings> {
        let root = match &new.coolfox_root {
            Some(r) => Some(CoolFoxInstall::detect(r).map_err(|e| ApiError { code: "coolfox_invalid", message: "That folder does not look like CoolFox.".into(), details: Some(e.to_string()) })?),
            None => None,
        };
        if let Some(inst) = &root {
            for (label, p) in [("cache", &new.cache_dir), ("data", &new.data_dir)] {
                if let Some(p) = p {
                    ensure_outside_repo(p, &inst.root).map_err(|e| ApiError { code: "path_inside_repo", message: format!("The {label} folder must be outside the CoolFox folder."), details: Some(e.to_string()) })?;
                }
            }
        }
        self.mutate(|cfg| {
            cfg.settings = new.clone();
            Ok(new)
        })
    }

    pub fn is_busy(&self) -> bool {
        matches!(self.engine.status().state, s if s.is_busy())
    }

    pub fn state(&self) -> LaunchState {
        self.engine.status().state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::process::mock::{MockRunner, Script};
    use crate::env::MapEnv;
    use crate::hardware::{GpuVendor, MockProbe};
    use crate::recommend::tests::{gpu, hw};
    use crate::util::testutil::TempDir;
    use std::time::Duration;

    struct Fx {
        t: TempDir,
        api: LauncherApi,
        runner: Arc<MockRunner>,
    }

    fn fx(hardware: HardwareInfo, scripts: Vec<Script>) -> Fx {
        let t = TempDir::new();
        t.file("repo/Play-VIctory.cmd", "");
        t.file("repo/target/release/victory.exe", "x");
        t.file("repo/target/diag/victory.exe", "x");
        t.file("game/game_scarlett_master.exe", "x");
        let runner = Arc::new(MockRunner::new(scripts));
        let mut engine = EngineConfig::new(t.path().join("lad"), t.path().join("tmp"));
        engine.poll = Duration::from_millis(1);
        engine.grace = Duration::from_millis(50);
        let api = LauncherApi::new(ApiDeps {
            env: Arc::new(MapEnv::default().with("HOME", &t.path().join("home").to_string_lossy())),
            probe: Arc::new(MockProbe(hardware)),
            runner: runner.clone(),
            app_dir: t.path().join("app"),
            engine,
        });
        Fx { t, api, runner }
    }

    fn good_hw() -> HardwareInfo {
        hw(gpu(GpuVendor::Nvidia, Some(16), (true, true, true)), 64)
    }

    fn configure(f: &Fx) -> GameProfile {
        let mut s = f.api.get_settings();
        s.coolfox_root = Some(f.t.path().join("repo"));
        f.api.update_settings(s).unwrap();
        f.api.add_game(&f.t.path().join("game"), Some("Test Game".into())).unwrap()
    }

    fn wait_running(api: &LauncherApi) {
        for _ in 0..3000 {
            match api.state() {
                LaunchState::Running => return,
                LaunchState::Failed => panic!("launch failed: {:?}", api.get_status().error),
                _ => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        panic!("never reached Running: {:?}", api.get_status());
    }

    fn wait_idle(api: &LauncherApi) -> LaunchStatus {
        for _ in 0..3000 {
            let s = api.get_status();
            if !s.state.is_busy() && s.state != LaunchState::Idle {
                return s;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("launch did not finish: {:?}", api.get_status());
    }

    #[test]
    fn fresh_install_reports_not_configured_without_inventing_anything() {
        let f = fx(HardwareInfo::default(), vec![]);
        let info = f.api.get_system_info(false);
        assert!(!info.coolfox.configured);
        assert!(f.api.get_games().is_empty());
        assert_eq!(f.api.launch_game(None, None).unwrap_err().code, "no_game");
    }

    #[test]
    fn settings_must_point_at_a_real_checkout_and_outside_paths() {
        let f = fx(good_hw(), vec![]);
        let mut s = f.api.get_settings();
        s.coolfox_root = Some(f.t.path().join("nowhere"));
        assert_eq!(f.api.update_settings(s).unwrap_err().code, "coolfox_invalid");
        let mut s = f.api.get_settings();
        s.coolfox_root = Some(f.t.path().join("repo"));
        s.cache_dir = Some(f.t.path().join("repo/cache"));
        assert_eq!(f.api.update_settings(s).unwrap_err().code, "path_inside_repo");
        assert!(f.api.get_settings().coolfox_root.is_none(), "a rejected update changes nothing");
    }

    #[test]
    fn add_remove_games_and_persist_across_instances() {
        let f = fx(good_hw(), vec![]);
        let g = configure(&f);
        assert_eq!(g.id, "test-game");
        assert_eq!(f.api.get_games()[0].status, GameStatus::Ready);
        assert_eq!(f.api.add_game(&g.executable, None).unwrap_err().code, "duplicate_game");
        let other = f.t.file("g2/game_scarlett_master.exe", "x");
        assert_eq!(f.api.add_game(&other, Some("Test Game".into())).unwrap().id, "test-game-2");
        assert!(f.api.add_game(&f.t.file("g3/not_it.exe", "x"), None).is_err());
        assert!(f.api.add_game(&f.t.path().join("repo"), None).is_err());
        f.api.remove_game("test-game").unwrap();
        assert_eq!(f.api.get_settings().selected_game.as_deref(), Some("test-game-2"));
        assert_eq!(f.api.remove_game("zzz").unwrap_err().code, "game_not_found");

        let again = LauncherApi::new(ApiDeps {
            env: Arc::new(MapEnv::default()), probe: Arc::new(MockProbe(good_hw())), runner: f.runner.clone(),
            app_dir: f.t.path().join("app"), engine: EngineConfig::new(f.t.path().join("lad"), f.t.path().join("tmp")),
        });
        assert_eq!(again.get_games().len(), 1);
        assert!(again.get_settings().coolfox_root.is_some());
    }

    #[test]
    fn a_game_added_inside_the_checkout_is_refused() {
        let f = fx(good_hw(), vec![]);
        configure(&f);
        let inside = f.t.file("repo/inside/game_scarlett_master.exe", "x");
        assert!(f.api.add_game(&inside, None).is_err());
    }

    #[test]
    fn presets_carry_status_and_compatibility_and_recommendation_follows_hardware() {
        let f = fx(good_hw(), vec![]);
        let presets = f.api.get_presets();
        assert_eq!(presets.len(), 7);
        let nv = presets.iter().find(|p| p.preset.id == "nvidia").unwrap();
        assert!(nv.preset.experimental());
        assert_eq!(nv.compatibility, Compat::Compatible);
        assert_eq!(f.api.get_recommended_preset().recommended.unwrap().preset.id, "pareto-residency");
        let amd = fx(hw(gpu(GpuVendor::Amd, Some(24), (true, true, true)), 64), vec![]);
        let nv = amd.api.get_presets().into_iter().find(|p| p.preset.id == "nvidia").unwrap();
        assert!(matches!(nv.compatibility, Compat::Incompatible(_)));
    }

    #[test]
    fn diagnostics_all_pass_when_everything_is_in_place() {
        let f = fx(good_hw(), vec![]);
        configure(&f);
        let rep = f.api.run_diagnostics(None);
        assert_eq!((rep.passed, rep.total, rep.ready), (14, 14, true), "{:#?}", rep.results.iter().filter(|r| r.status != diagnostics::DiagStatus::Pass).collect::<Vec<_>>());
    }

    #[test]
    fn diagnostics_on_a_fresh_install_fail_clearly() {
        let f = fx(good_hw(), vec![]);
        let rep = f.api.run_diagnostics(None);
        assert!(!rep.ready);
        let d = rep.results.iter().find(|r| r.id == "coolfox_runtime").unwrap();
        assert_eq!(d.fix.as_ref().unwrap().code, "choose_coolfox_folder");
    }

    #[test]
    fn launch_runs_in_the_background_and_reports_status() {
        let f = fx(good_hw(), vec![Script { polls_before_exit: 5, ..Script::default().lines(&["INFO started"]) }]);
        configure(&f);
        let first = f.api.launch_game(None, None).unwrap();
        assert!(first.state.is_busy(), "the status right after launch is never a stale Idle");
        assert_eq!(f.api.launch_game(None, None).unwrap_err().code, "already_running");
        let end = wait_idle(&f.api);
        assert_eq!(end.state, LaunchState::Exited);
        assert_eq!(end.preset_id.as_deref(), Some("pareto-residency"));
        assert!(f.api.get_logs(0).iter().any(|l| l.text == "INFO started"));
        f.api.clear_logs();
        assert!(f.api.get_logs(0).is_empty());
    }

    #[test]
    fn stop_game_ends_a_running_session() {
        let f = fx(good_hw(), vec![Script::default().runs_until_stopped()]);
        configure(&f);
        f.api.launch_game(None, Some("safe")).unwrap();
        wait_running(&f.api);
        f.api.stop_game();
        assert_eq!(wait_idle(&f.api).state, LaunchState::Stopped);
    }

    #[test]
    fn launch_with_a_broken_setup_fails_with_a_friendly_error() {
        let f = fx(good_hw(), vec![]);
        configure(&f);
        std::fs::remove_file(f.t.path().join("game/game_scarlett_master.exe")).unwrap();
        f.api.launch_game(None, None).unwrap();
        let s = wait_idle(&f.api);
        assert_eq!(s.state, LaunchState::Failed);
        assert_eq!(s.error.unwrap().title, "Unable to start CoolFox");
        assert!(f.runner.spawned.lock().unwrap().is_empty());
        assert_eq!(f.api.get_games()[0].status, GameStatus::Missing);
    }

    #[test]
    fn game_preset_and_options_are_saved_and_used() {
        let f = fx(good_hw(), vec![Script::default()]);
        let mut g = configure(&f);
        g.coolfox_profile = Some("6gb".into());
        g.settings.preset_options.resolution = Some(540);
        f.api.update_game(g.clone()).unwrap();
        f.api.launch_game(None, None).unwrap();
        assert_eq!(wait_idle(&f.api).preset_id.as_deref(), Some("6gb"));
        assert_eq!(f.runner.spawned.lock().unwrap()[0].env["VICTORY_RENDER_SCALE"], "0.5");
        g.coolfox_profile = Some("turbo".into());
        assert_eq!(f.api.update_game(g).unwrap_err().code, "unknown_preset");
    }

    #[test]
    fn cache_info_and_clear_use_the_launch_resolution_and_keep_saves() {
        let f = fx(good_hw(), vec![]);
        configure(&f);
        f.t.file("lad/VIctory/cache-pareto/shaders/a.bin", "1234");
        f.t.file("lad/VIctory/data-pareto/save.dat", "keep");
        let info = f.api.get_cache_info(None).unwrap();
        assert_eq!(info.size_bytes, Some(4));
        assert_eq!(f.api.clear_cache(None).unwrap(), 4);
        assert_eq!(f.api.get_cache_info(None).unwrap().size_bytes, Some(0));
        assert!(f.t.path().join("lad/VIctory/data-pareto/save.dat").exists());
    }

    #[test]
    fn api_types_serialise_to_json_for_the_ui() {
        let f = fx(good_hw(), vec![]);
        configure(&f);
        for json in [
            serde_json::to_string(&f.api.get_system_info(false)).unwrap(),
            serde_json::to_string(&f.api.get_games()).unwrap(),
            serde_json::to_string(&f.api.get_presets()).unwrap(),
            serde_json::to_string(&f.api.get_recommended_preset()).unwrap(),
            serde_json::to_string(&f.api.run_diagnostics(None)).unwrap(),
            serde_json::to_string(&f.api.get_status()).unwrap(),
        ] {
            assert!(json.len() > 2);
        }
        assert!(serde_json::to_string(&f.api.get_system_info(false)).unwrap().contains("\"Unknown\""), "unknown fields are the word Unknown");
    }
}
