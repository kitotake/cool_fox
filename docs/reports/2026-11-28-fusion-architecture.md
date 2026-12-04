# FUSION_ARCHITECTURE

> Statut : rapport historique, rédigé le 2026-11-28. Les branches et états
> mentionnés ne sont pas une description du checkout actuel.

Principe : `cool_fox` reste maître. Les changements d'ochin entrent par `git cherry-pick -x` (auteur + hash conservés), un à la fois, sur branche dédiée, jamais par merge global.

## Branches
| Branche | Contenu | État |
|---|---|---|
| `main` (tag `baseline-cool_fox-4117419`) | cool_fox d'origine | intact |
| `fusion/ochin-audit` | **ce document + rapports** (aucun code modifié) | documentation seule |
| `fusion/staging-unverified` | 37 cherry-picks séquentiels d'ochin, 30 laissés de côté pour conflit | **NON COMPILÉ, NON TESTÉ** |
| `ochin-nvidia` | dépôt original, non modifié, tag `baseline-ochin-*` | intact |

## Flux par système
```
COOL_FOX ORIGINAL → OCHIN → ANALYSE → DÉCISION → ADAPTATION → ÉTAT
```
| Système | cool_fox | ochin | Décision | État |
|---|---|---|---|---|
| Recompilateur `emit/` | riche en tests, lowering Wave64 | Wave32 NVIDIA | **A** conserver ; D pour `THREAD_TICKET` | rien appliqué (conflits) |
| Cache pipeline | conversion dupliquée possible | single-flight [LU] | **B** | dans staging (OK), non compilé |
| Flux PSO | lecture sans bornes | bornes + tests [LU] | **B / P0** | dans staging (OK), non compilé |
| Vues raw | non bornées | clamp [LU] | **B / P0-P1** | dans staging (OK), non compilé |
| Pool preludes | absent | opt-in [LU partiel] | **B opt-in / P2** | dans staging |
| Descripteurs / textures (`descriptor/host.rs`) | version cool_fox | 6 commits en conflit | **C** | **non fait** : fusion manuelle requise |
| Limiteur d'images | interne | contournable via env | **E** par défaut | non appliqué (conflit) |
| Presets de lancement | `Play-VIctory(-6GB).cmd` | `play-6gb/nvidia.ps1` | **A** + ajout optionnel | `play-6gb.ps1`, `play-nvidia.ps1` présents dans staging |

## Règle pour valider une étape (non exécutée ici)
baseline → un commit → `cargo build` → `cargo test` → `scripts/bench.ps1` → comparaison → conserver/revert.
Aucune étape de cette boucle après « un commit » n'a pu être exécutée dans cet environnement.
