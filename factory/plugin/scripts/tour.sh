#!/usr/bin/env bash
# Lance la commande de test reçue sur l'entrée, une fois son tour obtenu entre les deux copies (KABIRI_TESTS,
# DEC-070). commande.sh enveloppe ainsi les commandes de test que les agents lancent eux-mêmes.
# Code de sortie : celui de la commande, qui ne reçoit ni le verrou ni la variable.
D=$(cd "$(dirname "$0")" && pwd); ici=$PWD; . "$D/lib.sh"
c=$(cat)
attendre_tour
cd "$ici" || exit 2
(exec 9>&-; unset KABIRI_TESTS; bash -o pipefail -c "$c" </dev/null)
