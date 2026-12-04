# ochin-nvidia optimized launcher preset for 6GB VRAM GPUs (e.g. RTX 3050 6GB Laptop, GTX 1660 Super)
# Single source of the 6GB settings: Play-VIctory-6GB.cmd only calls this script (no second copy to keep in sync).
# NOTE: UNVERIFIED preset (see tools/README-FUSION.txt). Only settings that this build's Rust code reads are exported;
# the ones it does not know yet are listed in the block "Not exported" below.
# Incorporates full community breakthrough architecture:
# - VICTORY_WINDOWS_BAR_MB=3072 (CPU-mapped VRAM via ReBAR, keeps shared system RAM <= 4.4GB instead of 7.5GB)
# - VICTORY_CARD_STEPS=2 (Executes memory buffer steps directly on GPU, saving 25-30ms CPU stall)
# - VICTORY_RELAY=2 (Asynchronous GPU landing, eliminating CPU wait-for-card stalls)
# - VICTORY_CARD_ROOM_FOR_BUFFERS=1 & MIN_KB=64 (All title buffers in VRAM, eliminating 30ms CPU compare)
# - VICTORY_SKIP_PIPELINES (optional hash list; the log prints the hashes of the ray-tracing pipelines left out)
# - Anti-black texture controls (VICTORY_KEEP_SHOWN=1 + VICTORY_AMBIENT=0.85)
# - Native mouse camera look (PR #9)
param(
    [Parameter(Mandatory = $true)][string]$Game,
    [string]$Cache = "$env:LOCALAPPDATA\ochin-nvidia\cache-opt",
    [string]$Data = "$env:LOCALAPPDATA\ochin-nvidia\data",
    # Empty = VICTORY_EXE, else target\release\victory.exe of this tree (worked out below: a default computed here ended
    # with an empty $PSScriptRoot, and the first run looked for "\..\target\release\victory.exe").
    [string]$Exe = "",
    [ValidateSet("series-s", "series-x")][string]$Console = "series-s",
    [double]$FrameIntervalMs = 0.0,
    # 720 = the title's own upscaler default (2/3 of 1080); 540 renders at 960x540 and upscales.
    [ValidatePattern('^(\d{3,4})?$')][string]$Resolution = "720",
    [string]$DisplayMode = "1280x720",
    [switch]$NoSmoothMotion,
    [int]$WindowsBarMB = 3072,
    [int]$CardBuffersMb = 1024,
    # Fixed cap (MB) on host texture copies. While it is set the card-budget rule of resource.rs `room()` is not
    # used (see "Texture memory" below); 0 leaves VICTORY_TEXTURE_BUDGET_MB unset: the adaptive rule runs.
    [int]$TextureBudgetMB = 2500,
    # Extra pipelines to leave out (VICTORY_RT_LEFT_OUT): "traces" = every program that walks ray-tracing structures
    # (found by decoding the code), or name fragments, e.g. "traces,CS_RTShadowTrace". Empty: not asked.
    [string]$RtLeftOut = "",
    [string]$LogFilter = "warn,victory_gpu::pipeline::make=info",
    # Light that stands in for the ray-traced indirect light (ambient.rs): the share of the estimate, 1 = all of it.
    # Without rays the title's own pass leaves shadowed areas black and, in blocks of tiles, what its probes held.
    [double]$Ambient = 0.85,
    # Skip the warming of the host pipelines a previous run recorded (a first run with a new -Cache has none to warm).
    [switch]$NoWarm,
    [string]$Log = "$env:TEMP\ochin-nvidia-6gb.log"
)

foreach ($v in "VICTORY_CAPTURE", "VICTORY_CAPTURE_FRAMES", "VICTORY_DUMP_TARGETS", "VICTORY_LEVELS_ON_DEMAND", "VICTORY_SKIP_PIPELINES", "VICTORY_TEXTURE_BUDGET_MB", "VICTORY_TEXTURE_ROOM_PERCENT", "VICTORY_CARD_ROOM_FOR_TARGETS_MB") {
    Remove-Item "Env:$v" -ErrorAction SilentlyContinue
}

New-Item -ItemType Directory -Force $Cache, $Data | Out-Null

