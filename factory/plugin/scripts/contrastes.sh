#!/usr/bin/env bash
# Ratios de contraste WCAG 2.x de paires de couleurs, calculés et non estimés.
# Usage : contrastes.sh <texte>:<fond>[:grand] …     couleurs en #rgb ou #rrggbb ; « grand » : grand texte ou
#         élément d'interface (seuil 3:1 au lieu de 4,5:1)
# Exemple : contrastes.sh '#1a1a1a:#ffffff' '#0b5fff:#ffffff:grand'
# Code 1 si une paire est sous son seuil AA.
[ $# -gt 0 ] || { echo "usage : contrastes.sh <texte>:<fond>[:grand] …" >&2; exit 2; }
printf '%s\n' "$@" | awk -F: '
  function hex(c,   i, v, d) { v = 0; c = tolower(c); for (i = 1; i <= length(c); i++) { d = index("0123456789abcdef", substr(c, i, 1)) - 1; if (d < 0) return -1; v = v * 16 + d }; return v }
  function canal(x) { x = x / 255; return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ^ 2.4 }
  function lum(c,   r, g, b) {
    sub(/^#/, "", c); if (length(c) == 3) c = substr(c,1,1) substr(c,1,1) substr(c,2,1) substr(c,2,1) substr(c,3,1) substr(c,3,1)
    if (length(c) != 6) return -1
    r = hex(substr(c, 1, 2)); g = hex(substr(c, 3, 2)); b = hex(substr(c, 5, 2)); if (r < 0 || g < 0 || b < 0) return -1
    return 0.2126 * canal(r) + 0.7152 * canal(g) + 0.0722 * canal(b) }
  { a = lum($1); b = lum($2)
    if (a < 0 || b < 0) { print "ERREUR: couleur illisible : " $0; ko = 1; next }
    hi = a > b ? a : b; lo = a > b ? b : a; r = (hi + 0.05) / (lo + 0.05); s = ($3 == "grand") ? 3 : 4.5
    v = sprintf("%.2f", r); sub(/\./, ",", v)
    printf "%s sur %s : %s:1 %s (seuil %s:1)\n", $1, $2, v, (r + 1e-9 >= s ? "AA ok" : "SOUS LE SEUIL AA"), (s == 3 ? "3" : "4,5")
    if (r + 1e-9 < s) ko = 1 }
  END { exit ko }'
