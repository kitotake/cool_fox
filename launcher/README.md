# CoolFox Launcher: backend (phase 1)

A layer **above** CoolFox. It has its own Cargo workspace (`launcher/Cargo.toml`), so nothing in the
CoolFox workspace, scripts or sources is modified, and the existing `.cmd`/`.ps1` launchers keep working.
The UI (Tauri, OLED/White themes) comes in the next phase and will only call `coolfox_core::api::LauncherApi`.

```text
cd launcher
cargo test                         # 103 tests, no game, no GPU, no Windows needed
cargo build --release              # Windows: real DXGI/D3D12 probe (feature `native-probe`)
cargo build --no-default-features  # fallback: GPU/RAM report "Unknown" instead of probing
```

## What the repository really contains (verified)

* CoolFox is a Rust compatibility layer; the binary is `victory.exe` (`cargo build --release --locked -p victory`).
* There is **no automatic GPU/profile detection** in CoolFox. "Profiles" are launch scripts that set
  `VICTORY_*` variables: `Play-VIctory.cmd` (`pareto-residency`, `measure`, `raytracing`, `shaders`),
  `scripts/play.ps1` (`-Safe`), `scripts/play-nvidia.ps1`, `scripts/play-6gb.ps1`.
* Folders: `VICTORY_GAME_DIR`, `VICTORY_CACHE_DIR`, `VICTORY_DATA_DIR`, `VICTORY_CONFIG`; all must be outside the checkout.
* The game executable must be `game_scarlett_master.exe`.
* No FPS counter is exposed in a way the launcher can read, so none is shown.

## Presets (`src/preset.rs`)

| id | stability | source | env semantics | arguments | notes |
|---|---|---|---|---|---|
| `pareto-residency` | **stable** (README default) | `Play-VIctory.cmd` | `if not defined` defaults (user env wins); cache `%LOCALAPPDATA%\VIctory\cache-pareto` | `run <exe> --execute --console series-s`, auto `warm --used --jobs 2` when a pipeline book exists | default recommendation |
| `measure` | stable | `Play-VIctory.cmd measure` | as above + `VICTORY_LOG=info` forced | same | output appended to `debugs\victory-measure.log` |
| `raytracing` | stable | `Play-VIctory.cmd raytracing` | `VICTORY_BVH_BUILDER=1`; no ambient stand-ins | same | README: about a third slower |
| `shaders` | stable | `Play-VIctory.cmd shaders` | `VICTORY_LOG=info` forced | `shaders <game dir>` (does not start the game) | log `debugs\shaders-precompile.log` |
| `safe` | stable | `scripts/play.ps1 -Safe` | clears stray `VICTORY_*` except the 4 path vars; `UNDER_WIDE=0`, `LAND_ECHO=0` | `run <exe> --execute` (no `--console`) | uses `target\diag` build |
| `nvidia` | **unverified** | `scripts/play-nvidia.ps1` | same clearing; render scale 0.5, card buffers 1536 MB... | `run ... --console series-s` | NVIDIA only; runs a `victory_sm.exe` copy; measured on one RTX 5070; `tools/README-FUSION.txt`: "not compiled, not tested" |
| `6gb` | **unverified** | `scripts/play-6gb.ps1` | forced values, 720p scale 0.6667, ray tracing off | `run ... --console series-s`, warm unless disabled | script header says "UNVERIFIED"; runs from the `victory.exe` folder; log in `%TEMP%` |

Each `Preset` carries `id, name, description, supported_hardware, stability, environment, arguments, source`
plus how the script runs it (runner candidates, working directory, warm-up, log target, tunable options).
Differences from the scripts are deliberate and limited: the launcher runs `victory.exe` directly (no PowerShell),
and user environment keys from a game profile are restricted to `VICTORY_*` / `RUST_LOG`.
Not ported: the `grep` for "ray tracing" lines that `play-6gb.ps1` prints at the end.

## Modules

`hardware` (typed `Probed<T>` = value or `"Unknown"`; Windows probe via DXGI/D3D12/Win32; CPUID for AVX2/name) ·
`coolfox` (checkout, `victory.exe`, game checks, outside-repo rule) · `victory_toml` (strict, like VIctory) ·
`paths` (env > toml > default, applied to the final child environment) · `preset` · `recommend` ·
`diagnostics` (14 checks, `Pass` only when really verified) · `engine` (`plan`, `process`, `LaunchEngine`) ·
`logs` · `cache` (conservative clear) · `settings` (`config.json`, atomic save, corruption recovery) · `api`.

## LaunchEngine

`validate()` collects every blocking problem at once; `prepare()` creates cache/data/log folders, refreshes the
Smooth Motion copy, opens the log file; `warm()` runs `victory warm --used --jobs 2` only if
`<cache>\pipelines\known-pipelines.bin` exists (same condition as the scripts) and aborts the launch if it fails;
`launch()` spawns `victory.exe` with explicit args, a **complete explicit environment**, the right working directory and
piped stdout/stderr; `monitor()` forwards output to the log store (and the preset's log file), detects exit and maps
it to `Exited` / `Failed` (friendly `UserError`, raw code only in `technical_details`) / `Stopped`; `stop()` asks the
process tree to close (`taskkill /PID n /T`, no `/F`) and kills it after a grace period (default 8 s).
Only one session can run at a time (`begin()` reserves it before the thread starts).

## Recommendation rules (launcher's own, since CoolFox has none)

Hard blockers: only what the README requires (D3D12, shader model 6.6, mesh shaders, AVX2, a hardware adapter).
Default: `pareto-residency`. `6gb` is recommended only when dedicated VRAM is known and <= 6.5 GiB, with
"Experimental / Not validated by the repository" warnings. Unknown facts lower the confidence and add warnings.
RAM below ~60 GiB adds a warning (README recommends 64 GB), never a blocker.

## Honest limits

* The Windows probe (`src/hardware/windows_probe.rs`) could not be compiled in the Linux environment this was written in
  (everything else is built and tested there). If it fails to build, the error is confined to that file; use
  `--no-default-features` meanwhile.
* The `Cargo.lock` pins older `toml`/`indexmap` versions (the authoring toolchain was Rust 1.75); `cargo update` is fine on your toolchain.
* `start_with_windows` and `minimize_to_tray` are stored settings; applying them (registry / tray) belongs to the UI phase.
* The repository's asset policy (`xtask`) only allows rs/toml/md/txt/json/lock/ps1/cmd/sh files. The Tauri UI
  (HTML/CSS/JS, icons) will need an explicit decision: either an allowlist entry for `launcher/ui/`, or keeping the UI in a separate repository.
