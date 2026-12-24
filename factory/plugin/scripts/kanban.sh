#!/usr/bin/env bash
# Kanban du projet : ses tickets, et le petit serveur local qui rend la page projet.html modifiable (kanban.mjs, Node).
# Usage : kanban.sh servir                  démarre le serveur du projet s'il ne tourne pas ; ligne PAGE: <adresse>
#         kanban.sh liste                   les tickets non faits, par colonne
#         kanban.sh ajouter "<demande>"     nouveau ticket dans « À trier »
#         kanban.sh soumettre prêt|à-trier  nouveau ticket à la fin de la colonne, la demande sur l'entrée standard
#                             [titre]       avec « titre », la première ligne est le titre ; sinon il est trouvé d'après la demande
#         kanban.sh soumettre revue|audit [tout | non-livré | vX.Y.Z]   ticket de revue de projet ou d'audit de sécurité à la fin
#                                           de « Prêt » ; sans périmètre : non-livré pour une revue, tout pour un audit
#         kanban.sh soumettre livraison [version] [local]   ticket de livraison à la fin de « Prêt »
#         kanban.sh traiter [mode] [une-fois]   surveille le kanban sans fin et traite « Prêt » : un ticket mis dans la colonne
#                                           démarre seul (après $KANBAN_DELAI s, 15 par défaut), dans une session Claude Code neuve
#                                           (claude -p) dont les questions et demandes d'autorisation vont sur la page. Mode
#                                           d'autorisation : auto (défaut), acceptEdits ou manual. Autre commande en cours ou
#                                           évolution pas finie : attend. Ticket non réalisé : pause, levée par un ticket mis dans
#                                           « Prêt » ou par reprendre. une-fois : s'arrête colonne vide (code 0), ou au premier
#                                           ticket non réalisé ou empêché (code 1, ligne ARRÊT:)
#         kanban.sh attendre                rend la main au prochain événement (PRIS:, FAIT:, PAUSE:, ATTENTE:), à la prochaine
#                                           question posée (QUESTION:), ou à l'arrêt du traitement (TRAITEMENT: arrêté)
#         kanban.sh reprendre               l'humain demande de continuer après une pause
#         kanban.sh questions               questions en attente, en entier (une ligne JSON chacune)
#         kanban.sh repondre <id>           réponse de l'humain sur l'entrée standard, une ligne par question, dans l'ordre
#         kanban.sh repondre <id> autoriser | refuser   demande d'autorisation ; raison du refus sur l'entrée standard
#         kanban.sh prochain                le ticket en cours, à reprendre, sinon le premier de « Prêt »
#         kanban.sh prendre <n>             le ticket passe « En cours » et le suivi de sa commande démarre
#         kanban.sh rapport <chemin>        rapport de .kabiri/reviews/ tout juste écrit : montré sur la page. Verdict « à corriger
#                                           avant livraison » : un ticket par constat critique (sinon majeur) en tête de « À trier »,
#                                           et les livraisons de « Prêt » y reviennent juste après (À CORRIGER:, LIVRAISON REPORTÉE:)
#         kanban.sh fait <n>                le ticket passe dans « Fait »
#         kanban.sh bloqué <n> "<cause>"    le ticket revient dans « À trier », avec la cause
# Mettre un ticket dans « Prêt » ne se fait que sur la page, par l'humain : c'est ce qui autorise une livraison.
# Codes : 0 ok · 1 ticket non réalisé (traiter une-fois) · 2 erreur d'usage, ou Node absent (NODE ABSENT:).
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
command -v node >/dev/null || { echo "NODE ABSENT: le kanban demande Node ; le reste de la factory marche sans lui"; exit 2; }
exec node "$D/kanban.mjs" "$@"
