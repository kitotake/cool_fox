# Command reference

### Start from PowerShell

Open PowerShell in the repository folder.

```powershell
# Open PowerShell in the repository root.

# Normal Pareto launch
.\Play-VIctory.cmd pareto-residency

# Launch and append frame timings to debug\victory-measure.log
.\Play-VIctory.cmd measure

# Install the Git hooks used by this repository
cargo xtask install-hooks
```

`pareto-residency` is the default recommended settings profile. The argument
`measure` enables info-level logging but otherwise keeps the same graphics
settings.

### Choose game, cache and save folders

```powershell
$env:VICTORY_GAME_DIR = 'D:\Games\MyDump'
$env:VICTORY_CACHE_DIR = 'D:\VIctory\cache'
$env:VICTORY_DATA_DIR = 'D:\VIctory\data'

# Optional: use a particular configuration file
$env:VICTORY_CONFIG = 'D:\VIctory\victory.toml'
```

Set `VICTORY_GAME_DIR` to the directory containing
`game_scarlett_master.exe`; the launcher does not search adjacent folders.

### Build

```powershell
# Standard release build
cargo build --release --locked -p victory

# Diagnostics build with frame capture and replay support
cargo build --profile diag --locked -p victory --features diagnostics

# Run both in sequence
cargo build --release --locked -p victory
cargo build --profile diag --locked -p victory --features diagnostics
```

The binaries are generated at:

```text
target\release\victory.exe
target\diag\victory.exe
```

### Run a title directly

```powershell
# Release build, Series X
.\target\release\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-x

# Release build, Series S
.\target\release\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-s

# Diagnostics build
.\target\diag\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-s

# Bind and inspect the executable without starting the title
.\target\release\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --console series-s

# Pass arguments to the title
.\target\release\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --execute -- --some-title-option
```

`--unimplemented zero` replaces unimplemented calls with zero. `--strict`
disables host pass-through. `trap` is the default behavior for
unimplemented calls.

```powershell
.\target\release\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-s --unimplemented zero
.\target\release\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-s --strict
```

The same title can be started from `cargo run`, which builds or uses the
current development state and then launches the executable:

```powershell
cargo run -p victory -- run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-s
cargo run -p victory --features diagnostics --profile diag -- run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-s
```

### Run through the PowerShell launcher

```powershell
# Normal settings
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe'

# Safer settings, without the newest performance paths
.\scripts\play.ps1 -Safe -Exe 'D:\Games\MyDump\game_scarlett_master.exe'

# Enable ray-traced indirect light
.\scripts\play.ps1 -RayTracing -Exe 'D:\Games\MyDump\game_scarlett_master.exe'

# Use the release binary instead of the diagnostics binary
.\scripts\play.ps1 -Build release -Exe 'D:\Games\MyDump\game_scarlett_master.exe'

# Override additional environment settings
.\scripts\play.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -More @{
    VICTORY_PANEL = '1'
    VICTORY_GPU_TIMING = '1'
}
```

### Configuration and inspection commands

```powershell
# Show resolved paths and validate configuration
victory config
cargo run -p victory -- config

# Inspect PE headers and imports
victory inspect 'D:\Games\MyDump\game_scarlett_master.exe'
victory inspect 'D:\Games\MyDump\game_scarlett_master.exe' --imports --exports

# Census imports in folders or files
victory census 'D:\Games\MyDump'
victory census 'D:\Games\MyDump' --missing
victory census 'D:\Games\MyDump' --strict --missing

# Show import-library exports
victory lib-exports 'C:\SDK\lib\my-import-library.lib'
victory lib-exports 'C:\SDK\lib\my-import-library.lib' --list

# Inspect shader containers
victory shader-info 'D:\Games\MyDump'
victory shader-info 'D:\Games\MyDump' --verbose --disasm
```

Use `target\release\victory.exe` or `target\diag\victory.exe` in place of
`victory` when the binary is not added to `PATH`.

### Shader commands

