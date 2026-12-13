# Contributing

Thanks for helping improve cool_fox. The project is experimental, Windows- and
D3D12-focused, and subject to the source and asset restrictions in
[docs/asset-policy.md](docs/asset-policy.md).

## Before opening a change

- Keep title binaries, assets, captures, shader dumps, extracted tables, and
  other title-derived data out of the repository and all test fixtures.
- Prefer small changes with a focused test. Preserve existing behavior unless
  the change explicitly documents an intentional behavior difference.
- Do not add a dependency, generated binary, or license exception without
  explaining its purpose and provenance.
- Changes to third-party code, licensing, assets, or `unsafe` require explicit
  human review.

## Validation

Use the pinned toolchain from `rust-toolchain.toml` and run the checks relevant
to the changed crate:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --all-features --locked
cargo test --manifest-path launcher/Cargo.toml --locked
cargo xtask policy
cargo xtask env-docs --check
```

Tests that need D3D12 hardware or `dxil.dll` may skip when those are
unavailable. State clearly which tests actually ran; a successful software
test run is not GPU validation. Do not add screenshots or other title-derived
test outputs to the repository.

## Documentation and language

Use English for contributor-facing documentation and code comments. Dated
working notes may be in French if their status and date are clear. Keep
performance claims tied to a reproducible measurement and identify hardware,
commit, settings, and limitations.

## AI-assisted contributions

AI-assisted changes are welcome only when a human contributor verifies the
result, understands the change, and takes responsibility for it. Do not
present AI output as clean-room work. A clean-room implementation must be
performed by a contributor who has not consulted the restricted source.
