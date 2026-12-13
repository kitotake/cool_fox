# Feuille de route — performance, rendu et robustesse

Mise à jour : 2026-12-04. Ce document transforme les constats de
[`findings.md`](./findings.md), de l'[audit du 1er décembre](./audit-2026-12-01.md),
des [rapports historiques](./reports/README.md) et des mesures locales en étapes vérifiables.
Il ne promet aucun gain de FPS avant mesure sur la machine concernée.

## Niveaux de preuve

- **[mesuré]** : valeur tirée d'une capture de benchmark identifiée.
- **[code]** : comportement vérifié dans le dépôt ou par un test.
- **[docs]** : constat repris d'un rapport existant, non revérifié ici.
- **[hypothèse]** : piste à tester, pas une cause établie.
- **[à faire]** : action avec un critère d'acceptation explicite.

## État de départ — 2026-12-04

- **[code]** Le commit de référence audité le 2026-12-04 est
  `3b2b44c` (`main`). Les changements entrepris après cet audit sont des
  modifications locales non committées et ne font pas partie de ce commit.
  Les branches `fusion/staging-unverified` et `fix/wave32-translation` ne
  sont pas présentes dans les références locales examinées; retrouver leurs
  commits avant de s'appuyer dessus.
- **[code]** La CI contient un job pour le workspace `launcher/`, mais son
  exécution sur GitHub n'a pas été vérifiée ici. Le shell Tauri/WebView2
  (`launcher/src-tauri`) reste hors de ce job.
- **[mesuré]** Deux captures locales existent, mais elles datent du 27 novembre
  et du commit `8e7176d`, pas du commit de référence `3b2b44c`. Elles ne constituent pas
  une comparaison contrôlée A/B/C. Le détail est dans
  [`performance report`](./performance/report-2026-12-04.md).
- **[docs]** Les 40–46 Go de mémoire privée et les temps du
  [`findings.md`](./findings.md) concernent une autre machine (i9-12900K,
  RX 7900 XTX, 64 Go). Ne pas les attribuer au PC Ryzen/GTX ni en déduire ses
  réglages.

## P0 — Sécuriser et établir une référence mesurée

### 1. Stabiliser la mémoire avant les essais

- **[mesuré]** Les deux captures locales indiquent un pagefile de 2 432 Mo,
  une seule alerte de pression mémoire chacune et seulement 277/337 Mo de
  commit libre au plus bas. La mémoire privée maximale du jeu est d'environ
  18,3–18,6 Go, pas 40–46 Go.
- **[à faire]** Vérifier que Windows gère le fichier d'échange automatiquement,
  puis refaire une capture après redémarrage. Conserver les valeurs de commit,
  mémoire libre, pages/s et VRAM; ne pas conclure que le pagefile est la cause
  unique des faibles FPS.
- **Acceptation :** le rapport du nouvel essai indique la taille du pagefile,
  le commit libre minimum et les événements de pression mémoire.

### 2. Refaire le baseline A/B/C

Les captures actuelles ont le label `cache-chaud`, mais des durées et nombres
d'échantillons différents; elles ne prouvent pas qu'un changement a amélioré
les performances. Pour une comparaison exploitable :

1. Utiliser le même build, le même pilote, la même scène/parcours, les mêmes
   réglages et la même durée. Noter toute superposition/outil de capture.
2. **A — cache froid, 720p**, **B — cache chaud, 720p**, **C — cache chaud,
   1080p**. Réutiliser le même cache entre A et B; pour A, créer un chemin de
   cache séparé plutôt que supprimer le cache ou les données existantes.
3. Faire au moins trois passages par scénario et laisser de côté les
   60 premières secondes (`scripts/bench.ps1` le fait par défaut). Ne changer
   qu'un facteur entre A/B puis B/C; ne pas employer le preset `-SixGb` comme
   si sa résolution était son seul changement.
4. Conserver les dossiers `bench-results/<date>-<label>/` avec `summary.txt`,
   `system.csv` et `log.txt`.

