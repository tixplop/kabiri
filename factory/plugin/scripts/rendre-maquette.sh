#!/usr/bin/env bash
# Rend une maquette ou la page du design system en PNG, depuis son fichier HTML.
# Usage : rendre-maquette.sh <page.html> <sortie.png> [LxH, défaut 1280x800 ; mobile 390x844] [clair|sombre]
#                            [+ <page2.html> <sortie2.png> [LxH] [clair|sombre] …]
# Plusieurs pages en un appel (un seul lancement du navigateur) : groupes séparés par « + ». Une ligne RENDU: par
# page ; signale un débordement horizontal. Code 2 : page introuvable (ERREUR:), ou Playwright indisponible
# (PLAYWRIGHT ABSENT: rends alors la page avec le MCP Playwright).
D=$(cd "$(dirname "$0")" && pwd)
command -v node >/dev/null || { echo "PLAYWRIGHT ABSENT: node introuvable : rends la page avec le MCP Playwright"; exit 2; }
debut=1 n=0
for x in "$@" ""; do
  if [ $debut = 1 ]; then [ -f "$x" ] || { echo "ERREUR: page introuvable : $x" >&2; exit 2; }; debut=0 n=$((n + 1))
  elif [ "$x" = + ]; then debut=1; fi
done
exec timeout -k 5 $((90 + 30 * n)) node "$D/rendre-maquette.mjs" "$@"
