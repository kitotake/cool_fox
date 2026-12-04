# TODO

> Statut : liste historique, rédigée le 2026-11-28 et remplacée par
> [`ROADMAP.md`](../ROADMAP.md). Les références de branches/commits y sont à
> revérifier; ne pas suivre cette liste comme une feuille de route actuelle.
**Bloquant** : un environnement Windows avec Rust 1.98.1 (MSVC) ; idéalement un GPU AMD et un NVIDIA.
1. Compiler `fusion/staging-unverified` ; si échec, bisecter les cherry-picks.
2. Lancer `cargo test` sur le baseline puis sur chaque commit retenu.
3. Prioriser P0 : 70c0bdd (bornes PSO), aaf748a (clamp vues raw), 9a7267c (BC7 mode 4/5, à relire).
4. Fusion manuelle des 6 conflits de `descriptor/host.rs` (b5feed1/e2180a7 sont des doublons ; 691feff ; 6d94a7b ; 9b22f3a).
5. Relire `draw.rs` pour 29d9f45 (bind des heaps sans allocation), candidat P1.
6. Comparer en profondeur shader cache / warm-up / compilation asynchrone (non fait).
7. Évaluer un équivalent AMD de la fenêtre BAR (SAM) à partir des presets d'ochin.
8. Relire la licence/attribution des ports tiers (fxceless, CuteBooty/victory-8gb, DexNom).
9. Rejeté pour l'instant : presets 360p/480p par défaut, `FRAME_INTERVAL_MS`, `SKIP_PIPELINES`, `THIN_GATE` par défaut.
