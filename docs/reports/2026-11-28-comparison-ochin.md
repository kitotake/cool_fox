# COMPARISON_REPORT — cool_fox vs ochin-nvidia

> Statut : rapport historique, audit statique du 2026-11-28. Les états de
> branches et conclusions de provenance doivent être revérifiés avant usage.

> Statut : audit **statique** (Git + lecture de code). Aucune compilation ni mesure n'a été possible (voir `../performance/report-2026-12-04.md`).
> Niveau de preuve noté pour chaque point : **[LU]** diff lu en détail, **[TITRE]** déduit du message de commit seulement.

## 1. Provenance et licences [vérifié]
- Les deux dépôts sont des forks de **VIctory** (Marvisak) via `avatarmanz/VIctory-7900XTX`. Ancêtre commun : `0a43566` (2026-11-25).
- Depuis cet ancêtre : `cool_fox` +16 commits (kitotake 8, codec_d 6, nomore1llusions 2) ; `ochin-nvidia` +76 commits (Washington 40, trustno1-coder 22, + 8 contributeurs).
- Licence : **GPL-3.0-or-later des deux côtés**, fichiers `LICENSE` identiques octet par octet, `Cargo.toml` identiques sur ce champ. Fusion juridiquement compatible dans le sens ochin → cool_fox.
- Les deux README annoncent une exception d'actifs (`docs/asset-policy.md`) : à relire avant toute redistribution de binaires.
- `ochin-nvidia` cite `XCL` (GPL-2.0-only) comme « lu, aucun code repris ». **Ne rien reprendre de XCL** (GPL-2.0-only incompatible avec GPL-3.0).
- Attribution : beaucoup de commits d'ochin sont eux-mêmes des portages d'autres forks (fxceless PR 1266, 1189, 927, 1216 ; CuteBooty/victory-8gb ; DexNom…) et portent `Co-Authored-By: Claude`. L'intégration doit se faire par `git cherry-pick -x` (conserve auteur + hash source) et non par copier-coller.

## 2. Orientation des deux projets
| | cool_fox | ochin-nvidia |
|---|---|---|
| Cible | AMD (héritage 7900 XTX) + travail récent sur le **recompilateur de shaders** | **NVIDIA RTX** de milieu/bas de gamme (RTX 3050 6 Go, 5060 Ti), 16 Go de RAM |
| Delta depuis la base | 87 fichiers, +15 753 / −1 030 ; surtout `victory-shader/emit` (+ ~5 000 lignes de tests) | 77 fichiers, +7 543 / −544 ; surtout `victory-gpu`, scripts de lancement, loader |
| Axe | Exactitude/couverture du lowering Wave64→DXIL, diagnostics, `scripts/bench.ps1`, résidence 32 Go | Débit : streaming de textures, descripteurs dynamiques, pools, limiteur d'images, presets 6 Go |

Constat : **les deux forks ne se recouvrent presque pas**. `cool_fox` a investi dans le shader recompiler (`emit/`), `ochin` dans le runtime GPU (`victory-gpu`) et le lancement. C'est une bonne nouvelle pour la fusion, mais aussi la raison des 16 fichiers en conflit : les deux ont touché `emit/lower.rs`, `emit/mod.rs`, `descriptor/host.rs`, `host.rs`.

## 3. Faisabilité mécanique (mesurée)
- `git cherry` : **0/67** commits d'ochin déjà présents à l'identique dans cool_fox.
- Merge global en dry-run : **16 fichiers en conflit** (README, compose.rs add/add, descriptor/host.rs, draw.rs, frame.rs, host.rs, pipeline/make.rs, queue.rs, queue/behind.rs, texture.rs, gameinput.rs, 5 fichiers `emit/`).
- Cherry-pick **isolé** : 18 OK / 49 conflits (pessimiste : dépendances entre commits).
- Cherry-pick **séquentiel** : **37 OK / 30 conflits** (dont ~12 README/scripts). Branche `fusion/staging-unverified`.
- « S'applique sans conflit » **ne veut pas dire « compile »** : aucune de ces 37 intégrations n'a été compilée.

## 4. Décisions (détail dans 2026-11-28-nvidia-optimizations.md)
Voir `2026-11-28-fusion-architecture.md` pour le flux par système. Résumé : conserver `emit/` de cool_fox (A), adapter les durcissements/caches du runtime (B), refuser les presets de lancement NVIDIA comme défaut (E).
