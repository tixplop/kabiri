#!/usr/bin/env bash
# Prochains numéros libres, archives comprises : un numéro n'est jamais réutilisé.
# Usage : numeros.sh [REQ-nnn…]    (avec des REQ : aussi le prochain AC de chacune)
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
suivant() { # préfixe, largeur, fichiers…
  pre=$1 w=$2; shift 2
  m=$(cat "$@" 2>/dev/null | grep -oE "(^|[^A-Za-z])$pre-[0-9]+" | sed "s/^.*$pre-0*//" | sort -n | tail -1)
  printf "%s-%0${w}d" "$pre" $((${m:-0} + 1))
}
echo "TÂCHE: $(suivant T 3 "$PLAN" $F/plan-archive.md)"
echo "REQ: $(suivant REQ 3 "$SPEC" $F/spec-archive.md)"
echo "DEC: $(suivant DEC 3 $F/decisions.md)"
[ -f $F/design.md ] && echo "VUE: $(suivant V 3 $F/design.md $F/design-archive.md) · COMPOSANT: $(suivant C 3 $F/design-system.md $F/design.md $F/design-archive.md) · PARCOURS: $(suivant P 3 $F/design.md $F/design-archive.md)"
for r in "$@"; do
  q=${r#REQ-}
  m=$(cat "$SPEC" $F/spec-archive.md 2>/dev/null | grep -oE "AC-$q-[0-9]+" | sed "s/^AC-$q-//" | sort -n | tail -1)
  echo "$r: prochain AC AC-$q-$((${m:-0} + 1))"
done
