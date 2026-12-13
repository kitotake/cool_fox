# Third-party code and data register

This is a working provenance register, **not legal advice or clearance to
redistribute**. Entries marked unverified need review against the exact
upstream commit and license text before a release. This register does not
assert that every repository named below contributed code to the current
tree.

| Source or material | Provenance known in this checkout | License/status | Follow-up |
|---|---|---|---|
| [VIctory](https://github.com/Marvisak/VIctory) | Base runtime and upstream crates are acknowledged in `README.md`. | Repository declares GPL-3.0-or-later; exact provenance review pending. | Verify licenses and notices at the revisions actually imported. |
| [fxceless/victory-fork](https://github.com/fxceless/victory-fork) | Acknowledged as the fork this project started from. | Unverified here. | Identify imported commits/files and verify upstream license and notices. |
| [DexNom/VIctory](https://github.com/DexNom/VIctory) | Credited for ray-tracing, cube-gradient, and sparse-texture work. | Unverified here. | Verify the corresponding commits and license. |
| [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD) | Credited for ambient-light and pipeline-worker ideas. | Unverified here. | Verify source revisions and attribution requirements. |
| [FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY) | Repository is named in the credits. | Unverified here. | Determine whether code was imported; verify license if applicable. |
| [myokex/victory-amd](https://github.com/myokex/victory-amd) | Credited for memory-guard and title-memory work. | Unverified here. | Verify source revisions and attribution requirements. |
| Geckomacabre and cxy0072019-sketch | Credited for texture read-back work. | Unverified here. | Identify relevant contributions and verify notices. |
| `ochin-nvidia` | Discussed in the fusion and audit documents; exact imported changes need provenance review. | Unverified here. | Match behavior to upstream commits and verify license before redistribution. |
| [XCL](https://github.com/ivall/xcl) | `crates/victory-loader/src/console_insn.rs` and `console_insn_decode.rs` explicitly identify code as ported from XCL. | The source comment identifies GPL-2.0-only. Compatibility with this repository's GPL-3.0-or-later declaration is unresolved. | Code is frozen pending legal review or written permission. Do not claim clean-room provenance. |
| `crates/victory-formats/src/bcpack-tables.bin` | The asset-policy document says these tables are not covered by the repository license; extraction provenance is not recorded. | Unresolved. | Keep the current behavior unchanged pending provenance and legal review; do not treat this register as permission to redistribute. |
| `crates/victory-formats/src/texture.rs` | Contains an SPDX MIT identifier. | MIT, subject to confirming original attribution and notice. | Verify source and retain required notice. |
| `launcher/src-tauri/icons/icon.ico` | Documented as project artwork. | Project attribution/provenance should be recorded. | Confirm author and source asset before redistribution. |

## Release gate

Before publishing source or binaries, review this register against the exact
commits and files, preserve required copyright/license notices, and resolve
the XCL and BCPack entries with the relevant rights holders or qualified
counsel. A project-level license field does not relicense third-party work.