```powershell
# Translate and report shader support
victory translate 'D:\Games\MyDump'

# Translate with validation
victory translate 'D:\Games\MyDump' --validate --jobs 8

# Emit host pipelines too
victory translate 'D:\Games\MyDump' --validate --pipelines --jobs 8

# Print one result per program
victory translate 'D:\Games\MyDump' --validate --list

# Precompile every discovered shader into the shader cache
victory shaders 'D:\Games\MyDump' --jobs 8

# Precompile the configured game dump and save a report under debugs\
.\Play-VIctory.cmd shaders

# Translate only the shader hashes found in a run log
victory translate 'D:\Games\MyDump' --warm 'D:\Logs\victory-measure.log' --jobs 8

# Precompile every shader container in an alternative folder
target\diag\victory.exe shaders 'D:\Games\ShaderArchives'
```

### Pipeline warm-up commands

```powershell
# Warm only pipelines used by earlier runs
target\release\victory.exe warm --used --jobs 2

# Warm all known pipelines
target\release\victory.exe warm --jobs 8

# Recreate entries that were made previously
target\release\victory.exe warm --again --jobs 8

# Limit the number of pipelines processed
target\release\victory.exe warm --used --limit 500
```

The normal launcher runs `warm --used --jobs 2` automatically as soon as a
pipeline book exists.

### Tests and repository checks

```powershell
# Run the complete test suite
cargo test --workspace --locked

# Run only a crate
cargo test -p victory-core --locked
cargo test -p victory-gpu --lib --locked
cargo test -p victory-shader --lib --locked

# Run shader tests with a specific DXIL validator
$env:VICTORY_DXIL = 'C:\tools\dxc\bin\x64\dxil.dll'
cargo test -p victory-shader --lib --locked -- --test-threads=1

# Lints, like CI
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

# Asset-policy and repository checks
cargo xtask policy
cargo xtask install-hooks

# Format Rust source
cargo fmt --all

# Check formatting without changing files
cargo fmt --all -- --check
```

### Capture and replay diagnostics

Capture only with a diagnostics build:

```powershell
$env:VICTORY_RECORD = 'D:\VIctory\captures'
$env:VICTORY_RECORD_AT = '60'
$env:VICTORY_RECORD_FRAMES = '3'

target\diag\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-s
```

Replay a capture:

```powershell
# Replay the folder or its last capture
target\diag\victory.exe replay 'D:\VIctory\captures'

# Use five loops and detailed command timing
target\diag\victory.exe replay 'D:\VIctory\captures' --loops 5 --timing detailed

# Compare the unchanged frame with experiments
target\diag\victory.exe replay 'D:\VIctory\captures' --compare --skip-clamps --skip-hash-passes

# Replay a specific part
target\diag\victory.exe replay 'D:\VIctory\captures' --only 40..80

# Save the replay image elsewhere
target\diag\victory.exe replay 'D:\VIctory\captures' --image 'D:\VIctory\replay.png'

# Find a changing pixel
target\diag\victory.exe replay 'D:\VIctory\captures' --pixel 1234,567

# Move buffers to system memory or VRAM
target\diag\victory.exe replay 'D:\VIctory\captures' --buffers sysmem
target\diag\victory.exe replay 'D:\VIctory\captures' --buffers vram
```

Additional replay experiments and their explanations are listed in
[replay.md](replay.md).

### Useful diagnostic environment variables

```powershell
$env:VICTORY_LOG = 'victory_loader=trace,info'
$env:VICTORY_D3D12_DEBUG = '1'
$env:VICTORY_D3D12_GBV = '1'
$env:VICTORY_D3D12_DRED = '1'
$env:VICTORY_GPU_TIMING = '1'
$env:VICTORY_PANEL = '1'
$env:VICTORY_CAPTURE = 'D:\VIctory\frames'
$env:VICTORY_CAPTURE_FRAMES = '30,31,32'
$env:VICTORY_STACKS = '20,60'
$env:VICTORY_D3D12_WARP = '1'

target\diag\victory.exe run 'D:\Games\MyDump\game_scarlett_master.exe' --execute --console series-s
```

Remove a diagnostic override before the next session:

```powershell
Remove-Item Env:VICTORY_D3D12_DEBUG
Remove-Item Env:VICTORY_D3D12_GBV
Remove-Item Env:VICTORY_D3D12_DRED
Remove-Item Env:VICTORY_GPU_TIMING
Remove-Item Env:VICTORY_PANEL
```

