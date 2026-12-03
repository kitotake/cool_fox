//! Typed presets. Every preset below is transcribed from a file of the repository (see
//! `Preset::source`); none is invented. Values are copied from the scripts, including the
//! scripts' own semantics: `cmd`'s `if not defined X set X=...` is `EnvMode::IfUnset`.

use serde::{Deserialize, Serialize};

use crate::coolfox::{BuildKind, RunnerCandidate};
use crate::hardware::GpuVendor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stability {
    /// Documented in the README as the way to run it.
    Stable,
    /// Documented, but the repository says it is a work in progress.
    Experimental,
    /// The repository itself states it is not compiled/tested/validated.
    Unverified,
}

impl Stability {
    pub fn is_experimental(self) -> bool {
        self != Stability::Stable
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "also_not", rename_all = "kebab-case")]
pub enum EnvMode {
    /// Always set (`$env:X = ...` in PowerShell, `set "X=..."` in cmd).
    Force,
    /// Only when the variable is not already defined (`if not defined X set ...`).
    IfUnset,
    /// Only when neither this variable nor the named one is defined
    /// (`if not defined VICTORY_LOG if not defined RUST_LOG set ...`).
    IfUnsetAndNot(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvVar {
    pub key: String,
    /// May contain `%LOCALAPPDATA%` / `%TEMP%`, expanded at launch.
    pub value: String,
    pub mode: EnvMode,
}

/// What the script does with VICTORY_* variables the user already had.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Inherit {
    /// Keep the whole environment (cmd launchers).
    All,
    /// Drop every VICTORY_* except the four path variables (play.ps1, play-nvidia.ps1).
    ClearVictoryExceptPaths,
}

/// Variables kept by `Inherit::ClearVictoryExceptPaths` (copied from play.ps1's `$paths`).
pub const KEPT_PATH_VARS: [&str; 4] = ["VICTORY_CONFIG", "VICTORY_GAME_DIR", "VICTORY_CACHE_DIR", "VICTORY_DATA_DIR"];

/// A variable whose value is the trimmed content of a file next to the scripts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEnv {
    pub key: String,
    /// Relative to the CoolFox checkout.
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvSpec {
    pub inherit: Inherit,
    /// Removed first (`Remove-Item Env:X`).
    pub unset: Vec<String>,
    /// Applied in order; later entries win.
    pub vars: Vec<EnvVar>,
    pub from_files: Vec<FileEnv>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Console {
    SeriesS,
    SeriesX,
}

impl Console {
    pub fn as_arg(self) -> &'static str {
        match self {
            Console::SeriesS => "series-s",
            Console::SeriesX => "series-x",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    /// `victory run <exe> --execute`
    Run,
    /// `victory shaders <game dir>` (precompile; does not start the game)
    PrecompileShaders,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arguments {
    pub action: Action,
    /// `--console <x>`; `None` = the flag is not passed (play.ps1 / play-safe).
    pub console: Option<Console>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cwd {
    CheckoutRoot,
    /// The folder of victory.exe (play-6gb.ps1).
    RunnerDir,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogTarget {
    /// Appended, with a `===== date time =====` header, under the checkout (cmd's `debugs\`).
    CheckoutFile { rel: String },
    /// Overwritten at each launch.
    TempFile { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warm {
    pub jobs: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SupportedHardware {
    /// Empty = any vendor.
    pub vendors: Vec<GpuVendor>,
    /// VRAM the preset was written for (a note, not a repository-enforced limit).
    pub target_vram_gb: Option<u32>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub files: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub supported_hardware: SupportedHardware,
    pub stability: Stability,
    pub environment: EnvSpec,
    pub arguments: Arguments,
    pub source: Source,
    // --- how the script runs it ---
    pub runner: Vec<RunnerCandidate>,
    /// play-nvidia.ps1 starts a copy named `victory_sm.exe` (NVIDIA App Smooth Motion profile).
    pub smooth_motion_copy: bool,
    pub cwd: Cwd,
    pub warm: Option<Warm>,
    pub log_target: Option<LogTarget>,
    /// Which options the user may change for this preset.
    pub options: Vec<PresetOption>,
}

impl Preset {
    pub fn experimental(&self) -> bool {
        self.stability.is_experimental()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PresetOption {
    Console,
    Build,
    Resolution,
    DisplayMode,
    WindowsBarMb,
    CardBuffersMb,
    TextureBudgetMb,
    RtLeftOut,
    NoWarm,
    NoSmoothMotion,
}

/// User-tunable parameters, named after the scripts' own parameters. `None` = the script default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetOptions {
    pub console: Option<Console>,
    pub build: Option<BuildKind>,
    pub resolution: Option<u32>,
    pub display_mode: Option<String>,
    pub windows_bar_mb: Option<u32>,
    pub card_buffers_mb: Option<u32>,
    pub texture_budget_mb: Option<u32>,
    pub rt_left_out: Option<String>,
    pub no_warm: bool,
    pub no_smooth_motion: bool,
}

pub const PRESET_IDS: [&str; 7] = ["pareto-residency", "measure", "raytracing", "shaders", "nvidia", "6gb", "safe"];

fn force(k: &str, v: &str) -> EnvVar {
    EnvVar { key: k.into(), value: v.into(), mode: EnvMode::Force }
}
fn dflt(k: &str, v: &str) -> EnvVar {
    EnvVar { key: k.into(), value: v.into(), mode: EnvMode::IfUnset }
}
fn forces(list: &[(&str, &str)]) -> Vec<EnvVar> {
    list.iter().map(|(k, v)| force(k, v)).collect()
}

/// `[Globalization.CultureInfo]::InvariantCulture` `.ToString('0.####')`.
pub fn format_scale(x: f64) -> String {
    let s = format!("{:.4}", x);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The defaults of `Play-VIctory.cmd` (everything it sets with `if not defined`).
fn pareto_vars(ray_tracing: bool) -> Vec<EnvVar> {
    let mut v = Vec::new();
    if ray_tracing {
        v.push(dflt("VICTORY_BVH_BUILDER", "1"));
    } else {
        v.push(dflt("VICTORY_AMBIENT_AIR", "1.5"));
    }
    v.push(dflt("VICTORY_CACHE_DIR", "%LOCALAPPDATA%\\VIctory\\cache-pareto"));
    v.push(dflt("VICTORY_DATA_DIR", "%LOCALAPPDATA%\\VIctory\\data-pareto"));
    for (k, val) in [
        ("VICTORY_PIPELINE_BOOK", "1"),
        ("VICTORY_TEXTURE_NO_WAIT", "1"),
        ("VICTORY_RELAY", "2"),
        ("VICTORY_WIDE_BACK", "1"),
        ("VICTORY_CARD_REHASH_RUNS", "1"),
        ("VICTORY_JOIN_COPIES", "1"),
        ("VICTORY_INDIRECT_WINDOW", "1"),
        ("VICTORY_RELAY_COPY", "1"),
        ("VICTORY_CARD_STEPS", "2"),
        ("VICTORY_INDIRECT_BATCH", "2"),
        ("VICTORY_MAP_THREADS", "1"),
        ("VICTORY_CARD_AWAKE", "1"),
        ("VICTORY_SHOW_AFTER", "1"),
    ] {
        v.push(dflt(k, val));
    }
    if !ray_tracing {
        v.push(dflt("VICTORY_AMBIENT", "0.8"));
    }
    for (k, val) in [
        ("VICTORY_THIN", "1"),
        ("VICTORY_JOIN_PARTS", "8"),
        ("VICTORY_UPLOAD_AHEAD", "1"),
        ("VICTORY_LEVELS_ON_DEMAND", "1"),
        ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
    ] {
        v.push(dflt(k, val));
    }
    v.push(EnvVar { key: "VICTORY_LOG".into(), value: "warn".into(), mode: EnvMode::IfUnsetAndNot("RUST_LOG".into()) });
    v
}

fn cmd_runner() -> Vec<RunnerCandidate> {
    vec![
        RunnerCandidate::EnvVictoryExe,
        RunnerCandidate::Build(BuildKind::Release),
        RunnerCandidate::Prebuilt("victory-3d-rtx-pareto-residency.exe".into()),
    ]
}

fn any_gpu(notes: &str) -> SupportedHardware {
    SupportedHardware { vendors: vec![], target_vram_gb: None, notes: notes.into() }
}

/// What a `Play-VIctory.cmd` preset says of itself.
struct CmdWords<'a> {
    id: &'a str,
    name: &'a str,
    description: &'a str,
    note: &'a str,
}

fn cmd_preset(words: CmdWords, vars: Vec<EnvVar>, action: Action, warm: bool, log: Option<&str>) -> Preset {
    let CmdWords { id, name, description, note } = words;
    Preset {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        supported_hardware: any_gpu("Needs a Direct3D 12 GPU with shader model 6.6 and mesh shaders (README). Documented as tested on an RX 7900 XTX; the launcher scripts mention RTX-tested residency settings."),
        stability: Stability::Stable,
        environment: EnvSpec { inherit: Inherit::All, unset: vec![], vars, from_files: vec![] },
        arguments: Arguments { action, console: if action == Action::Run { Some(Console::SeriesS) } else { None } },
        source: Source { files: vec!["Play-VIctory.cmd".into(), "README.md".into()], note: note.into() },
        runner: cmd_runner(),
        smooth_motion_copy: false,
        cwd: Cwd::CheckoutRoot,
        warm: if warm { Some(Warm { jobs: 2 }) } else { None },
        log_target: log.map(|rel| LogTarget::CheckoutFile { rel: rel.into() }),
        options: vec![],
    }
}

fn play_base() -> Vec<EnvVar> {
    // The block shared by play.ps1 (all modes) and play-nvidia.ps1.
    forces(&[
        ("VICTORY_TEXTURE_NO_WAIT", "1"), ("VICTORY_RELAY", "2"), ("VICTORY_WIDE_BACK", "1"), ("VICTORY_CARD_REHASH_RUNS", "1"),
        ("VICTORY_JOIN_COPIES", "1"), ("VICTORY_INDIRECT_WINDOW", "1"), ("VICTORY_RELAY_COPY", "1"), ("VICTORY_CARD_STEPS", "2"),
        ("VICTORY_INDIRECT_BATCH", "2"), ("VICTORY_MAP_THREADS", "1"), ("VICTORY_TITLE_PRIORITIES", "0"), ("VICTORY_CARD_AWAKE", "1"),
        ("VICTORY_SHOW_AFTER", "1"), ("VICTORY_AMBIENT", "0.8"), ("VICTORY_D3D12_DRED", "light"), ("VICTORY_SKIP_PIPELINES", "none"),
    ])
}

fn safe_preset(o: &PresetOptions) -> Preset {
    let mut vars = play_base();
    vars.push(force("VICTORY_UNDER_WIDE", "0"));
    vars.push(force("VICTORY_LAND_ECHO", "0"));
    Preset {
        id: "safe".into(),
        name: "Safe".into(),
        description: "play.ps1 -Safe: leaves out the newest, faster paths. The README says to try it first when something is wrong.".into(),
        supported_hardware: any_gpu("Same requirements as the other presets. Uses the diagnostics build (target\\diag) unless the Release build is selected."),
        stability: Stability::Stable,
        environment: EnvSpec { inherit: Inherit::ClearVictoryExceptPaths, unset: vec![], vars, from_files: vec![] },
        arguments: Arguments { action: Action::Run, console: None },
        source: Source { files: vec!["scripts/play.ps1".into(), "README.md".into()], note: "play.ps1 -Safe. Note: play.ps1 passes no --console flag.".into() },
        runner: vec![RunnerCandidate::Build(o.build.unwrap_or(BuildKind::Diag))],
        smooth_motion_copy: false,
        cwd: Cwd::CheckoutRoot,
        warm: None,
        log_target: None,
        options: vec![PresetOption::Build],
    }
}

fn nvidia_preset(o: &PresetOptions) -> Preset {
    let mut vars = play_base();
    vars.extend(forces(&[
        ("VICTORY_THIN", "1"), ("VICTORY_JOIN_PARTS", "8"), ("VICTORY_UPLOAD_AHEAD", "1"),
        ("VICTORY_PIPELINE_WAIT_MS", "10000"), ("VICTORY_DYNAMIC_SLOTS", "524288"),
        ("VICTORY_RENDER_SCALE", "0.5"), ("VICTORY_OWN_UPSCALER", "1"), ("VICTORY_BVH_MISS", "1"),
        ("VICTORY_CARD_BUFFERS_MIN_MB", "1"), ("VICTORY_CARD_BUFFERS_MB", "1536"), ("VICTORY_COMPOSE", "1"),
    ]));
    Preset {
        id: "nvidia".into(),
        name: "NVIDIA".into(),
        description: "Series S settings that play-nvidia.ps1 documents as measured on an RTX 5070 (about 20-22 fps, no device loss). Optionally runs a copy named victory_sm.exe so an NVIDIA App Smooth Motion profile applies.".into(),
        supported_hardware: SupportedHardware { vendors: vec![GpuVendor::Nvidia], target_vram_gb: None, notes: "Measured on one RTX 5070 only (script header). No minimum VRAM is documented.".into() },
        stability: Stability::Unverified,
        environment: EnvSpec { inherit: Inherit::ClearVictoryExceptPaths, unset: vec![], vars, from_files: vec![] },
        arguments: Arguments { action: Action::Run, console: if o.console == Some(Console::SeriesX) { None } else { Some(Console::SeriesS) } },
        source: Source {
            files: vec!["scripts/play-nvidia.ps1".into(), "tools/README-FUSION.txt".into()],
            note: "tools/README-FUSION.txt: this fusion code is \"NON COMPILE, NON TESTE\" and lists play-nvidia.ps1 under \"Ne pas activer par defaut\".".into(),
        },
        runner: vec![RunnerCandidate::Build(o.build.unwrap_or(BuildKind::Diag))],
        smooth_motion_copy: !o.no_smooth_motion,
        cwd: Cwd::CheckoutRoot,
        warm: None,
        log_target: None,
        options: vec![PresetOption::Console, PresetOption::Build, PresetOption::NoSmoothMotion],
    }
}

fn six_gb_preset(o: &PresetOptions) -> Preset {
    let console = o.console.unwrap_or(Console::SeriesS);
    let display = o.display_mode.clone().unwrap_or_else(|| "1280x720".into());
    let bar = o.windows_bar_mb.unwrap_or(3072);
    let card_mb = o.card_buffers_mb.unwrap_or(1024);
    let budget = o.texture_budget_mb.unwrap_or(2500);
    let out_height = if console == Console::SeriesX { 2160.0 } else { 1080.0 };
    let resolution = o.resolution.unwrap_or(720);
    let scale = if resolution > 0 { format_scale(resolution as f64 / out_height) } else { "0.5".into() };

    let mut vars = vec![
        force("VICTORY_CACHE_DIR", "%LOCALAPPDATA%\\ochin-nvidia\\cache-opt"),
        force("VICTORY_DATA_DIR", "%LOCALAPPDATA%\\ochin-nvidia\\data"),
        force("VICTORY_DISPLAY_MODE", &display),
        force("VICTORY_WINDOW_MAX", &display),
        dflt("VICTORY_KEYS", "25:Enter,30:Enter,35:Enter,40:Enter,45:Enter,50:Enter,55:Enter"),
        force("VICTORY_WINDOWS_BAR_MB", &bar.to_string()),
    ];
    vars.extend(forces(&[
        ("VICTORY_CARD_STEPS", "2"), ("VICTORY_RELAY", "2"), ("VICTORY_RELAY_COPY", "1"), ("VICTORY_WIDE_BACK", "1"),
        ("VICTORY_CARD_REHASH_RUNS", "1"), ("VICTORY_JOIN_COPIES", "1"), ("VICTORY_LAND", "1"), ("VICTORY_LAND_THREADS", "8"),
        ("VICTORY_LAND_SKIP", "1"), ("VICTORY_LAND_BESIDE", "1"), ("VICTORY_LAND_TAKEN", "1"), ("VICTORY_INDIRECT_WINDOW", "1"),
        ("VICTORY_INDIRECT_BATCH", "2"), ("VICTORY_MAP_THREADS", "1"), ("VICTORY_TITLE_PRIORITIES", "0"), ("VICTORY_HELPER_PRIORITY", "1"),
        ("VICTORY_RAW_VIEW_CLAMP", "1"), ("VICTORY_CARD_AWAKE", "1"), ("VICTORY_SHOW_AFTER", "1"), ("VICTORY_THIN", "1"),
        ("VICTORY_THIN_THREADS", "8"), ("VICTORY_JOIN_PARTS", "8"), ("VICTORY_REFRESH_FRONT", "1"), ("VICTORY_UPLOAD_AHEAD", "1"),
        ("VICTORY_TEXTURE_NO_WAIT", "1"), ("VICTORY_WAIT_RESIDENT", "0"), ("VICTORY_PRELUDE_POOL", "1"),
        ("VICTORY_CARD_ROOM_FOR_BUFFERS", "1"), ("VICTORY_CARD_BUFFERS_MIN_KB", "64"), ("VICTORY_CARD_BUFFERS_MIN_MB", "1"),
    ]));
    vars.push(force("VICTORY_CARD_BUFFERS_MB", &card_mb.to_string()));
    vars.extend(forces(&[("VICTORY_INDIRECT_REST", "0"), ("VICTORY_HEAP_BUFFER_INTERVAL", "2")]));
    if budget > 0 {
        vars.push(force("VICTORY_TEXTURE_BUDGET_MB", &budget.to_string()));
    }
    vars.extend(forces(&[
        ("VICTORY_PIPELINE_BOOK", "1"), ("VICTORY_BAKE_EXACT", "1"), ("VICTORY_TEXTURE_STAGE_MB", "256"), ("VICTORY_TEXTURE_STAGE_MS", "400"),
        ("VICTORY_EARLY_TEXTURES_MS", "32"), ("VICTORY_KEEP_SHOWN", "1"), ("VICTORY_AMBIENT", "0.85"), ("VICTORY_AMBIENT_SPECULAR", "0.5,0.0"),
        ("VICTORY_AMBIENT_AIR", "1.5"), ("VICTORY_WATER_TILE_SLOTS", "1"), ("VICTORY_PIPELINE_WAIT_MS", "10000"), ("VICTORY_FULL_CARD_PASS", "1"),
        ("VICTORY_REUPLOAD_WHEN_FULL", "1"), ("VICTORY_DYNAMIC_SLOTS", "524288"),
        // Ray tracing off (script block "Ray tracing off").
        ("VICTORY_BVH_BUILDER", "0"), ("VICTORY_BVH_MISS", "1"), ("VICTORY_RT_RESOLVE", "0"), ("VICTORY_ACTIVATE_RAYS", "0"),
    ]));
    let mut unset: Vec<String> = [
        "VICTORY_CAPTURE", "VICTORY_CAPTURE_FRAMES", "VICTORY_DUMP_TARGETS", "VICTORY_LEVELS_ON_DEMAND", "VICTORY_SKIP_PIPELINES",
        "VICTORY_TEXTURE_BUDGET_MB", "VICTORY_TEXTURE_ROOM_PERCENT", "VICTORY_CARD_ROOM_FOR_TARGETS_MB",
    ].iter().map(|s| s.to_string()).collect();
    match o.rt_left_out.as_deref().filter(|s| !s.is_empty()) {
        Some(v) => vars.push(force("VICTORY_RT_LEFT_OUT", v)),
        None => unset.push("VICTORY_RT_LEFT_OUT".into()),
    }
    vars.push(force("VICTORY_LOG", "warn,victory_gpu::pipeline::make=info"));
    vars.extend(forces(&[
        ("VICTORY_RENDER_SCALE", &scale), ("VICTORY_OWN_UPSCALER", "1"), ("VICTORY_SUBMIT_FRAMES", "2"), ("VICTORY_NO_WATCHDOG", "1"),
    ]));

    Preset {
        id: "6gb".into(),
        name: "6 GB VRAM".into(),
        description: "ochin-nvidia preset for 6 GB cards (RTX 3050 6GB Laptop, GTX 1660 Super): 1280x720 display mode, ray tracing off, fixed texture budget, ReBAR-mapped VRAM. Single source of the values: scripts/play-6gb.ps1.".into(),
        supported_hardware: SupportedHardware { vendors: vec![], target_vram_gb: Some(6), notes: "Written for 6 GB cards. Check that the GPU supports shader model 6.6 and mesh shaders; the script does not.".into() },
        stability: Stability::Unverified,
        environment: EnvSpec {
            inherit: Inherit::All,
            unset,
            vars,
            from_files: vec![FileEnv { key: "VICTORY_SKIP_PIPELINES".into(), file: "scripts/rt_off_hashes.txt".into() }],
        },
        arguments: Arguments { action: Action::Run, console: Some(console) },
        source: Source {
            files: vec!["scripts/play-6gb.ps1".into(), "Play-VIctory-6GB.cmd".into(), "tools/README-FUSION.txt".into()],
            note: "The script header says \"UNVERIFIED preset\"; tools/README-FUSION.txt says not compiled, not tested, do not enable by default.".into(),
        },
        runner: vec![RunnerCandidate::EnvVictoryExe, RunnerCandidate::Build(BuildKind::Release)],
        smooth_motion_copy: false,
        cwd: Cwd::RunnerDir,
        warm: if o.no_warm { None } else { Some(Warm { jobs: 2 }) },
        log_target: Some(LogTarget::TempFile { name: "ochin-nvidia-6gb.log".into() }),
        options: vec![
            PresetOption::Console, PresetOption::Resolution, PresetOption::DisplayMode, PresetOption::WindowsBarMb,
            PresetOption::CardBuffersMb, PresetOption::TextureBudgetMb, PresetOption::RtLeftOut, PresetOption::NoWarm,
        ],
    }
}

/// Builds one preset with the given options. `None` for an unknown id (no fallback, no guess).
pub fn preset(id: &str, options: &PresetOptions) -> Option<Preset> {
    Some(match id {
        "pareto-residency" => cmd_preset(
            CmdWords { id: "pareto-residency", name: "Pareto residency", description: "The default settings profile (\"the default recommended settings profile\" in the README): Series S, RTX-tested residency settings, pipeline book and automatic warm-up.", note: "Play-VIctory.cmd with no argument or `pareto-residency`." },
            pareto_vars(false), Action::Run, true, None,
        ),
        "measure" => {
            let mut v = pareto_vars(false);
            v.push(force("VICTORY_LOG", "info"));
            cmd_preset(
                CmdWords { id: "measure", name: "Measure", description: "Same settings as pareto-residency with info-level logging; frame timings are appended to debugs\\victory-measure.log.", note: "Play-VIctory.cmd measure." },
                v, Action::Run, true, Some("debugs/victory-measure.log"),
            )
        }
        "raytracing" => cmd_preset(
            CmdWords { id: "raytracing", name: "Ray tracing", description: "The title's own ray-traced indirect light (structure builder on). The low-resolution ambient stand-in is left off. The README says it is about a third slower.", note: "Play-VIctory.cmd raytracing." },
            pareto_vars(true), Action::Run, true, None,
        ),
        "shaders" => {
            let mut v = pareto_vars(false);
            v.push(force("VICTORY_LOG", "info"));
            cmd_preset(
                CmdWords { id: "shaders", name: "Precompile shaders", description: "Precompiles the shaders found in the configured game folder into the cache (can take several minutes). Does not start the game.", note: "Play-VIctory.cmd shaders." },
                v, Action::PrecompileShaders, false, Some("debugs/shaders-precompile.log"),
            )
        }
        "nvidia" => nvidia_preset(options),
        "6gb" => six_gb_preset(options),
        "safe" => safe_preset(options),
        _ => return None,
    })
}

/// Every preset with its default options, in display order.
pub fn catalog() -> Vec<Preset> {
    PRESET_IDS.iter().filter_map(|id| preset(id, &PresetOptions::default())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn val<'a>(p: &'a Preset, k: &str) -> Option<&'a EnvVar> {
        p.environment.vars.iter().rev().find(|v| v.key == k)
    }

    #[test]
    fn exactly_the_seven_documented_presets_exist() {
        let ids: Vec<_> = catalog().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, PRESET_IDS);
        assert!(preset("turbo", &PresetOptions::default()).is_none());
    }

    #[test]
    fn stability_matches_what_the_repository_says() {
        let s = |id| preset(id, &PresetOptions::default()).unwrap().stability;
        assert_eq!(s("pareto-residency"), Stability::Stable);
        assert_eq!(s("safe"), Stability::Stable);
        assert_eq!(s("nvidia"), Stability::Unverified);
        assert_eq!(s("6gb"), Stability::Unverified);
        assert!(preset("6gb", &PresetOptions::default()).unwrap().experimental());
    }

    #[test]
    fn pareto_uses_cmd_semantics() {
        let p = preset("pareto-residency", &PresetOptions::default()).unwrap();
        assert_eq!(val(&p, "VICTORY_AMBIENT_AIR").unwrap().value, "1.5");
        assert_eq!(val(&p, "VICTORY_JOIN_PARTS").unwrap().mode, EnvMode::IfUnset);
        assert_eq!(val(&p, "VICTORY_LOG").unwrap().mode, EnvMode::IfUnsetAndNot("RUST_LOG".into()));
        assert_eq!(p.arguments.console, Some(Console::SeriesS));
        assert_eq!(p.warm, Some(Warm { jobs: 2 }));
        assert!(val(&p, "VICTORY_BVH_BUILDER").is_none());
    }

    #[test]
    fn raytracing_swaps_the_ambient_stand_in_for_the_bvh_builder() {
        let p = preset("raytracing", &PresetOptions::default()).unwrap();
        assert_eq!(val(&p, "VICTORY_BVH_BUILDER").unwrap().value, "1");
        assert!(val(&p, "VICTORY_AMBIENT").is_none());
        assert!(val(&p, "VICTORY_AMBIENT_AIR").is_none());
    }

    #[test]
    fn measure_and_shaders_force_info_logging() {
        for id in ["measure", "shaders"] {
            let p = preset(id, &PresetOptions::default()).unwrap();
            let l = val(&p, "VICTORY_LOG").unwrap();
            assert_eq!((l.value.as_str(), &l.mode), ("info", &EnvMode::Force));
            assert!(matches!(p.log_target, Some(LogTarget::CheckoutFile { .. })));
        }
        let s = preset("shaders", &PresetOptions::default()).unwrap();
        assert_eq!(s.arguments.action, Action::PrecompileShaders);
        assert!(s.warm.is_none());
    }

    #[test]
    fn safe_drops_the_newer_paths_and_passes_no_console() {
        let p = preset("safe", &PresetOptions::default()).unwrap();
        assert_eq!(val(&p, "VICTORY_UNDER_WIDE").unwrap().value, "0");
        assert_eq!(val(&p, "VICTORY_LAND_ECHO").unwrap().value, "0");
        assert!(val(&p, "VICTORY_THIN").is_none());
        assert_eq!(p.arguments.console, None);
        assert_eq!(p.environment.inherit, Inherit::ClearVictoryExceptPaths);
        assert_eq!(p.runner, vec![RunnerCandidate::Build(BuildKind::Diag)]);
    }

    #[test]
    fn nvidia_series_s_with_smooth_motion_copy_by_default() {
        let p = preset("nvidia", &PresetOptions::default()).unwrap();
        assert!(p.smooth_motion_copy);
        assert_eq!(val(&p, "VICTORY_RENDER_SCALE").unwrap().value, "0.5");
        assert_eq!(val(&p, "VICTORY_CARD_BUFFERS_MB").unwrap().value, "1536");
        assert_eq!(p.supported_hardware.vendors, vec![GpuVendor::Nvidia]);
        let off = preset("nvidia", &PresetOptions { no_smooth_motion: true, ..Default::default() }).unwrap();
        assert!(!off.smooth_motion_copy);
    }

    #[test]
    fn six_gb_defaults_match_the_script_parameters() {
        let p = preset("6gb", &PresetOptions::default()).unwrap();
        assert_eq!(val(&p, "VICTORY_RENDER_SCALE").unwrap().value, "0.6667");
        assert_eq!(val(&p, "VICTORY_WINDOWS_BAR_MB").unwrap().value, "3072");
        assert_eq!(val(&p, "VICTORY_TEXTURE_BUDGET_MB").unwrap().value, "2500");
        assert_eq!(val(&p, "VICTORY_CARD_BUFFERS_MB").unwrap().value, "1024");
        assert_eq!(val(&p, "VICTORY_DISPLAY_MODE").unwrap().value, "1280x720");
        assert_eq!(val(&p, "VICTORY_BVH_BUILDER").unwrap().value, "0");
        assert!(p.environment.unset.contains(&"VICTORY_RT_LEFT_OUT".to_string()));
        assert_eq!(p.cwd, Cwd::RunnerDir);
        assert_eq!(val(&p, "VICTORY_KEYS").unwrap().mode, EnvMode::IfUnset);
    }

    #[test]
    fn six_gb_options_change_what_the_script_parameters_change() {
        let o = PresetOptions { console: Some(Console::SeriesX), resolution: Some(540), texture_budget_mb: Some(0), rt_left_out: Some("traces".into()), no_warm: true, ..Default::default() };
        let p = preset("6gb", &o).unwrap();
        assert_eq!(val(&p, "VICTORY_RENDER_SCALE").unwrap().value, "0.25");
        assert!(val(&p, "VICTORY_TEXTURE_BUDGET_MB").is_none());
        assert_eq!(val(&p, "VICTORY_RT_LEFT_OUT").unwrap().value, "traces");
        assert_eq!(p.arguments.console, Some(Console::SeriesX));
        assert!(p.warm.is_none());
    }

    #[test]
    fn scale_format_is_0_dot_hash() {
        assert_eq!(format_scale(720.0 / 1080.0), "0.6667");
        assert_eq!(format_scale(0.5), "0.5");
        assert_eq!(format_scale(1.0), "1");
    }
}
