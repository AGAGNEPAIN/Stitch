#!/usr/bin/env bash
# Prend les captures du README avec l'app en mode démo (aucune vraie PR n'apparaît).
# Usage : ./scripts/screenshots.sh
# Pour chaque capture : mets l'app dans l'état décrit, appuie sur Entrée, puis clique sur la fenêtre à capturer.
set -euo pipefail

cd "$(dirname "$0")/.."
OUT="docs/screenshots"
APP="target/release/PR viewer.app"
mkdir -p "$OUT"

if [[ ! -d "$APP" ]]; then
  echo "→ Bundle absent, compilation (./scripts/bundle-macos.sh --no-install)…"
  ./scripts/bundle-macos.sh --no-install
fi

echo "→ Lancement en mode démo…"
pkill -x pr-viewer 2>/dev/null || true
PR_VIEWER_DEMO=1 open -n --env PR_VIEWER_DEMO=1 "$APP"
sleep 3

shot() { # nom, consigne, type (window|region)
  local name="$1" hint="$2" mode="${3:-window}"
  echo
  echo "▶ ${name}.png — ${hint}"
  read -r -p "  Prêt ? Appuie sur Entrée, puis " _
  if [[ "$mode" == "region" ]]; then
    echo "  trace un rectangle autour de la zone."
    screencapture -i -x "$OUT/${name}.png"
  else
    echo "  clique sur la fenêtre."
    screencapture -w "$OUT/${name}.png"
  fi
}

shot dashboard        "vue « À traiter », regroupement par feature, fenêtre bien ouverte (image principale)"
shot a-traiter        "vue « À traiter » avec quelques PR bloquées / prêtes à merger"
shot par-feature      "vue « Toutes », regroupement par feature (badges Conflits / En retard / Auto-merge visibles)"
shot actions          "menu ⋯ ouvert sur une PR (merger, approuver, auto-merge…)"
shot merge-feature    "dialogue « Merger la feature » ouvert (groupe « PR liées »)"
shot reglages         "panneau Réglages ouvert (bouton ⚙ en haut à droite)"
shot barre-de-menus   "barre de menus : l'icône avec son compteur" region

pkill -x pr-viewer 2>/dev/null || true
echo
echo "✓ Captures dans $OUT/. Vérifie-les, puis : git add $OUT && git commit -m 'docs: captures'"
