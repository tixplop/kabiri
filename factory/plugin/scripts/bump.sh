#!/usr/bin/env bash
# Consigne le bump d'une évolution sous la ligne Produit: de plan.md, en gardant le plus fort
# s'il y en a déjà un (évolutions non encore livrées). Dans la copie d'un ticket (KABIRI_PROJET), note aussi le plus
# fort donné pendant ce ticket dans bump-du-ticket.
# Usage : bump.sh patch|minor|major
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
rang() { case "$1" in patch) echo 1 ;; minor) echo 2 ;; major) echo 3 ;; *) echo 0 ;; esac; }
[ "$(rang "${1:-}")" -gt 0 ] || erreur "usage : bump.sh patch|minor|major"
a=$(sed -n 's/^Bump à livrer: *\([a-z]*\).*/\1/p' "$PLAN" | head -1)
b=$1; [ "$(rang "$a")" -gt "$(rang "$b")" ] && b=$a
# Dans la copie d'un ticket : son propre changement, à part des évolutions non livrées.
if [ -n "${KABIRI_PROJET:-}" ]; then
  t=$(cat "$F/bump-du-ticket" 2>/dev/null); [ "$(rang "$t")" -gt "$(rang "$1")" ] || t=$1
  echo "$t" >"$F/bump-du-ticket"
fi
awk -v b="$b" '/^Bump à livrer:/ {next} {print} /^Produit:/ && !f {print "Bump à livrer: " b; f = 1}' "$PLAN" >"$PLAN.tmp" && mv "$PLAN.tmp" "$PLAN"
echo "BUMP À LIVRER: $b${a:+ (avant : $a)}"
