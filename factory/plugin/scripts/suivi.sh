#!/usr/bin/env bash
# Suivi de la commande en cours dans .kabiri/factory/suivis/suivi.json, tenu par Kabiri (« kabiri suivi »).
# Se lance depuis une session de Kabiri. Les autres scripts y consignent leurs messages (fonction suivi de
# lib.sh), seulement si un suivi existe déjà.
# Usage : suivi.sh début <build|improve|release|review|security|ideate|adopt> [arguments…]   nouveau suivi, ou reprise d'un suivi en cours
#         suivi.sh étape <id> <en-cours|fait|ignorée|bloquée|échec> ["<détail>"]
#         suivi.sh avancement <id> <faits> <total> ["<détail>"]
#         suivi.sh tâche <T-nnn> <développement|contrôles|relecture|correction> ["<détail>"]
#         suivi.sh message <info|alerte|erreur> "<texte>"
#         suivi.sh attente "<question posée à l'humain>"
#         suivi.sh activité "<relevé de la surveillance>"
#         suivi.sh fin <terminé|échec|arrêté> ["<résumé>"]
#         suivi.sh                                          résumé en lignes "CLÉ: valeur"
# Heure : $SUIVI_MAINTENANT (tests), sinon maintenant. Source des messages : $SUIVI_SOURCE, sinon orchestrateur. Codes : 0 ok · 2 erreur d'usage.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh" # remonte à la racine du projet
exec "${KABIRI_PROGRAMME:?suivi.sh se lance depuis une session de Kabiri}" suivi "$@"
