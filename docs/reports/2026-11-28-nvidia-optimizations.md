# NVIDIA_OPTIMIZATIONS — optimisations d'ochin-nvidia

> Statut : rapport historique, rédigé le 2026-11-28. Les commits et
> recommandations doivent être revérifiés contre les dépôts et matériels actuels.

Légende preuve : **[LU]** diff lu ; **[TITRE]** message de commit seulement (à relire avant intégration).
Catégories A–E et priorités P0–P3 selon la mission. Aucune « décision » ci-dessous n'est validée par un benchmark.

| # | Commit | Mécanisme | Preuve | NVIDIA-spécifique ? | Défaut | Intégration | Cat. | Prio |
|---|---|---|---|---|---|---|---|---|
| 1 | 70c0bdd (Ahmet BAĞCI) | Validation de bornes du *pipeline stream* avant lecture (`size > desc.size - at` → warn + break) ; `read_unaligned` ; 2 tests | **[LU]** | Non | toujours | Propre (OK séq.) | **B** | **P0** (lecture hors bornes sur données du titre) |
| 2 | aaf748a (CuteBooty/lichenlang89) | `VICTORY_RAW_VIEW_CLAMP` : une vue raw est tronquée aux dwords entiers du buffer, début non aligné 16 o → vue nulle ; compteurs | **[LU]** | Non (D3D12 générique) | **ON**, `=0` restaure | Propre | **B** | **P0/P1** : évite des descripteurs hors buffer (comportement D3D12 indéfini) ; à vérifier qu'il ne change pas le rendu AMD |
| 3 | 54ddcff | Single-flight dans `Cache::get_or_convert` : une conversion par clé, les threads concurrents attendent puis relisent ; gestion d'erreur si un autre processus a publié ; test à 8 threads | **[LU]** | Non | toujours | Propre | **B** | **P1** : supprime les conversions de shaders dupliquées au démarrage |
| 4 | cd8b6c9 | Pool de « state preludes » réutilisés (`VICTORY_PRELUDE_POOL`) | **[LU partiel]** | Non | **OFF** (`==1`) | Propre | **B (opt-in)** | **P2** : gain inconnu, à mesurer avant d'activer |
| 5 | 3738049, 3d46e5c | Visite directe des pièces marquées à l'atterrissage ; layout des soumissions en une passe (#231, #286) | [TITRE] | Non | ? | 3738049 OK ; 3d46e5c non testé | B | P2 |
| 6 | b5feed1/e2180a7 | Collecte des slots/compteurs de textures en une traversée (#248) — **commit en double** (2 auteurs) | [TITRE] | Non | ? | **Conflit** `descriptor/host.rs` | C (fusion manuelle) | P2 |
| 7 | 54ddcff voisin : 691feff | Compactage des plages de changement de texture, ordre de service borné, contrôle de résidence intérieure | [TITRE] | Non | ? | **Conflit** | C | P2 |
| 8 | 6d94a7b | Notifications de textures par heap, prewarm blend-shape de tête, ordre « placed » | [TITRE] | Partiel | ? | **Conflit** (4 fichiers) | C | P2 |
| 9 | 29d9f45 | Bind des heaps de descripteurs sans allocation temporaire | [TITRE] | Non | ? | **Conflit** `draw.rs` | C | **P1** candidat (gain CPU probable, faible risque) |
| 10 | a7788d8 | `VICTORY_SKIP_PIPELINES` (+ `_FILE`), `HEAP_BUFFER_INTERVAL`, ReBAR 16 Go | [TITRE] + défaut lu | **Oui** (pensé 6 Go) | OFF | Propre | **E par défaut** / garder opt-in | P3 : sauter des pipelines = images incorrectes par construction |
| 11 | 8ddc8c3, 5ab8b37 | `VICTORY_FRAME_INTERVAL_MS` : contourne le limiteur interne | [TITRE] + défauts lus | Non | OFF (env) | **Conflit** `frame.rs` | **E** pour défaut | P3 : la logique de jeu peut dépendre du pas de temps |
| 12 | 18039ce | `VICTORY_THIN_GATE` : ralentit la traduction quand les slots dynamiques s'épuisent | [TITRE] + défaut lu | Motivé par les limites de descripteurs NVIDIA | **ON** | **Conflit** | **E/D** : ne pas activer par défaut sans mesure AMD ; ochin lui-même l'a désactivé ensuite (3b51b1e « disable thin gate stall ») | P3 |
| 13 | a9632bc, 7997a20 | `VICTORY_DYNAMIC_SLOTS` (tas de vues plafonné) | [TITRE] | **Oui** (NVIDIA Series S) | ? | a9632bc OK ; 7997a20 **conflit** (add/add `compose.rs`) | B/E | P2 |
| 14 | 3612170 | `VICTORY_THREAD_TICKET` (lanes Wave32 via compteur LDS) | [TITRE] | **Oui** (Wave32) | opt-in via preset | **Conflit** `emit/lower.rs` | **D** : recoupe le travail Wave32/Wave64 propre à cool_fox → ne rien fusionner avant revue manuelle | P2 |
| 15 | c9456a0 | Tuiles d'eau Wave32, plage `views_gone` vide | [TITRE] | Oui (Wave32) | ? | Propre | B | P2 |
| 16 | 24a479d | `VICTORY_BVH_MISS` | [TITRE] | Non | ? | Propre | B | P3 |
| 17 | afd84de | Render scale, upscaler propre, patches watchdog | [TITRE] | Partiel | ? | Propre | B/E | P3 |
| 18 | 9a7267c (fxceless) | BC7 : rotation seulement aux modes 4 et 5 (BCPack) | [TITRE] | Non | toujours | Propre | B | **P0/P1 si exact** : correctif de décodage |
| 19 | 8c6167f | Les helpers héritent de la priorité du thread soumetteur | [TITRE] | Non | opt-in via preset | Propre | B (opt-in) | P2 |
| 20 | d1fe0bd, c05b44b, fdc8bbc, f110b57, b8fcd99 | Correctifs GPU/diagnostics (comparaisons de buffers après décroissance d'état, depth ambient/SRV, stats de tables de vues) | [TITRE] | Non | toujours | OK sauf fdc8bbc | B | P1 (corrections) à relire |
| 21 | scripts `play-6gb.ps1`, `play-nvidia.ps1` | Presets : budget textures 2,5 Go, staging 256 Mo, 8 threads, résolution 360p/480p, Smooth Motion | [TITRE] | **Oui** (RTX 3050 6 Go / 16 Go RAM) | — | Ajout de fichiers | **E comme défaut ; A+ajout optionnel** | P3 |

## Mises en garde tirées du dépôt lui-même
- Le dernier arc d'ochin contient un **correctif de stabilité** (`30f76fb` : « restore 480p minimum… to prevent DXGI_ERROR_DEVICE_HUNG ») après avoir poussé la résolution à 360p. Les réglages agressifs de ces presets ont déjà provoqué un device hang. C'est un argument pour ne **pas** importer les presets comme comportement par défaut.
- Plusieurs ports sont assistés par IA (`Co-Authored-By: Claude`) et « portés à la main » depuis d'autres forks : relecture et tests Windows indispensables.
- `Resizable BAR` : réglé via scripts (fenêtres de mémoire GPU mappée par le CPU, plafond activé sous 24 Go de RAM). **Concept transférable à AMD (Smart Access Memory)**, mais les valeurs numériques sont calibrées RTX/6 Go.
