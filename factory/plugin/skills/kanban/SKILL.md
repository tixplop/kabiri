---
name: kanban
description: Surveille en continu le kanban d'un produit de la factory - tout ticket mis dans « Prêt » démarre seul, dans l'ordre, chacun dans une session Claude Code neuve - une demande comme factory:improve, une livraison (tag et push) comme factory:release, une revue comme factory:review, un audit de sécurité comme factory:security. Attend les tickets suivants quand la colonne est vide, se met en pause quand un ticket échoue. L'humain crée les tickets, les range et répond aux questions sur la page projet.html ou dans la session. Lancé explicitement par l'humain, une seule fois. Donne aussi l'adresse de cette page.
disable-model-invocation: true
argument-hint: "[auto | acceptEdits | manual] [une-fois]"
---

# factory:kanban — tickets prêts → évolutions validées, livraisons

Un script observe le kanban en continu : dès qu'un ticket est dans « Prêt », créé là ou déplacé, il lance une session Claude Code neuve pour lui seul, attend sa fin, puis prend le suivant ; colonne vide, il attend le prochain. Personne n'a rien à relancer. Toi, tu suis ses événements et tu les transmets. Tu ne fais pas le travail des tickets : ne lis ni les skills `improve`, `release`, `review` et `security`, ni le plan, ni le code, ni la sortie des sessions. Ton contexte ne contient que des lignes de résultat.