$env:VICTORY_CACHE_DIR = $Cache
$env:VICTORY_DATA_DIR = $Data
$env:VICTORY_DISPLAY_MODE = "$DisplayMode"
$env:VICTORY_WINDOW_MAX = "$DisplayMode"
if (-not $env:VICTORY_KEYS) {
    $env:VICTORY_KEYS = "25:Enter,30:Enter,35:Enter,40:Enter,45:Enter,50:Enter,55:Enter"
}

# 16 GB PC RAM optimization (keeps system RAM flat at ~4.4 GB via Resizable BAR)
$env:VICTORY_WINDOWS_BAR_MB = "$WindowsBarMB"

# GPU-side steps and asynchronous landing (eliminates 25-30ms submitting thread stalls)
$env:VICTORY_CARD_STEPS = "2"
$env:VICTORY_RELAY = "2"
$env:VICTORY_RELAY_COPY = "1"
$env:VICTORY_WIDE_BACK = "1"
$env:VICTORY_CARD_REHASH_RUNS = "1"
$env:VICTORY_JOIN_COPIES = "1"
$env:VICTORY_LAND = "1"
$env:VICTORY_LAND_THREADS = "8"
$env:VICTORY_LAND_SKIP = "1"
$env:VICTORY_LAND_BESIDE = "1"
$env:VICTORY_LAND_TAKEN = "1"
$env:VICTORY_INDIRECT_WINDOW = "1"
$env:VICTORY_INDIRECT_BATCH = "2"
# 1, not auto: with auto the dorm took 260 ms a frame against 125 (comment of side_by_side() in victory-hle xmem.rs).
$env:VICTORY_MAP_THREADS = "1"
$env:VICTORY_TITLE_PRIORITIES = "0"
$env:VICTORY_HELPER_PRIORITY = "1"
$env:VICTORY_RAW_VIEW_CLAMP = "1"
$env:VICTORY_CARD_AWAKE = "1"
$env:VICTORY_SHOW_AFTER = "1"
$env:VICTORY_THIN = "1"
$env:VICTORY_THIN_THREADS = "8"
$env:VICTORY_JOIN_PARTS = "8"
$env:VICTORY_REFRESH_FRONT = "1"
$env:VICTORY_UPLOAD_AHEAD = "1"
$env:VICTORY_TEXTURE_NO_WAIT = "1"
$env:VICTORY_WAIT_RESIDENT = "0"
$env:VICTORY_PRELUDE_POOL = "1"

# Card buffers in VRAM (forces all buffers into card memory for hardware compare)
$env:VICTORY_CARD_ROOM_FOR_BUFFERS = "1"
$env:VICTORY_CARD_BUFFERS_MIN_KB = "64"
$env:VICTORY_CARD_BUFFERS_MIN_MB = "1"
$env:VICTORY_CARD_BUFFERS_MB = "$CardBuffersMb"
$env:VICTORY_INDIRECT_REST = "0"
$env:VICTORY_HEAP_BUFFER_INTERVAL = "2"

# VRAM headroom management and high-throughput streaming for 6GB GPUs
# Texture memory. With VICTORY_TEXTURE_BUDGET_MB set, resource.rs room() answers `filled < limit` and never looks at the
# card's budget, VICTORY_TEXTURE_ROOM_PERCENT, nor the room kept for card buffers and render targets: so those two are
# not set here (they would do nothing), and VICTORY_CARD_ROOM_FOR_TARGETS_MB keeps its default of 3072 (measured
# 2.3-3.1 GB in resource.rs targets_room_kept; 450 was below even the 652 MB measured before the world).
# Fixed cap + targets + card buffers must fit the card's budget, or the system moves card memory into the PC's.
if ($TextureBudgetMB -gt 0) { $env:VICTORY_TEXTURE_BUDGET_MB = "$TextureBudgetMB" }
$env:VICTORY_PIPELINE_BOOK = "1"
$env:VICTORY_BAKE_EXACT = "1"

# Texture streaming throughput and quick recovery (eliminates wax doll / delayed skin textures)
$env:VICTORY_TEXTURE_STAGE_MB = "256"
$env:VICTORY_TEXTURE_STAGE_MS = "400"
$env:VICTORY_EARLY_TEXTURES_MS = "32"

