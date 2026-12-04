NOTE HISTORIQUE — CE TEXTE DÉCRIT LE ZIP ET LA BRANCHE fusion/staging-unverified,
PAS LE CHECKOUT ACTUEL. Les hashes et états ci-dessous doivent être revérifiés.

CE ZIP = code de la branche fusion/staging-unverified (cool_fox + 37 cherry-picks d'ochin-nvidia)
STATUT : NON COMPILE, NON TESTE (aucune toolchain Rust/Windows disponible lors de la creation).

Historique Git complet (toutes les branches, tags baseline) : cool_fox_fusion.bundle
  git clone cool_fox_fusion.bundle cool_fox_git
  cd cool_fox_git ; git branch -a

Premiere etape sur Windows (Rust 1.98.1, cible MSVC) :
  cargo build --release
  cargo test
Si ca echoue : bisecter les cherry-picks dans l'historique du bundle.
Valider un par un : 70c0bdd, aaf748a, 54ddcff, 9a7267c, 29d9f45 (voir docs/reports/2026-11-28-optimization-todo.md).
Ne pas activer par defaut : play-6gb.ps1, play-nvidia.ps1, VICTORY_SKIP_PIPELINES,
VICTORY_FRAME_INTERVAL_MS, VICTORY_THIN_GATE.