- **À comparer :** médiane/p95/p99 ms par frame, préparation CPU, champ
  « on the GPU », échantillons au-dessus de 200/1000 ms, draws abandonnés,
  pipelines en cours de création, mémoire privée, commit libre, pages/s et VRAM.
- Les FPS du résumé sont la **moyenne de taux échantillonnés**; le p99 des
  temps par frame n'est qu'une approximation grossière du « 1 % low ». Ne pas
  les présenter comme des FPS continus mesurés image par image.
- **Acceptation :** trois passages comparables par scénario, métadonnées
  consignées et conclusions limitées à ce que ces mesures permettent.

### 3. Clore les correctifs d'audit présents dans l'arbre

- Revoir puis committer les changements du pack d'audit, ou les garder
  explicitement non committés; ne pas les mélanger à un cherry-pick de
  performance.
- Exécuter le workflow complet sur un état identifié : tests et Clippy du
  workspace racine, Clippy avec toutes les features, tests et Clippy du
  workspace `launcher`.
- **Acceptation :** CI verte sur le commit retenu. La CI actuelle ne compile pas
  `launcher/src-tauri`; conserver cette limite visible tant qu'un job avec
  WebView2 ne l'a pas réellement construit.

## P1 — Correctifs de sûreté et de comportement

### Cherry-picks d'ochin-nvidia

Les rapports classent `70c0bdd` (bornes du pipeline stream) et `aaf748a`
(clamp des vues raw) comme correctifs prioritaires; `9a7267c` (BC7 modes 4/5)
doit être relu pour confirmer l'exactitude. Les références ne doivent pas être
supposées disponibles dans ce checkout.

- Retrouver la branche/source exacte, vérifier le hash et partir d'un arbre
  propre sur une branche dédiée.
- Appliquer **un commit à la fois** avec `git cherry-pick -x`; compiler, tester
  et examiner le diff avant de poursuivre.
- Pour chaque modification de comportement, comparer au baseline seulement
  après les tests de correction.
- `54ddcff` (single-flight du cache) et `29d9f45` (bind des heaps sans
  allocation) sont des candidats ultérieurs, pas des gains mesurés.
- Ne pas fusionner automatiquement `emit/lower.rs`, `emit/mod.rs` ou
  `descriptor/host.rs`; garder XCL hors du périmètre (licence GPL-2.0-only).

**Acceptation :** chaque changement a son commit source, ses résultats de tests
et, s'il touche le runtime, une comparaison reproductible avant/après.

### Rendu et traducteur

- **[docs]** Le rapport historique
  [`shader analysis`](./reports/2026-11-28-shader-analysis.md) recense 58 programmes compute et 42
  vertex/pixel qui ne se traduisent pas. Confirmer ces comptes sur le code
  actuel, puis prioriser seulement les shaders observés dans la scène de test.
- Retrouver/reconstruire le travail Wave32 : la branche indiquée dans les
  documents est absente des références locales. Ne pas mélanger le lowering
  Wave32 d'ochin avec le chemin Wave64 sans revue fonction par fonction.
- Le repli `rects.rs` pour les rectangles indirects reste une piste de rendu
  **à vérifier avec un GPU**; ne pas le réactiver sur la seule base du log.
- Ajouter des corpus/fuzz tests reproductibles pour `victory-formats` et
  `victory-pe`; les essais aléatoires déjà décrits ne sont pas tous conservés
  comme tests du dépôt.

**Acceptation :** un cas de rendu identifié est reproduit, le test échoue avant
le correctif et passe après, sans régression visuelle connue.

## P2 — Qualité, mémoire et tests matériels

- **Mémoire :** instrumenter `VICTORY_MEMORY_MAP=1` sur le PC cible; les
  mesures de 9 Go d'allocateurs de listes, 7 Go de fenêtres et 4 Go d'uploads
  viennent d'un autre système et restent à confirmer ici.
- **Pipelines :** distinguer les saccades de première compilation du
  framerate stable. Mesurer `victory warm --used` séparément; les captures
  `cache-chaud` ont encore des pipelines créés et des draws abandonnés.
