# SHADER_ANALYSIS — analyse partielle

> Statut : rapport historique et partiel, rédigé le 2026-11-28. Il ne décrit
> pas nécessairement les sources de shader du checkout actuel.

> **Limite importante** : cette analyse est incomplète. Le code des shaders et des PSO n'a pas été lu ligne à ligne ; elle repose sur la structure des dépôts, les statistiques de diff et quelques diffs lus. Aucune compilation, aucun profilage.

## Ce que les dépôts sont réellement
- **0 fichier `.hlsl/.hlsli/.fx`** dans les deux dépôts. Il n'y a pas de shaders HLSL écrits à la main à comparer.
- Les shaders sont produits par un **recompilateur** (`crates/victory-shader`, module `emit/`) qui traduit du bytecode console en DXIL pour D3D12. La comparaison pertinente porte donc sur le *lowering* (Wave64/Wave32, mémoire, BVH, rectangles), pas sur du HLSL. La section « HLSL / Shader Model / mesh shaders » de la mission ne s'applique pas telle quelle.

## Où chaque projet a investi (mesuré par `git diff --stat` vs ancêtre)
| Zone | cool_fox | ochin-nvidia |
|---|---|---|
| `emit/lower.rs` | +686 lignes | +289 lignes |
| `emit/mod.rs` | +246 | +42 |
| Tests d'emission | ~ +4 700 lignes (bvh, diag, memory, opcode, stride, valu, wave64, rectangle) | +487 `valu_tests`, +78 `wave64_tests` |
| Nouveaux modules | `rectangle.rs`, `opcode_audit.rs` | `halves.rs`, `water_tile_slots.rs` |
| Cache de pipeline (`victory-pipeline/cache.rs`) | inchangé | +66 (single-flight) |
| Création de PSO (`victory-gpu/pipeline*.rs`) | inchangé | validation de stream (#350), `pipeline/make.rs`, skipping |

## Constats
1. **Cache de pipeline** [LU] : `Cache` est un magasin adressé par contenu (clé = hash) sous le dossier de cache utilisateur. Dans cool_fox, N threads manquant la même clé convertissent N fois ; la version d'ochin (54ddcff) n'en fait qu'une. Gain attendu : moins de CPU au démarrage / warm-up. **Non mesuré.** → adopter (cat. B, P1).
2. **Création de PSO** [LU] : `create_stream` lit le *pipeline state stream* fourni par le titre sans vérifier les tailles dans cool_fox ; ochin ajoute les bornes (70c0bdd). C'est un correctif de sûreté mémoire → adopter (B, P0).
3. **Lowering Wave32/Wave64** [TITRE] : les deux forks modifient `lower.rs`/`mod.rs` dans des directions différentes (cool_fox : exactitude + audit d'opcodes ; ochin : lanes Wave32 NVIDIA, tuiles d'eau, `THREAD_TICKET`). Ce sont les fichiers les plus risqués de la fusion. → **ne pas fusionner automatiquement** ; revue manuelle fonction par fonction, avec les tests de `cool_fox` comme filet (cat. D pour `THREAD_TICKET`).
4. **Skipping de pipelines** (`VICTORY_SKIP_PIPELINES`) [TITRE] : réduit la charge GPU en ne créant/dessinant pas certains pipelines. Ce n'est pas une optimisation à iso-rendu ; à garder strictement opt-in.
5. **Shader cache / warm-up / compilation asynchrone** : `shader_cache.rs` existe (ochin ajoute `VICTORY_PAIRED_SHADER_DIR` pour des shaders Wave32 appariés, diagnostic). `cool_fox` a un mode de précompilation dans `Play-VIctory.cmd`. **Je n'ai pas comparé ces mécanismes en profondeur.** Reste à faire (TODO).

## Rien n'est affirmé sur RDNA vs RTX au niveau ISA
Les différences de largeur de wave (Wave64 historique AMD/console vs Wave32 NVIDIA) expliquent pourquoi ochin a besoin d'un lowering Wave32 dédié. Mais je n'ai pas vérifié le détail de l'implémentation ni son effet sur AMD.
