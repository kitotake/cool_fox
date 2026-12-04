# Changelog

Notable repository changes are recorded here. This log is not a substitute
for the complete Git history.

## Unreleased

### Added

- Generated environment-variable reference at `docs/env-vars.md`, verified by
  `cargo xtask env-docs --check`.
- Contributor and security policies, plus a third-party provenance register.
- Historical audit reports moved under `docs/reports/`, with provenance and
  status caveats.

### Changed

- CI now tests the root workspace with all features and checks the generated
  environment-variable reference.
- Updated the project README and launcher documentation to match the current
  repository structure and documented limitations.
- Launcher scripts now require an explicit `VICTORY_GAME_DIR`, and the Tauri
  UI loads local CSS/JavaScript under a content security policy that forbids
  inline script execution.

## 2026-12-04

### Added

- A dedicated Windows CI job for the separate launcher workspace.
- A performance and robustness roadmap based on the available benchmark
  records and earlier audits.

### Fixed

- Cache clearing now protects paths reached through Windows symlinks and
  junctions.
