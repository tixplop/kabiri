---
name: ticket-livraison
description: Met un ticket de livraison à la fin de « Prêt » dans le kanban d'un produit de la factory, sans ouvrir la page projet.html (pratique à distance, par Remote Control). Quand factory:kanban l'atteint, il tague la version et la pousse. Lancé explicitement par l'humain.
disable-model-invocation: true
argument-hint: "[patch | minor | major | vX.Y.Z] [local]"
---

# factory:ticket-livraison — un ticket de livraison dans « Prêt »

L'humain a tapé cette commande : elle vaut son accord pour taguer et pousser quand le ticket arrivera en tête (`local` : sans pousser). Tu enregistres le ticket, tu ne livres rien toi-même.

Depuis la racine du projet, `<scripts>` étant le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill, en chemin absolu : `bash <scripts>/kanban.sh soumettre livraison $ARGUMENTS`

Réponds en deux lignes au plus, en français simple : le numéro du ticket, sa place (`PLACE:`), la version (sans argument : calculée à la livraison) et si elle sera poussée ; elle emportera tout ce qui est fait quand vient son tour. `TRAITEMENT: en cours` : elle partira seule, à son tour. `TRAITEMENT: arrêté` : rien ne partira avant `/factory:kanban`, que l'humain lance lui-même. `NODE ABSENT:` ou `ERREUR:` : dis-le en mots simples, et que le ticket n'est pas créé.
