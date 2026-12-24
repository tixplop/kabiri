---
name: ticket
description: Ajoute une demande au kanban d'un produit de la factory, sans quitter la session ni ouvrir la page projet.html (pratique à distance, par Remote Control). Le ticket va dans « Prêt », où factory:kanban le prendra, ou dans « À trier » avec l'option « à-trier ». « revue » ou « audit » : ticket de revue de projet ou d'audit de sécurité. Sans argument, liste les tickets. À utiliser seulement quand l'humain demande de créer un ticket ou de voir le kanban. Pas pour réaliser la demande tout de suite (→ factory:improve), ni pour livrer (→ factory:ticket-livraison).
argument-hint: "[à-trier] [titre : …] <demande> | revue | audit [tout | non-livré | vX.Y.Z]"
---

# factory:ticket — une demande → un ticket

Tu enregistres le ticket, rien de plus : ne lis pas le code, ne planifie pas et ne commence pas la demande.

`<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu. Lance-les depuis la racine du projet. Seul `kanban.sh` écrit le kanban.

Demande reçue : $ARGUMENTS

- **Vide** : `bash <scripts>/kanban.sh liste`, puis donne la liste à l'humain, une ligne courte par ticket, avec les questions qui attendent sa réponse.
- **Seulement `revue` ou `audit`**, suivi ou non d'un périmètre (`tout`, `non-livré` : pas encore livré, ou `vX.Y.Z` : depuis cette version) : `bash <scripts>/kanban.sh soumettre revue|audit [périmètre]`. Tout autre texte, même s'il parle de revue, est une demande.
- **Sinon**, un seul ticket, même si le texte contient des « ; ». Si le premier mot est `à-trier`, c'est l'option, pas le texte : remplace `prêt` par `à-trier` dans la commande. Recopie le texte mot pour mot, sans le corriger ni le résumer :

```
bash <scripts>/kanban.sh soumettre prêt <<'FIN_DU_TICKET'
<texte de la demande>
FIN_DU_TICKET
```

**Titre** : la factory le trouve seule d'après la demande. Seulement si l'humain en donne un (« titre : … ») : ajoute `titre` après la colonne (`kanban.sh soumettre prêt titre`), et mets ce titre seul sur la première ligne, la demande ensuite. N'en invente pas.

Réponds en deux lignes au plus, en français simple : le numéro du ticket, son titre s'il est connu (`TITRE:`), sa colonne et sa place (`PLACE:`). Puis, s'il est dans « Prêt » : `TRAITEMENT: en cours`, il démarrera seul, à son tour ; `TRAITEMENT: arrêté`, rien ne le prendra avant `/factory:kanban`, que l'humain lance lui-même. `NODE ABSENT:` ou `ERREUR:` : dis-le en mots simples, et que le ticket n'est pas créé.

Interdits : créer un ticket que l'humain n'a pas demandé ; lancer le traitement ; créer un ticket de livraison.
