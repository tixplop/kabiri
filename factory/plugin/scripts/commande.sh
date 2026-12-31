#!/usr/bin/env bash
# Affiche une commande de la section ## Commandes de plan.md, nettoyée (sans backticks ni commentaire).
# Usage : commande.sh <nom>        (test, test rapide, test e2e, test ciblé, lint, install…)
#         commande.sh --zones      (zones de test : nom<TAB>chemins<TAB>commande)
#         commande.sh --toutes     (toutes les commandes : nom<TAB>commande)
#         commande.sh --lancer <nom> (la lance à la racine, sortie tronquée ; absente : rien, code 0)
# Avec KABIRI_TESTS (deux copies), une commande dont le nom commence par « test » est rendue enveloppée par tour.sh,
# qui attend son tour. Code 1 : commande absente. Avertit sur stderr si une commande de test ou de lint n'a pas de limite de temps.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
[ -f "$PLAN" ] || erreur "pas de $PLAN"
case "${1:-}" in
  "") erreur "usage : commande.sh <nom> | --zones | --toutes | --lancer <nom>" ;;
  --lancer) c=$(commande "${2:-}"); [ -n "$c" ] || exit 0; lancer "$(limiter "$c" 300)"; exit ;;
  --zones) zones; exit ;;
  --toutes) lignes_commandes; exit ;;
esac
c=$(commande "$1")
[ -n "$c" ] || { echo "ABSENTE: $1" >&2; exit 1; }
case "$1" in test*|lint|install) case "$c" in *timeout\ -k*) ;; *) echo "SANS LIMITE DE TEMPS: $1" >&2 ;; esac ;; esac
case "$1" in test*) [ -z "${KABIRI_TESTS:-}" ] || c=$(printf "{ bash '%s/tour.sh' <<'FIN_KABIRI'\n%s\nFIN_KABIRI\n}" "$D" "$c") ;; esac
printf '%s\n' "$c"