# Picture fixes, lighting and anti-black-texture controls
$env:VICTORY_KEEP_SHOWN = "1"
$env:VICTORY_AMBIENT = $Ambient.ToString([Globalization.CultureInfo]::InvariantCulture)
$env:VICTORY_AMBIENT_SPECULAR = "0.5,0.0"
$env:VICTORY_AMBIENT_AIR = "1.5"
$env:VICTORY_WATER_TILE_SLOTS = "1"
$env:VICTORY_PIPELINE_WAIT_MS = "10000"
$env:VICTORY_FULL_CARD_PASS = "1"
$env:VICTORY_REUPLOAD_WHEN_FULL = "1"
$env:VICTORY_DYNAMIC_SLOTS = "524288"

# Ray tracing off. What this build does, and what is checked in the log ("ray tracing switches", "ray tracing off: ..."):
#  - VICTORY_BVH_BUILDER=0: the structure builder's dispatches are dropped (draw.rs) and none of its pipelines is made;
#  - VICTORY_RT_RESOLVE=0 / VICTORY_ACTIVATE_RAYS=0: CS_RaytracingResolve and CS_ScreenProbes_ActivateRays pipelines are
#    left out (pipeline/make.rs left_out), whatever an earlier setting of this window said;
#  - VICTORY_BVH_MISS=1: the traversal programs that still run end at the root (every ray misses);
#  - -RtLeftOut: leaves those traversal programs out too, when asked for (off: their outputs are then not written, and
#    the ambient stand-in has not been checked against that).
$env:VICTORY_BVH_BUILDER = "0"
$env:VICTORY_BVH_MISS = "1"
$env:VICTORY_RT_RESOLVE = "0"
$env:VICTORY_ACTIVATE_RAYS = "0"
if ($RtLeftOut) { $env:VICTORY_RT_LEFT_OUT = $RtLeftOut } else { Remove-Item Env:VICTORY_RT_LEFT_OUT -ErrorAction SilentlyContinue }
$env:VICTORY_LOG = $LogFilter

# VICTORY_FRAME_INTERVAL_MS is not read by this build (the frame limiter bypass was left out of the fusion).
if ($PSBoundParameters.ContainsKey('FrameIntervalMs')) {
    Write-Warning "-FrameIntervalMs ignored: VICTORY_FRAME_INTERVAL_MS does not exist in this build."
}

# Upscaler and console preset
# Use title's own temporal upscaler (OWN_UPSCALER=1) to eliminate FSR's 200ms compute pass overhead on RTX 3050
$outHeight = if ($Console -eq "series-x") { 2160 } else { 1080 }
if ($Resolution) {
    $scaleVal = [int]$Resolution / $outHeight
    # The runtime ignores a scale outside 0.2..1.0 (hooks.rs `parse_scale`) and renders at native size: say so here instead.
    if ($scaleVal -lt 0.2 -or $scaleVal -gt 1.0) {
        throw "-Resolution $Resolution must be between $([int]($outHeight * 0.2)) and $outHeight for $Console (0.2 to 1.0 of the output height)."
    }
    $env:VICTORY_RENDER_SCALE = $scaleVal.ToString('0.####', [Globalization.CultureInfo]::InvariantCulture)
} else {
    $env:VICTORY_RENDER_SCALE = "0.5"
}
$env:VICTORY_OWN_UPSCALER = "1"
$env:VICTORY_SUBMIT_FRAMES = "2"
$env:VICTORY_NO_WATCHDOG = "1"

# Not exported: the following settings are not read anywhere in this build's code (checked with grep on *.rs).
# Re-enable one only once its code has been ported:
#   VICTORY_RESOLUTION = "$DisplayMode"
#   VICTORY_GAMEPAD_MOUSE = "1"
#   VICTORY_SCRATCH_BAR = "1"
#   VICTORY_THREAD_TICKET = "1"
#   VICTORY_BAKE_ROOM_PERCENT = "80"
#   VICTORY_BAKE_SOURCES = "1"
#   VICTORY_EVICT_COLD = "1"
#   VICTORY_EVICT_SPAN_MS = "1000"
#   VICTORY_EVICT_BYTES_MB = "128"
#   VICTORY_RELOOK_MS = "2000"
#   VICTORY_AMBIENT_MOST = "2"
#   VICTORY_WATER_LIGHT = "1"
#   VICTORY_NAN_SCRUB = "1"
#   VICTORY_PIPELINE_WAIT_ONCE = "1"
#   VICTORY_COMPOSE = "1"
#   VICTORY_FRAME_INTERVAL_MS, VICTORY_STREAMLINE_DIR, VICTORY_FIDELITYFX_DIR

