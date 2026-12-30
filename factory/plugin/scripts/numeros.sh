#!/usr/bin/env bash
# Numéros de la factory (tâches, REQ, DEC, AC, vues, composants, parcours), tenus par Kabiri (« kabiri numeros ») :
# un numéro réservé ou utilisé n'est jamais redonné. Se lance depuis une session de Kabiri.
# Usage : numeros.sh réserver T=3 REQ=1 DEC=1 AC-014=2 V=1 C=1 P=1   quantités au choix (AC-014 : les AC de REQ-014) ;
#                                                                    une ligne par sorte, avec chaque numéro réservé
#         numeros.sh [REQ-nnn…]                                      les prochains numéros, sans les réserver
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh" # remonte à la racine du projet
exec "${KABIRI_PROGRAMME:?numeros.sh se lance depuis une session de Kabiri}" numeros "$@"
