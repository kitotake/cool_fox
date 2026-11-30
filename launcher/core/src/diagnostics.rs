//! Reusable diagnostics. A check reports `Pass` only if it was actually performed and passed;
//! when it could not run it says `Unknown` or `Skipped`, never `Pass`.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::coolfox::{check_game_exe, ensure_outside_repo, CoolFoxInstall, GameExeCheck, ResolvedRunner, GAME_EXE_NAME};
use crate::hardware::{HardwareInfo, Probed};
use crate::paths::ResolvedPaths;
use crate::recommend::{gib_text, RECOMMENDED_RAM};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagStatus {
    Pass,
    Warn,
    Fail,
    /// Could not be determined (e.g. the hardware API gave no answer).
    Unknown,
    /// Not run because a prerequisite failed.
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// What the UI's [Fix] button should do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FixHint {
    pub code: &'static str,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticResult {
    pub id: &'static str,
    pub name: &'static str,
    pub status: DiagStatus,
    pub message: String,
    pub details: Option<String>,
    pub severity: Severity,
    pub fix: Option<FixHint>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsReport {
    pub results: Vec<DiagnosticResult>,
    pub passed: usize,
    pub total: usize,
    /// No `Fail` anywhere.
    pub ready: bool,
}

#[derive(Debug, Clone)]
pub enum RunnerState {
    NotChecked,
    Found(ResolvedRunner),
    Missing(Vec<PathBuf>),
}

#[derive(Debug, Clone)]
pub enum ConfigStatus {
    /// No file: valid, `victory.toml` is optional.
    Absent,
    Valid,
    Invalid(String),
}

#[derive(Debug, Clone)]
pub struct ConfigState {
    pub path: Option<PathBuf>,
    pub explicit: bool,
    pub status: ConfigStatus,
}

pub struct DiagnosticsInput<'a> {
    pub install: Option<&'a CoolFoxInstall>,
    pub install_error: Option<String>,
    pub runner: RunnerState,
    pub game_exe: Option<&'a Path>,
    pub config: ConfigState,
    pub paths: &'a ResolvedPaths,
    pub hardware: &'a HardwareInfo,
}

fn r(id: &'static str, name: &'static str, status: DiagStatus, message: impl Into<String>) -> DiagnosticResult {
    let severity = match status {
        DiagStatus::Fail => Severity::Error,
        DiagStatus::Warn | DiagStatus::Unknown => Severity::Warning,
        _ => Severity::Info,
    };
    DiagnosticResult { id, name, status, message: message.into(), details: None, severity, fix: None }
}

impl DiagnosticResult {
    fn details(mut self, d: impl Into<String>) -> Self {
        self.details = Some(d.into());
        self
    }
    fn fix(mut self, code: &'static str, label: &str) -> Self {
        self.fix = Some(FixHint { code, label: label.into() });
        self
    }
}

/// Real write test: creates and removes a small file. If the folder does not exist yet, tests the
/// nearest existing parent (VIctory creates the folder itself).
pub fn write_probe(dir: &Path) -> Result<(), String> {
    let mut target = dir;
    while !target.is_dir() {
        match target.parent() {
            Some(p) if !p.as_os_str().is_empty() => target = p,
            _ => return Err("no existing parent folder".into()),
        }
    }
    let f = target.join(format!(".coolfox-launcher-write-test-{}", std::process::id()));
    std::fs::write(&f, b"x").map_err(|e| format!("{}: {e}", target.display()))?;
    let _ = std::fs::remove_file(&f);
    Ok(())
}