# Optional: a hand-made list of 16-digit shader hashes to drop. Not needed for ray tracing any more: the pipelines are
# found by name and by their code (see above), and the log lists their hashes.
$rtList = Join-Path $PSScriptRoot "rt_off_hashes.txt"
if (Test-Path $rtList) {
    $env:VICTORY_SKIP_PIPELINES = (Get-Content $rtList -Raw).Trim()
}

# (victory-settings.txt is not read by this build and was overwritten on every launch: no longer written.)
if (-not $Exe) {
    $Exe = if ($env:VICTORY_EXE) { $env:VICTORY_EXE } else { Join-Path $PSScriptRoot "..\target\release\victory.exe" }
}
if (-not (Test-Path $Exe)) {
    Write-Error "No $Exe. Build it first: cargo build --release --locked -p victory"
    exit 2
}
if (-not (Test-Path $Game)) {
    Write-Error "No $Game. Pass the game_scarlett_master.exe of your own dump with -Game."
    exit 2
}
$Exe = (Resolve-Path $Exe).Path
$Game = (Resolve-Path $Game).Path
# Which build runs: the one asked for, with its date, and a warning if another build of this tree is newer.
$built = (Get-Item $Exe).LastWriteTime
Write-Host "Runner: $Exe (built $built)"
foreach ($other in "diag", "debug") {
    $o = Join-Path (Split-Path (Split-Path $Exe)) "$other\victory.exe"
    if ((Test-Path $o) -and ((Get-Item $o).LastWriteTime -gt $built)) {
        Write-Warning "$o is newer than the runner above; this launcher runs $Exe on purpose (-Exe to change)."
    }
}

# Auto-maintain and run native victory.exe
$targetExe = $Exe

Write-Host "Starting ochin-nvidia 6GB preset (Executable: $(Split-Path -Leaf $targetExe), Console: $Console, Windows BAR: ${WindowsBarMB}MB, Card Steps: 2, Relay: 2)..."
# Warm the host pipelines a previous run recorded, as Play-VIctory.cmd does (the old 6GB launcher went through it).
# Without it they are made while playing and their draws are dropped meanwhile: the 27/11 runs show 462-775 draws a
# frame dropped and up to 349 pipelines being made. The first run on a cache folder records them (VICTORY_PIPELINE_BOOK).
if (-not $NoWarm -and (Test-Path (Join-Path $Cache "pipelines\known-pipelines.bin"))) {
    Write-Host "Warming previously used host pipelines..."
    & $targetExe warm --used --jobs 2
    if ($LASTEXITCODE -ne 0) { Write-Error "warm failed with code $LASTEXITCODE"; exit $LASTEXITCODE }
}
# The three paths below reach cmd.exe inside double quotes: cmd still expands %VAR% there, and a double quote
# ends them. Better refused here than run as something else.
foreach ($item in @(@{ Name = 'Exe'; Value = $targetExe }, @{ Name = 'Game'; Value = $Game }, @{ Name = 'Log'; Value = $Log })) {
    if ($item.Value -match '["%\r\n]') {
        Write-Error "-$($item.Name) holds a double quote, a percent sign or a line break, which cmd.exe would read as its own: $($item.Value)"
        exit 2
    }
}
Push-Location (Split-Path $targetExe)
try {
    # This build has no `play` subcommand: `run` is the only way to start the title.
    cmd.exe /c "`"$targetExe`" run `"$Game`" --console $Console --execute > `"$Log`" 2>&1"
} finally {
    Pop-Location
}
$code = $LASTEXITCODE
Write-Host "Finished with code $code; log: $Log"
# Proof that this run did not trace rays: the lines the build writes about it.
$proof = Select-String -Path $Log -Pattern "ray tracing" -ErrorAction SilentlyContinue | Select-Object -First 8
if ($proof) { $proof | ForEach-Object { Write-Host $_.Line } } else { Write-Warning "No 'ray tracing' line in the log: the title did not reach its first pipeline, or this build predates the switches line." }
exit $code
