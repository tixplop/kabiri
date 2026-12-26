#!/usr/bin/env bash
# Suite complète puis lint, tracés dans .kabiri/factory/full-test.log. À lancer depuis la racine du projet,
# en arrière-plan (Bash run_in_background) : la suite peut durer plusieurs minutes.
# Usage : suite.sh [--forcer] [--limite <s>]
# Saute la suite si full-test.log est déjà vert sur HEAD avec un arbre propre (sauf --forcer).
# Sortie : "SUITE: verte|rouge|déjà verte · durée: <s> s", le rapport de durees.sh (information : la durée de la
# suite ne déclenche rien), puis la fin du log.
# Le log garde les 40 dernières lignes des tests, 400 pour un projet pris en charge (noms des tests en échec).
# Limite de temps : un filet contre un blocage, pas un budget. Celle de la commande test de plan.md, portée à trois
# fois la durée de la dernière suite verte si c'est plus (une machine lente ne coupe pas une suite saine), ou à --limite.
# Code de sortie : celui de la suite ou du lint (124 = limite de temps atteinte), 2 = erreur d'usage,
# 75 = une autre commande de test de la factory est en cours.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
L=$F/full-test.log
FORCER= LIM=0
while [ $# -gt 0 ]; do
  case "$1" in
    --forcer) FORCER=1 ;;
    --limite) LIM=${2:-}; case "$LIM" in '' | *[!0-9]*) erreur "--limite attend un nombre de secondes" ;; esac; shift ;;
    *) erreur "usage : suite.sh [--forcer] [--limite <s>]" ;;
  esac
  shift
done

git -C "$S" rev-parse -q --verify HEAD >/dev/null || erreur "le dépôt n'a aucun commit"
h=$(git -C "$S" rev-parse --short HEAD)
arbre=propre; [ -z "$(git -C "$S" status --porcelain)" ] || arbre=modifié

duree_log() { head -1 "$L" 2>/dev/null | sed -n 's/^commit: [^ ]* exit: 0 .*durée: *\([0-9]*\).*/\1/p'; }
# relever_limites <commande> <s> : porte à <s> chaque « timeout -k <n> <limite> » plus court.
relever_limites() {
  printf '%s\n' "$1" | awk -v l="$2" '{ r = $0; s = ""
    while (match(r, /timeout -k [0-9]+ [0-9]+/)) { m = substr(r, RSTART, RLENGTH); split(m, a, " "); if (a[4] + 0 < l) m = "timeout -k " a[3] " " l
      s = s substr(r, 1, RSTART - 1) m; r = substr(r, RSTART + RLENGTH) }
    print s r }'
}

if [ -z "$FORCER" ] && [ $arbre = propre ] && head -1 "$L" 2>/dev/null | grep -q "^commit: $h exit: 0 "; then
  echo "SUITE: déjà verte sur HEAD (rien relancé) · durée: $(duree_log) s"
  suivi message info "suite complète déjà verte sur $h"
  tail -5 "$L"; exit 0
fi

verrou_tests
t=$(commande test); [ -n "$t" ] || erreur "pas de commande test dans $PLAN"
l=$(commande lint)
v=$(tail -1 $F/durees/suites.tsv 2>/dev/null | cut -f3); [ -n "$v" ] || v=$(duree_log)
[ "$LIM" -gt 0 ] || LIM=$((${v:-0} * 3))
t=$(relever_limites "$(limiter "$t" 540)" "$LIM")
d=$(date +%s)
n=40; code_existant && n=400
lancer "$t" $n >"$L.tmp"; c=$?
s=$(($(date +%s) - d)) ct=$c
if [ $c = 0 ] && [ -n "$l" ]; then echo "--- lint" >>"$L.tmp"; lancer "$(limiter "$l" 120)" 20 >>"$L.tmp"; c=$?; fi
{ echo "commit: $h exit: $c durée: $s s arbre: $arbre données: $(donnees_mo) Mo"; cat "$L.tmp"; } >"$L"; rm -f "$L.tmp"

if [ $c = 0 ]; then r=verte; n=info; elif [ $ct = 124 ]; then r="rouge (limite de temps atteinte)"; n=erreur; else r=rouge; n=erreur; fi
echo "SUITE: $r · durée: $s s"
suivi message $n "suite complète $r sur $h ($s s)"
[ $c != 0 ] || [ $arbre != propre ] || bash "$D/durees.sh" suite "$h" "$s"
[ $arbre = propre ] || echo "ATTENTION: arbre modifié : ce résultat ne vaut pas pour HEAD"
tail -30 "$L"
exit $c