- **Tests GPU :** remplacer les retours silencieux faute de device par un mode
  explicite (par ex. `VICTORY_REQUIRE_DEVICE=1`) pour que le job matériel
  échoue si aucun device n'est disponible. Valider d'abord ce que WARP prend
  réellement en charge; un test qui ne lance pas le code GPU ne compte pas
  comme validation.
- **`unsafe` :** le rapport signale des blocs sans commentaire `SAFETY` et
  `undocumented_unsafe_blocks = "allow"`. Inventorier et documenter chaque
  bloc avant de retirer l'allow; revérifier le compte sur HEAD.
- **Lints :** traiter les `allow(clippy::...)` un par un, avec un test ciblé et
  sans remplacer une explication par un allow global.
- **Fichiers orphelins :** inventorier les fichiers Rust non déclarés dans un
  module (environ 8 600 lignes selon l'audit). Les supprimer ou les porter
  seulement après avoir identifié leur fonction et leurs dépendances.
- **MSRV :** le launcher déclare Rust 1.75, alors que la CI utilise 1.98.1.
  Tester réellement 1.75 ou relever le minimum après vérification des
  dépendances; ne pas laisser une promesse de compatibilité non testée.
- **Formatage :** `cargo fmt --check` est documenté comme produisant environ
  2 800 écarts préexistants. Si le formatage est retenu, en faire un commit
  dédié, ajouter `.git-blame-ignore-revs`, puis seulement activer le contrôle
  dans la CI.

## P2 — Launcher

- **[code]** Le correctif du cache résout les chemins avant le contrôle; les
  tests Windows vérifient les jonctions vers un dossier protégé, une jonction
  sur un parent et une jonction vers un cache déplacé. Il reste à auditer les
  noms courts Windows et à refuser les caches placés dans Windows/Program
  Files, tout en laissant fonctionner le cache prévu sous `%LOCALAPPDATA%`.
- Ajouter une prévisualisation du nettoyage (chemins, nombre de fichiers et
  taille) avant confirmation.
- **[docs]** Seule la boucle `run_reserved` appelle actuellement `monitor()`
  après une panique; vérifier le cycle de vie pour les autres chemins et tester
  que le jeu est arrêté ou signalé en échec.
- Comparer les sources de vérité des presets (`.cmd`, `.ps1`, `preset.rs`) et
  ajouter un test de parité avant toute refonte du format.

## P3 — CI, dépendances et hygiène documentaire

- **[fait localement]** Dependabot hebdomadaire et workflow manuel/planifié
  `cargo audit` ajoutés. Les rapports d'audit ne sont pas encore validés sur
  GitHub; examiner les avertissements avant de conclure.
- Ajouter PSScriptAnalyzer et des tests Pester pour l'échappement de
  `bench.ps1`.
- Étudier un job GPU auto-hébergé; ne pas considérer `windows-latest`/WARP
  comme équivalent à une carte AMD ou NVIDIA réelle.
- **[fait localement]** Rapports historiques déplacés sous `docs/reports/`,
  reliés depuis le README et marqués comme non autoritatifs pour le checkout
  actuel. Réviser les crédits/licences des ports tiers avant redistribution.

## À ne pas activer par défaut

Les mesures et avertissements existants déconseillent les résolutions
360p/480p par défaut, `VICTORY_SKIP_PIPELINES`, `VICTORY_FRAME_INTERVAL_MS`,
`VICTORY_THIN_GATE` et les optimisations de l'ordre de 0,1 ms. Les garder
absents ou opt-in tant qu'un test contrôlé n'établit pas à la fois le gain, la
stabilité et l'absence de régression d'image.

## Prochaine séquence

1. Vérifier le fichier d'échange Windows et consigner les réglages actuels.
2. Terminer l'état du pack d'audit, puis obtenir une CI verte sur un commit
   propre et identifié.
3. Refaire A/B/C avec `scripts/bench.ps1`; garder tous les artefacts.
4. Après le baseline, reprendre les correctifs P0 un par un sur une branche
   retrouvée ou recréée depuis des hashes vérifiés.
5. Utiliser les logs et les tests matériels pour choisir le prochain travail;
   ne pas déduire une cause unique des deux captures historiques.
