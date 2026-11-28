# PERFORMANCE_REPORT

## Résultat : **aucune mesure**
- Environnement d'audit : Linux sans GPU, sans Windows, sans Rust (`static.rust-lang.org` inaccessible ; toolchain requise 1.98.1, cible `x86_64-pc-windows-msvc`).
- Baseline FPS / frametime / 1 % low / VRAM / RAM / temps shaders / PSO : **non mesuré**.
- Compilation, `cargo test`, `scripts/bench.ps1` : **non exécutés**.

## Ce qui est de l'ordre de l'hypothèse (aucune preuve chiffrée)
- Single-flight du cache : moins de CPU au démarrage.
- Pool de preludes, bind de heaps sans allocation, traversée unique des slots : gain CPU/frame probable, ampleur inconnue.
- Les chiffres du README d'ochin (RTX 3050 6 Go) sont des **affirmations non vérifiées** ici.

## Ce qui a été vérifié
Seulement la mécanique Git : ancêtre commun, licences, applicabilité des patchs (voir COMPARISON_REPORT §3) et lecture de 3 diffs (54ddcff, 70c0bdd, aaf748a).

## Protocole à lancer sur une machine Windows (une modification à la fois)
`git checkout -b trial/<nom> baseline-cool_fox-4117419` → `git cherry-pick -x <hash>` → `cargo build --release` → `cargo test` → `scripts\bench.ps1` (3+ passes) → comparer au baseline → garder ou `git revert`.