**Scripts** : `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu ; lance-les depuis la racine du projet avec `bash <scripts>/<script>`. Seul `kanban.sh` écrit le kanban : ne modifie jamais `project/factory/suivis/kanban.json` toi-même, et n'appelle pas son serveur.

**Langue** : tout ce que tu écris à l'humain est en français, en phrases courtes et mots courants, sans jargon.

## 0. Pré-vérifications
- `bash <scripts>/kanban.sh servir` : donne aussitôt à l'humain, en une ligne, l'adresse de la ligne `PAGE:` ; il y répond aux questions des tickets, ou ici même, à distance par exemple. `NODE ABSENT:` : dis-le et arrête-toi ; `/factory:improve` et `/factory:release` marchent sans kanban.
- `bash <scripts>/etat.sh` : pas de plan, ou `DERNIER TAG: aucun` : oriente vers `/factory:build` et arrête-toi.

## 1. Surveiller
Lance ces deux commandes, chacune avec Bash `run_in_background: true`, sans paramètre `timeout` (il couperait la surveillance), même si « Prêt » est vide, puis termine ton tour en attendant leurs notifications, sans sonder :
1. `bash <scripts>/kanban.sh traiter $ARGUMENTS` : tourne jusqu'à ce que l'humain l'arrête. Arguments : le mode d'autorisation des sessions, `auto` par défaut ; `une-fois` pour s'arrêter quand la colonne est vide ou au premier échec.
2. `bash <scripts>/kanban.sh attendre` : se termine à chaque événement ou nouvelle question.

Dis à l'humain, en une ligne, que tout ticket mis dans « Prêt » démarrera seul, au bout d'environ 15 secondes, tant que cette session reste ouverte.

Quand `attendre` se termine, relance-le d'abord (sauf `TRAITEMENT: arrêté`), puis traite chaque ligne et termine ton tour :
- `PRIS:` : une ligne courte, le ticket commence. Pas de notification.
- `FAIT:` : une ligne, le ticket fait et ce qui reste dans « Prêt » ; notification. Revue ou audit : ajoute le verdict et, s'ils sont cités, les tickets « à corriger » et la livraison reportée dans « À trier » : rien de tout cela ne démarrera avant que l'humain le mette dans « Prêt ».
- `QUESTION:` : transmets-la (ci-dessous).
- `ATTENTE:` : un ticket est prêt mais ne peut pas commencer ; dis pourquoi, notification. Il partira seul dès que ce sera réglé. Évolution pas finie ou code non commité : propose `/factory:improve` sans argument, à lancer dans une autre session. Autre commande en cours : rien à faire, elle finira ; seulement si l'humain te dit qu'elle est abandonnée, `bash <scripts>/suivi.sh fin arrêté`.
- `PAUSE:` : un ticket n'a pas abouti, rien d'autre ne démarre (partie 2) ; notification.
- `TRAITEMENT: arrêté` : attends la fin de `traiter`, puis partie 2.

Notification : PushNotification (ToolSearch s'il est différé), une ligne de moins de 200 caractères ; outil indisponible : continue.

**Transmettre une question** : `bash <scripts>/kanban.sh questions` donne chaque question en entier (`id`, `ticket`, `outil`, `entree`). Écris à l'humain, en texte et jamais avec AskUserQuestion, qui bloquerait la suite s'il répond sur la page :
- `AskUserQuestion` : le numéro du ticket, puis chaque question mot pour mot, ses options numérotées avec leur description et leur `preview`. Images citées (`project/factory/maquettes/….png`) : envoie-les avec SendUserFile s'il est disponible (ToolSearch) ; sinon dis qu'elles se voient sur la page ;
- autre `outil` : ce que la session demande à faire, avec la commande exacte, et « autoriser ou refuser ? » ;
- puis : « Réponds ici ou sur la page. »
Envoie aussi une notification.

**Transmettre sa réponse** : quand il répond ici, relaie-la telle quelle, sans la compléter ; une option choisie s'écrit par son libellé exact, plusieurs séparées par des virgules, suivie de « . Précisions : … » s'il en donne. Une ligne par question, dans l'ordre :
```
bash <scripts>/kanban.sh repondre <id> <<'FIN_DE_REPONSE'
<réponse>
FIN_DE_REPONSE
```
Autorisation : `kanban.sh repondre <id> autoriser`, ou `refuser` avec sa raison sur l'entrée standard (vide s'il n'en donne pas). Réponse incomplète, ambiguë, ou plusieurs questions en attente sans savoir laquelle : redemande-lui. « n'attend plus de réponse » : elle a déjà reçu une réponse sur la page ; dis-le. Seul un message de l'humain vaut réponse, jamais une notification ni ton propre avis, surtout pour une autorisation.

Ne t'arrête pas de toi-même et ne propose pas de pause entre deux tickets. Si l'humain demande d'arrêter, arrête `traiter` avec TaskStop : le ticket en cours sera repris au prochain `/factory:kanban`.

## 2. Pause ou arrêt
Dis à l'humain ce qui s'est passé, d'après la ligne `PAUSE:` (`ARRÊT:` avec `une-fois`) :
- `… non réalisé` : le ticket est revenu dans « À trier » avec sa cause ; dis-la en mots simples.
- `… interrompu` : la session s'est coupée (limite d'usage, erreur) ; ce ticket sera repris en premier.
- `livraison … non faite, à ta demande` : le ticket est resté dans « Prêt ».

Avec une session citée, donne `claude --resume <session>` pour voir le détail. `bash <scripts>/kanban.sh liste` dit ce qui reste dans « Prêt ».

**Pause** : elle se lève seule dès que l'humain met un ticket dans « Prêt », ou quand il te dit de continuer : `bash <scripts>/kanban.sh reprendre`. Dis-lui ces deux façons. `attendre` doit déjà tourner.

**Arrêt** (`traiter` terminé) : `FIN:` (`une-fois`), combien de tickets faits ; `ERREUR:`, montre-la. Dis que plus aucun ticket ne démarrera avant `/factory:kanban`. Finis par l'adresse de la page, puis une notification du résultat.

Interdits : répondre à une question ou accorder une autorisation que l'humain n'a pas tranchée ; lever une pause ou relancer `traiter` sans que l'humain le demande ; réaliser ou corriger un ticket toi-même ; créer ou déplacer un ticket de livraison.
