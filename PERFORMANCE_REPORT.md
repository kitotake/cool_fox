# Rapport de performance — mise à jour 2026-12-04

## Périmètre de l'audit initial

L'audit du 1er décembre a été réalisé sous Linux, sans GPU. « Aucune mesure »
signifiait qu'aucun benchmark n'avait été exécuté dans cet environnement; cela
ne décrivait pas tous les artefacts du dépôt. Deux captures Windows locales du
27 novembre ont depuis été retrouvées dans `bench-results/`.

## Captures locales disponibles

Les deux résumés ont été produits par `Play-VIctory.cmd measure` sur le même
commit `8e7176d`, avec le même libellé `cache-chaud` et aucune surcharge passée
à `bench.ps1 -Set`.

| Capture | Échantillons après 60 s | Médiane / p95 / p99 ms par frame | FPS moyen des échantillons | Préparation CPU moyenne | Champ « on the GPU » moyen | Draws abandonnés moyens/frame |
|---|---:|---:|---:|---:|---:|---:|
| [07:23, résumé](bench-results/20261127-072311-cache-chaud/summary.txt) | 81 | 645,3 / 892,9 / 1 429,8 | 2,9 | 65,5 ms | 558,6 ms | 462,1 |
| [12:09, résumé](bench-results/20261127-120935-cache-chaud/summary.txt) | 33 | 470,1 / 747,7 / 881,4 | 7,9 | 83,6 ms | 291,7 ms | 775,4 |

Matériel déclaré par les deux captures : AMD Ryzen 5 5600, NVIDIA GeForce GTX
1660 SUPER et adaptateur virtuel Parsec, 31,9 Go de RAM. Le pagefile était
`C:\pagefile.sys`, 2 432 Mo.

| Capture | Mémoire privée max du jeu | Commit libre min. | Pages/s max. | Pression mémoire | VRAM dédiée max. (tous adaptateurs) |
|---|---:|---:|---:|---:|---:|
| 07:23 | 18 640 Mo | 277 Mo | 115 953 | 1 événement | 5 849 Mo |
| 12:09 | 18 266 Mo | 337 Mo | 48 827 | 1 événement | 5 467 Mo |

## Limites d'interprétation

- Ces deux passages ne sont pas un A/B contrôlé : les nombres d'échantillons et
  les durées diffèrent, et les résumés ne prouvent pas que la scène/parcours
  était identique. Le second chiffre FPS n'est donc pas une preuve d'amélioration.
- Le FPS est la moyenne des taux échantillonnés par le script, pas un calcul
  image par image. Le p99 des temps par frame n'est qu'une approximation
  grossière du « 1 % low ».
- Le champ « on the GPU » et le taux « card busy » du journal ne suffisent pas,
  seuls, à attribuer le goulot d'étranglement au GPU. Les draws abandonnés et
  les pipelines encore créés doivent également être suivis.
- Ces captures sont au commit `8e7176d`, antérieur au HEAD actuel
  (`1f632e9`) et aux changements d'audit non committés. Elles ne sont pas le
  baseline du code actuel.
- Les 40–46 Go de mémoire privée mentionnés dans `docs/findings.md` sont une
  mesure historique sur un autre PC (64 Go et RX 7900 XTX), pas sur la machine
  Ryzen/GTX de ces deux captures.

Les données signalent une faible marge de commit et un pagefile de 2 432 Mo,
mais ne prouvent pas que le pagefile explique à lui seul les faibles FPS. La
prochaine mesure doit vérifier la configuration du fichier d'échange, puis
refaire des passages comparables avec les artefacts complets. Voir
[`docs/ROADMAP.md`](docs/ROADMAP.md) et
[`scripts/bench.ps1`](scripts/bench.ps1).
