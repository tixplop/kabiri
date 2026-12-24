---
name: build
description: Construit de façon autonome un produit à partir de spécifications (project/specs/ ou chemin donné) - exigences, stack proposée et tranchée par l'humain, design UX/UI si le produit a une interface, plan en tâches, tests d'abord, relecture indépendante, livraison v0.1.0 taguée dans <slug-projet>/. Reprend une construction interrompue. Pas pour faire évoluer un produit livré (→ factory:improve).
argument-hint: "[chemin des specs, défaut project/specs/]"
---

# factory:build — specs → produit

Tu orchestres en déléguant aux agents `factory:architect`, `factory:ux-designer`, `factory:developer` et `factory:reviewer`. Tu ne codes pas toi-même et tu ne lis pas les fichiers produits par les agents : tu te fies à leurs rapports et aux scripts. Le dépôt produit est `<slug-projet>/`, à la racine : son nom est la ligne `Produit:` en tête de `project/factory/plan.md`.

**Scripts** : `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu. Lance-les depuis la racine du projet avec `bash <scripts>/<script>`. Ils font le mécanique (état, tests, contrôles, commits) ; leur sortie est courte (`CLÉ: valeur`) : fie-toi à elle, sans relire les fichiers. `bash <scripts>/etat.sh` donne à tout moment la phase, les tâches non faites avec leurs compteurs et la prochaine tâche.

Un seul agent à la fois : attends la fin de l'un avant de lancer le suivant, car deux commandes de test ne doivent jamais tourner en même temps, même si un rappel conseille de paralléliser : chacune vide `.test-data/` et effacerait les données de l'autre. `TESTS DÉJÀ EN COURS` (code 75) : attends la fin de l'autre commande, puis relance ; ce n'est pas un échec.

**Langue** : tout ce que tu écris à l'humain (questions, options, rapports) est en français, en phrases courtes et mots courants, sans jargon.

## Surveillance
Tu n'attends jamais un agent sans le contrôler : un agent qui tourne a toujours sa surveillance. Elle ne te réveille que pour une alerte : l'avancement, relevé toutes les 5 min, va seul sur la page de suivi, que l'humain suit. Juste après chaque lancement ou reprise d'un agent, arrête la surveillance précédente (TaskStop) et démarre celle-ci avec l'outil Monitor (chargé via ToolSearch s'il est différé), `timeout_ms: 1800000` :
```
bash <scripts>/surveillance.sh <slug-projet> <output_file>
```
`<output_file>` : le chemin donné par le résultat de l'appel de l'agent (une reprise garde le même). Tant qu'il n'y a pas de plan, donc pas de slug : `project/factory` à la place de `<slug-projet>`. Ne lis jamais ce fichier toi-même : il est énorme, le script n'en sort que l'essentiel. Monitor indisponible : lance la même commande avec Bash en arrière-plan (`run_in_background`) ; tu ne recevras que les alertes.

Chaque ligne reçue est un contrôle :
- `FORMAT DU JOURNAL INCONNU` : signale-le une fois à l'humain (la détection des boucles ne marche plus), et continue.
- `SANS ACTIVITÉ`, `TOURNE EN ROND` : voir « Agent bloqué ». `DONNÉES DE TEST` : voir « Données de test ». La surveillance s'est arrêtée d'elle-même.
- Monitor expiré (30 min) et agent encore en cours : relance-la, sans rien dire à l'humain.

Arrête-la (TaskStop) avant toute question à l'humain et dès que l'agent a fini, puis relance-la avec l'agent suivant. Une notification « waiting on its own background work » ne veut pas dire qu'il a fini : garde la surveillance et attends son rapport.

**Agent bloqué** : alerte `SANS ACTIVITÉ` ou `TOURNE EN ROND` (arrête l'agent avec TaskStop), ou rapport marqué partiel (budget de tours épuisé). Pour un agent sur une tâche : `bash <scripts>/compteur.sh T-nnn relances +1` ; sous la limite, relance un agent neuf avec `Note: reprise après blocage` ; `LIMITE DÉPASSÉE` : pour le `developer` ou le `reviewer`, passe à l'étape 4.5. L'`architect` ou l'`ux-designer` se relance une fois ; second blocage : arrête-toi et dis à l'humain ce qui bloque.

**Playwright indisponible** : rapport de l'`ux-designer` qui commence par `BLOQUÉ: Playwright indisponible`. Ne le relance pas : arrête-toi et donne à l'humain le message d'erreur. Il installe le navigateur ou active le MCP, puis relance la commande.

**Données de test** : alerte `DONNÉES DE TEST` (arrête l'agent avec TaskStop, puis `rm -rf <slug-projet>/.test-data`), ou `DONNÉES À ARBITRER` signalé par le `developer`. C'est la seule autre pause de la construction : AskUserQuestion qui précise quel jeu de données, sa taille, la limite et pourquoi elle est atteinte. Options : « Réduire le jeu de données (Recommandé) » ou « Autoriser <n> Go », chacune avec sa conséquence (place disque, durée, ce que le test ne prouvera plus). Ajoute à `project/factory/decisions.md` une `DEC-nnn — Données de test : <jeu>` (numéro : `bash <scripts>/numeros.sh`) avec `Validation humaine: <option> retenue (<date>)`. Si plus de place est autorisée, mets à jour `Limite données de test:` dans plan.md. Puis relance le `developer`, `Cibles: T-nnn`, `Note: données de test : <décision>`. **Ne dépasse jamais la limite sans cet accord.**

## Suivi
`project/factory/suivis/suivi.json` donne à l'humain, à tout moment, les étapes de la commande, la progression de chacune et la progression globale, et les messages, alertes et erreurs. Seul `bash <scripts>/suivi.sh` l'écrit : ne l'écris ni ne le lis toi-même. Les scripts y consignent seuls ce qu'ils font (commits, corrections, blocages, suites, livraison, erreurs) et la surveillance ses relevés et ses alertes. Toi, tu signales chaque changement d'étape ou d'état :
- `suivi.sh début build $ARGUMENTS` après l'étape 0, quand la construction continue (une construction interrompue reprend son suivi) ; donne aussitôt à l'humain, en une ligne, l'adresse de la page du projet que renvoie sa ligne `PAGE:` (à ouvrir dans un navigateur : kanban, statistiques et suivi en direct ; un chemin de fichier au lieu d'une adresse : page en lecture seule) ;
- `suivi.sh étape <id> en-cours "<agent · cible>"` à l'ouverture d'une étape et à chaque agent lancé ; en la quittant, `fait`, `ignorée` (rien à y faire), `bloquée` ou `échec`, avec la cause. Étapes : `specifier` (1), `stack` (2), `design` (3, ux-designer), `plan` (3, architect et contrôle du plan), `boucle` (4 ; son avancement en tâches se calcule seul), `suite` (5, avec l'allègement), `livraison` (5, version et tag) ;
- `suivi.sh tâche T-nnn développement "developer"` à chaque lancement ou reprise du developer sur une tâche, et `suivi.sh tâche T-nnn relecture "reviewer"` avant chaque relecture ; les scripts posent seuls les autres phases (contrôles, correction) et la fin (faite, bloquée) ;
- `suivi.sh attente "<sujet>"` juste avant chaque question à l'humain ; l'étape suivante remet le suivi en cours. Toute la commande s'arrête en attendant sa réponse : envoie aussi, juste avant la question, une notification avec l'outil PushNotification (chargé via ToolSearch s'il est différé), en une ligne de moins de 200 caractères qui dit ce qu'on attend de lui (« factory improve : design à approuver, 2 parcours, maquettes dans project/factory/maquettes/ »). Notification non envoyée ou outil indisponible : continue sans rien dire ;
- `suivi.sh message <info|alerte|erreur> "<texte>"` pour ce que tu signales à l'humain sans qu'un script l'ait écrit : agent relancé ou arrêté, Playwright indisponible, défauts du plan restants, données de test arbitrées ;
- `suivi.sh fin <terminé|échec|arrêté> "<résumé en une ligne>"` avant le rapport final, ou quand tu t'arrêtes ; puis la même ligne en notification (PushNotification), précédée du nom de la commande.
Un appel à `suivi.sh` qui échoue ne bloque jamais la construction : signale-le dans le rapport.

Prompt d'appel d'un agent, rien d'autre (l'agent lit lui-même ce dont il a besoin) :
```
Mode: <build|évolution|déblocage, ou rien>
Cibles: <T-nnn, ou rien>
Outils: <scripts>
Note: <une ligne si besoin>
```

## 0. Reprise
Lance `bash <scripts>/etat.sh $ARGUMENTS` et suis sa ligne `PHASE:` :
- `specs-absentes` : propose de déposer les specs (`$ARGUMENTS`, défaut `project/specs/`), ou de les co-construire avec `/factory:ideate <idée en une phrase>`, et arrête-toi.
- `atelier-en-cours` : propose de terminer l'atelier avec `/factory:ideate`. Continue seulement si l'humain le confirme.
- `livré` : le produit a déjà un tag : oriente vers `/factory:improve`.
- `boucle` : reprends à l'étape 4, à la tâche `PROCHAINE:`. `suite` : reprends à l'étape 5.
- `stack-à-valider` : reprends à l'étape 2.
- `planifier` : reprends à l'étape 3 (sans plan, le design ou la planification restent à faire).
- `spécifier` : crée `project/factory/`, puis étape 1.

## 1. Spécifier et proposer la stack
`architect`, `Mode: build`, `Note: specs dans <chemin>`.

## 2. Validation humaine de la stack et des données de test
Si le rapport signale `STACK À VALIDER` ou `DONNÉES À ARBITRER` : lis ces seules DEC, puis **un seul AskUserQuestion** (4 questions max par appel), une question par DEC : `header` = le composant ; options = la recommandée en premier avec « (Recommandé) », puis les autres, chacune avec ses conséquences en mots simples. Consigne la réponse dans la DEC : `Validation humaine: <option> retenue (<date>)`, avec les mots de l'humain s'il a répondu librement. **Ne choisis jamais à sa place.**

## 3. Design, puis plan
`project/factory/plan.md` déjà écrit à l'étape 1 (rien à valider ni à concevoir) : passe au contrôle du plan.
- `Interface:` en tête de `project/factory/spec.md` autre que `aucune`, et pas de `project/factory/design.md` : `ux-designer`, `Mode: build`.
- Puis `architect`, `Note: prêt à planifier` : reprends l'architecte de l'étape 1 avec `SendMessage` (chargé via ToolSearch s'il est différé) pour qu'il ne relise pas les specs, si l'humain a validé la stack et qu'aucun design n'a été fait ; après le design (son contexte a expiré pendant l'attente : le reprendre coûte plus qu'un agent neuf), après une reprise de session, ou si la reprise échoue, appelle un agent neuf avec `Mode: build`.

**Contrôle du plan** : `bash <scripts>/verifier-plan.sh`. `VERDICT: OK` : étape 4. Sinon, reprends l'architecte (`SendMessage`), `Corrections plan:` puis les lignes `DÉFAUT:`, et contrôle de nouveau ; deux passes au plus, puis continue en signalant les défauts restants dans le rapport final.

## 4. Boucle, tâche par tâche, dans l'ordre de plan.md
1. `developer`, `Cibles: T-nnn`. Garde l'identifiant de l'agent (résultat de l'appel). Rapport qui commence par `BLOQUÉ:` : passe directement au point 5.
2. **Contrôles mécaniques** : `bash <scripts>/verifier-tache.sh T-nnn` (test de tâche vert sur le diff actuel, un test nommé par AC, carte du code, données). `VERDICT: OK` : point 3. Sinon c'est une passe de correction (point 4), avec les lignes `DÉFAUT:` pour défauts, sans appeler le reviewer.
3. `reviewer`, `Cibles: T-nnn`. Garde aussi son identifiant.
4. **Correction** (`CORRECTIONS REQUISES`, défauts du point 2, test de tâche rouge ou bloqué, code 124 : la limite de temps a coupé) : `bash <scripts>/compteur.sh T-nnn corrections +1 "<motifs>"` (`<motifs>` : la ligne `MOTIFS:` du reviewer ; sans relecture, rien) ; `LIMITE DÉPASSÉE` (plus de 2 corrections) : point 6. Sinon **reprends les mêmes agents** avec `SendMessage` (chargé via ToolSearch s'il est différé), pour qu'ils gardent leur contexte : au developer, `Corrections:` puis les défauts, une ligne chacun ; puis de nouveau le point 2, et au reviewer s'il avait relu, `Corrections faites : vérifie-les.` (sinon une première relecture, point 3). Si la reprise est impossible, relance un agent neuf : `developer` avec `Note:` = les défauts, puis `reviewer`.
5. OK : `bash <scripts>/commit-tache.sh T-nnn` (indexe, revérifie que le test tracé est vert sur ce diff, commite `feat(T-nnn): <titre>`, ou `fix` pour une correction, et passe la tâche à `fait`). `REFUSÉ` : une passe de correction, `Corrections: relance test-tache.sh`.
6. Toujours en échec : `bash <scripts>/bloquer-tache.sh T-nnn "<cause en une ligne>"` (le travail part dans `project/factory/bloquees/T-nnn.patch` et un stash, la tâche passe `bloquée`), puis `architect`, `Mode: déblocage`, `Cibles: T-nnn`, et reprends la boucle sur les tâches qui la remplacent (`PROCHAINE:` de `etat.sh`). Si celles-ci bloquent aussi : laisse-les `bloquée` et continue. **On ne s'arrête jamais sur un blocage.**

## 5. Suite complète, puis livrer
D'abord la version : `bash <scripts>/version.sh aligner` écrit `0.1.0` dans les manifestes du produit (`package.json`, `Cargo.toml`, `pyproject.toml`, `pubspec.yaml` et leurs fichiers de verrouillage), à la place de la version mise par le squelette, et commite `chore(version)`. Les tâches n'ont passé que leur test de tâche : la suite complète tourne ici. `bash <scripts>/suite.sh`, avec Bash `run_in_background: true` : attends sa notification, sans sonder. Le script ne relance rien si la suite et le lint sont déjà verts sur HEAD (`déjà verte`) ; sa première ligne donne `SUITE:` et la durée, les suivantes l'évolution des durées.
Rouge : traite l'échec comme une tâche de correction (une passe de la boucle, `developer`, `Note: corriger : <tests en échec>`, commit avec `bash <scripts>/commit-tache.sh - fix "<sujet>"`), puis réessaie une fois ; toujours rouge, ne tague pas et signale-le.

**Limite de temps** : `rouge (limite de temps atteinte)` sans aucun test nommé en échec (chaque test a sa propre limite, qui nomme le test bloqué) : la suite est peut-être seulement longue ou la machine chargée. Relance une seule fois `bash <scripts>/suite.sh --limite 1800` ; encore coupée, c'est un blocage : traite-le comme un rouge.

**Durée** : une information, jamais un motif de tâche. Ne lance aucun allègement de toi-même, quelle que soit la durée. Les lignes `DURÉES:` et `EN HAUSSE:` vont dans le rapport, en deux lignes au plus ; la page de suivi liste les tests en hausse et les plus lents, et l'humain y choisit ceux à optimiser (`/factory:improve alléger la suite : <tests>`).

Vert : `git -C <slug-projet> tag v0.1.0`.

## 6. Rapport à l'utilisateur (10 lignes max)
Version et comment lancer le produit ; REQ couvertes / total ; tests (chiffres réels) ; la stack validée ; s'il y a eu design, les 3 décisions marquantes et les pistes hors périmètre ; tâches bloquées et pourquoi (`etat.sh`) ; agents arrêtés par la surveillance et limite de données autorisée, s'il y en a ; la suite : `/factory:improve <proposition>`, `/factory:review` pour une revue de projet, `/factory:release` pour livrer (tag et push) les évolutions.

Interdits : déclarer un succès sans sortie de tests ; lancer des tests sans limite de temps ; découper la suite, ou l'alléger sans que l'humain le demande ; fixer la stack sans l'humain ; dépasser la limite de données de test sans son accord ; modifier `project/specs/` ; écrire du code sans tâche ; commiter autrement qu'avec `commit-tache.sh`.
