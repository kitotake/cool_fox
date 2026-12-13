# cool_fox Launcher

The launcher is a separate Windows application layered over the
`coolfox-launcher-core` backend. Its repository contains a Tauri shell in
`src-tauri/` and a frontend entry point in `ui/index.html`. The launcher starts
the existing `victory.exe`; it does not replace the runtime or guarantee game
performance.

## Workspaces

- `launcher/core/`: testable launcher backend and process-control logic.
- `launcher/src-tauri/`: Tauri desktop shell; separate Cargo workspace.
- `launcher/ui/`: frontend assets.

The Tauri shell is intentionally not part of the root Rust workspace. The
backend remains independently testable without building the shell.

## Backend checks

From the repository root:

```powershell
cargo test --manifest-path launcher/Cargo.toml --locked
cargo clippy --manifest-path launcher/Cargo.toml --all-targets --locked -- -D warnings
```

These commands test and lint `launcher/core`. They do not build the Tauri
desktop shell or validate WebView behavior.

## Tauri shell

Building or running the desktop shell requires the Windows toolchain and
WebView2 prerequisites expected by Tauri. The shell's Cargo manifest is
`launcher/src-tauri/Cargo.toml`; its application configuration is
`launcher/src-tauri/tauri.conf.json`. The CI currently does not build this
workspace, so a successful backend CI run is not evidence that the shell
builds.

## Security and limitations

The launcher is not a sandbox. The title process it starts runs native code
with the user's permissions. Review [the repository security policy](../SECURITY.md)
before running untrusted files.

The backend validates configuration and manages process launch, logging,
settings, diagnostics and cache operations. Hardware probes can report
unknown values, and profile recommendations are guidance rather than
validated performance results. See the source in `core/src/` for the
authoritative current behavior.