pub fn run(i: &DiagnosticsInput) -> DiagnosticsReport {
    let hw = i.hardware;
    let gpu = hw.primary_gpu();
    let mut out: Vec<DiagnosticResult> = Vec::with_capacity(14);

    // 1. CoolFox runtime
    out.push(match (i.install, &i.install_error) {
        (Some(inst), _) => r("coolfox_runtime", "CoolFox runtime", DiagStatus::Pass, "CoolFox folder found").details(inst.root.display().to_string()),
        (None, Some(e)) => r("coolfox_runtime", "CoolFox runtime", DiagStatus::Fail, "The CoolFox folder is not set or is not valid").details(e.clone()).fix("choose_coolfox_folder", "Choose the CoolFox folder"),
        (None, None) => r("coolfox_runtime", "CoolFox runtime", DiagStatus::Fail, "The CoolFox folder is not set").fix("choose_coolfox_folder", "Choose the CoolFox folder"),
    });

    // 2. victory.exe
    out.push(match &i.runner {
        RunnerState::Found(rn) => r("victory_exe", "victory.exe", DiagStatus::Pass, "victory.exe found").details(format!("{} ({})", rn.path.display(), rn.origin)),
        RunnerState::Missing(tried) => r("victory_exe", "victory.exe", DiagStatus::Fail, "victory.exe was not found. Build it first (cargo build --release --locked -p victory) or extract the Windows release.")
            .details(format!("Looked in: {}", tried.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("; "))),
        RunnerState::NotChecked => r("victory_exe", "victory.exe", DiagStatus::Skipped, "Not checked: the CoolFox folder is not set"),
    });

    // 3. game executable
    let exe_ok = match i.game_exe {
        None => {
            out.push(r("game_executable", "Game executable", DiagStatus::Fail, "No game is selected").fix("add_game", "Add a game"));
            false
        }
        Some(p) => match check_game_exe(p) {
            GameExeCheck::Valid => {
                out.push(r("game_executable", "Game executable", DiagStatus::Pass, format!("{GAME_EXE_NAME} found")).details(p.display().to_string()));
                true
            }
            GameExeCheck::Missing => {
                out.push(r("game_executable", "Game executable", DiagStatus::Fail, "The configured executable could not be found.").details(format!("Path: {}", p.display())).fix("fix_game_path", "Fix"));
                false
            }
            GameExeCheck::NotAFile => {
                out.push(r("game_executable", "Game executable", DiagStatus::Fail, "The configured path is not a file.").details(p.display().to_string()).fix("fix_game_path", "Fix"));
                false
            }
            GameExeCheck::WrongName { found } => {
                out.push(r("game_executable", "Game executable", DiagStatus::Fail, format!("CoolFox needs {GAME_EXE_NAME}, but the file is called {found}.")).details(p.display().to_string()).fix("fix_game_path", "Fix"));
                false
            }
        },
    };

    // 4. game directory
    out.push(match (&i.paths.game_dir.path, exe_ok) {
        (None, _) => r("game_directory", "Game directory", DiagStatus::Fail, "No game folder is configured").fix("add_game", "Add a game"),
        (Some(d), _) if !d.is_dir() => r("game_directory", "Game directory", DiagStatus::Fail, "The game folder does not exist").details(d.display().to_string()).fix("fix_game_path", "Fix"),
        (Some(d), _) => match i.install.map(|inst| ensure_outside_repo(d, &inst.root)) {
            Some(Err(e)) => r("game_directory", "Game directory", DiagStatus::Fail, "The game folder is inside the CoolFox folder, which VIctory refuses").details(e.to_string()).fix("fix_game_path", "Fix"),
            _ => r("game_directory", "Game directory", DiagStatus::Pass, "Game folder found").details(d.display().to_string()),
        },
    });

    // 5. configuration
    out.push(match &i.config.status {
        ConfigStatus::Valid => r("configuration", "Configuration", DiagStatus::Pass, "victory.toml is valid").details(i.config.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default()),
        ConfigStatus::Absent if i.config.explicit => r("configuration", "Configuration", DiagStatus::Fail, "VICTORY_CONFIG points to a file that does not exist").details(i.config.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default()),
        ConfigStatus::Absent => r("configuration", "Configuration", DiagStatus::Pass, "No victory.toml (it is optional); launcher settings and environment variables are used"),
        ConfigStatus::Invalid(e) => r("configuration", "Configuration", DiagStatus::Fail, "victory.toml is not valid; VIctory would refuse to start").details(e.clone()).fix("open_config", "Open victory.toml"),
    });

    // 6. cache directory
    out.push(match &i.paths.cache_dir.path {
        None => r("cache_directory", "Cache directory", DiagStatus::Unknown, "The cache folder could not be determined"),
        Some(c) => match i.install.map(|inst| ensure_outside_repo(c, &inst.root)) {
            Some(Err(e)) => r("cache_directory", "Cache directory", DiagStatus::Fail, "The cache folder is inside the CoolFox folder, which VIctory refuses").details(e.to_string()).fix("choose_cache_folder", "Choose another folder"),
            _ => r("cache_directory", "Cache directory", DiagStatus::Pass, if c.is_dir() { "Cache folder exists" } else { "Cache folder will be created on first launch" }).details(c.display().to_string()),
        },
    });

    // 7-8. CPU AVX2, RAM
    out.push(match &hw.cpu.avx2 {
        Probed::Known(true) => r("cpu_avx2", "CPU AVX2", DiagStatus::Pass, "AVX2 supported").details(hw.cpu.name.known().cloned().unwrap_or_default()),
        Probed::Known(false) => r("cpu_avx2", "CPU AVX2", DiagStatus::Fail, "This CPU does not support AVX2, which VIctory requires"),
        Probed::Unknown => r("cpu_avx2", "CPU AVX2", DiagStatus::Unknown, "AVX2 support could not be checked"),
    });
    out.push(match hw.ram.total_bytes.known() {
        Some(&t) if t >= RECOMMENDED_RAM => r("ram", "RAM", DiagStatus::Pass, format!("{} GB of RAM", gib_text(t))),
        Some(&t) => r("ram", "RAM", DiagStatus::Warn, format!("{} GB of RAM; the README recommends 64 GB", gib_text(t))).details("In the README's tests the title used 40-46 GB of private memory."),
        None => r("ram", "RAM", DiagStatus::Unknown, "RAM could not be read"),
    });

    // 9-13. GPU, VRAM, D3D12, SM 6.6, mesh shaders
    match gpu {
        None => {
            let (st, msg) = if hw.gpus.is_empty() {
                (DiagStatus::Unknown, "No GPU information is available")
            } else {
                (DiagStatus::Fail, "Only software adapters were found")
            };
            out.push(r("gpu", "GPU", st, msg));
            for (id, name) in [("vram", "VRAM"), ("directx12", "DirectX 12"), ("shader_model_6_6", "Shader Model 6.6"), ("mesh_shaders", "Mesh shaders")] {
                out.push(r(id, name, DiagStatus::Skipped, "Not checked: no hardware GPU"));
            }
        }
        Some(g) => {
            let driver = g.driver_version.known().map(|d| format!("Driver {d}")).unwrap_or_else(|| "Driver version unknown".into());
            out.push(r("gpu", "GPU", DiagStatus::Pass, g.name.clone()).details(driver));
            out.push(match g.dedicated_vram_bytes {
                Probed::Known(b) if b > 0 => r("vram", "VRAM", DiagStatus::Pass, format!("{} GB dedicated", gib_text(b))),
                Probed::Known(_) => r("vram", "VRAM", DiagStatus::Warn, "The adapter reports no dedicated memory"),
                Probed::Unknown => r("vram", "VRAM", DiagStatus::Unknown, "VRAM could not be read"),
            });
            let bool_check = |id, name, v: &Probed<bool>, ok: &str, bad: &str| match v {
                Probed::Known(true) => r(id, name, DiagStatus::Pass, ok.to_string()),
                Probed::Known(false) => r(id, name, DiagStatus::Fail, bad.to_string()),
                Probed::Unknown => r(id, name, DiagStatus::Unknown, "Could not be checked"),
            };
            out.push(bool_check("directx12", "DirectX 12", &g.capabilities.d3d12, "A Direct3D 12 device can be created", "A Direct3D 12 device cannot be created on this GPU"));
            let sm = bool_check("shader_model_6_6", "Shader Model 6.6", &g.capabilities.shader_model_6_6, "Shader model 6.6 or higher", "Shader model 6.6 is not supported");
            out.push(match g.capabilities.highest_shader_model.known() {
                Some(h) => sm.details(format!("Highest supported: {h}")),
                None => sm,
            });
            out.push(bool_check("mesh_shaders", "Mesh shaders", &g.capabilities.mesh_shader, "Mesh shaders supported", "Mesh shaders are not supported"));
        }
    }

    // 14. write permissions (real test)
    let mut dirs: Vec<(&str, &Path)> = vec![];
    if let Some(c) = &i.paths.cache_dir.path { dirs.push(("cache", c)); }
    if let Some(d) = &i.paths.data_dir.path { dirs.push(("data", d)); }
    out.push(if dirs.is_empty() {
        r("write_permissions", "Write permissions", DiagStatus::Unknown, "No cache or data folder to test")
    } else {
        let failures: Vec<String> = dirs.iter().filter_map(|(n, d)| write_probe(d).err().map(|e| format!("{n}: {e}"))).collect();
        if failures.is_empty() {
            r("write_permissions", "Write permissions", DiagStatus::Pass, "The cache and data folders are writable")
        } else {
            r("write_permissions", "Write permissions", DiagStatus::Fail, "The launcher cannot write to a CoolFox folder").details(failures.join("; ")).fix("choose_cache_folder", "Choose another folder")
        }
    });

    let passed = out.iter().filter(|d| d.status == DiagStatus::Pass).count();
    let ready = !out.iter().any(|d| d.status == DiagStatus::Fail);
    let total = out.len();
    DiagnosticsReport { results: out, passed, total, ready }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::resolve_paths;
    use crate::recommend::tests::{gpu, hw};
    use crate::util::testutil::TempDir;
    use crate::env::MapEnv;
    use crate::hardware::GpuVendor;

    fn find<'a>(r: &'a DiagnosticsReport, id: &str) -> &'a DiagnosticResult {
        r.results.iter().find(|d| d.id == id).unwrap()
    }

    struct Fixture {
        t: TempDir,
        hw: HardwareInfo,
    }

    fn fixture() -> Fixture {
        let t = TempDir::new();
        t.file("repo/Play-VIctory.cmd", "");
        t.file("repo/target/release/victory.exe", "x");
        t.file("game/game_scarlett_master.exe", "x");
        Fixture { t, hw: hw(gpu(GpuVendor::Nvidia, Some(16), (true, true, true)), 64) }
    }

    fn run_with(f: &Fixture, game_exe: Option<PathBuf>, hw: &HardwareInfo) -> DiagnosticsReport {
        let repo = f.t.path().join("repo");
        let install = CoolFoxInstall::detect(&repo).unwrap();
        let env = MapEnv::default()
            .with("VICTORY_GAME_DIR", &f.t.path().join("game").to_string_lossy())
            .with("VICTORY_CACHE_DIR", &f.t.path().join("cache").to_string_lossy())
            .with("VICTORY_DATA_DIR", &f.t.path().join("data").to_string_lossy());
        let paths = resolve_paths(&env, None, f.t.path());
        let runner = install.resolve_runner(&env, &[crate::coolfox::RunnerCandidate::Build(crate::coolfox::BuildKind::Release)]);
        run(&DiagnosticsInput {
            install: Some(&install),
            install_error: None,
            runner: match runner { Ok(r) => RunnerState::Found(r), Err(t) => RunnerState::Missing(t) },
            game_exe: game_exe.as_deref(),
            config: ConfigState { path: None, explicit: false, status: ConfigStatus::Absent },
            paths: &paths,
            hardware: hw,
        })
    }

    #[test]
    fn everything_ready_reports_14_of_14_and_ready() {
        let f = fixture();
        let rep = run_with(&f, Some(f.t.path().join("game/game_scarlett_master.exe")), &f.hw);
        assert_eq!(rep.total, 14);
        assert_eq!(rep.passed, 14, "{:#?}", rep.results.iter().filter(|d| d.status != DiagStatus::Pass).collect::<Vec<_>>());
        assert!(rep.ready);
    }

    #[test]
    fn missing_game_exe_fails_with_path_and_fix() {
        let f = fixture();
        let missing = f.t.path().join("game/nope/game_scarlett_master.exe");
        let rep = run_with(&f, Some(missing.clone()), &f.hw);
        let d = find(&rep, "game_executable");
        assert_eq!(d.status, DiagStatus::Fail);
        assert!(d.details.as_ref().unwrap().contains(&missing.display().to_string()));
        assert_eq!(d.fix.as_ref().unwrap().code, "fix_game_path");
        assert!(!rep.ready);
    }

    #[test]
    fn unknown_hardware_is_never_reported_as_pass() {
        let f = fixture();
        let rep = run_with(&f, Some(f.t.path().join("game/game_scarlett_master.exe")), &HardwareInfo::default());
        for id in ["gpu", "cpu_avx2", "ram"] {
            assert_eq!(find(&rep, id).status, DiagStatus::Unknown, "{id}");
        }
        for id in ["vram", "directx12", "shader_model_6_6", "mesh_shaders"] {
            assert_eq!(find(&rep, id).status, DiagStatus::Skipped, "{id}");
        }
    }

    #[test]
    fn unsupported_capability_fails_only_that_check() {
        let f = fixture();
        let h = hw(gpu(GpuVendor::Amd, Some(8), (true, true, false)), 64);
        let rep = run_with(&f, Some(f.t.path().join("game/game_scarlett_master.exe")), &h);
        assert_eq!(find(&rep, "mesh_shaders").status, DiagStatus::Fail);
        assert_eq!(find(&rep, "shader_model_6_6").status, DiagStatus::Pass);
    }

    #[test]
    fn low_ram_is_a_warning_not_a_failure() {
        let f = fixture();
        let h = hw(gpu(GpuVendor::Nvidia, Some(16), (true, true, true)), 16);
        let rep = run_with(&f, Some(f.t.path().join("game/game_scarlett_master.exe")), &h);
        assert_eq!(find(&rep, "ram").status, DiagStatus::Warn);
        assert!(rep.ready);
    }

    #[test]
    fn runner_missing_fails_and_lists_where_it_looked() {
        let f = fixture();
        std::fs::remove_file(f.t.path().join("repo/target/release/victory.exe")).unwrap();
        let rep = run_with(&f, Some(f.t.path().join("game/game_scarlett_master.exe")), &f.hw);
        let d = find(&rep, "victory_exe");
        assert_eq!(d.status, DiagStatus::Fail);
        assert!(d.details.as_ref().unwrap().contains("victory.exe"));
    }

    #[test]
    fn write_probe_really_writes_and_cleans_up() {
        let t = TempDir::new();
        assert!(write_probe(&t.path().join("not/yet/created")).is_ok());
        assert!(std::fs::read_dir(t.path()).unwrap().next().is_none(), "probe file must be removed");
        assert!(write_probe(Path::new("")).is_err());
    }

    #[test]
    fn invalid_toml_fails_configuration() {
        let f = fixture();
        let repo = f.t.path().join("repo");
        let install = CoolFoxInstall::detect(&repo).unwrap();
        let env = MapEnv::default();
        let paths = resolve_paths(&env, None, f.t.path());
        let rep = run(&DiagnosticsInput {
            install: Some(&install), install_error: None, runner: RunnerState::NotChecked, game_exe: None,
            config: ConfigState { path: Some(repo.join("victory.toml")), explicit: false, status: ConfigStatus::Invalid("unknown field `bogus`".into()) },
            paths: &paths, hardware: &f.hw,
        });
        assert_eq!(find(&rep, "configuration").status, DiagStatus::Fail);
        assert_eq!(find(&rep, "victory_exe").status, DiagStatus::Skipped);
        }
}
