#!/usr/bin/env bash
# Kanban du projet : ses tickets, dans Kabiri (« kabiri kanban »), qui sert la page et traite « Prêt ».
# Se lance depuis une session de Kabiri, à la racine du projet.
# Usage : kanban.sh liste                   les tickets non faits, par colonne
#         kanban.sh ajouter "<demande>"     nouveau ticket dans « À trier »
#         kanban.sh soumettre prêt|à-trier  nouveau ticket à la fin de la colonne, la demande sur l'entrée standard
#                             [titre]       avec « titre », la première ligne est le titre ; sinon il est trouvé d'après la demande
#         kanban.sh soumettre revue|audit [tout | non-livré | vX.Y.Z]   ticket de revue de projet ou d'audit de sécurité à la fin
#                                           de « Prêt » ; sans périmètre : non-livré pour une revue, tout pour un audit
#         kanban.sh soumettre livraison [version] [local]   ticket de livraison à la fin de « Prêt »
#         kanban.sh prochain                le ticket de la session, sinon le ticket en cours, à reprendre, sinon le
#                                           premier de « Prêt »
#         kanban.sh prendre <n>             le ticket passe dans « Développement » et le suivi de sa commande démarre
#         kanban.sh rapport <chemin>        rapport de .kabiri/reviews/ tout juste écrit : montré sur la page. Verdict « à corriger
#                                           avant livraison » : un ticket par constat critique (sinon majeur) en tête de « À trier »,
#                                           et les livraisons de « Prêt » y reviennent juste après (À CORRIGER:, LIVRAISON REPORTÉE:)
#         kanban.sh fait <n>                le ticket passe dans « Fait »
#         kanban.sh bloqué <n> "<cause>"    le ticket revient dans « À trier », avec la cause
# Codes : 0 ok · 2 erreur d'usage.
exec "${KABIRI_PROGRAMME:?kanban.sh se lance depuis une session de Kabiri}" kanban "$@"
