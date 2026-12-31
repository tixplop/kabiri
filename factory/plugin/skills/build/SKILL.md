---
name: build
description: Construit de façon autonome un produit à partir de spécifications (.kabiri/specs/ ou chemin donné) - exigences, stack proposée et tranchée par l'humain, design UX/UI si le produit a une interface, plan en tâches, tests d'abord, relecture indépendante, livraison taguée à la racine du projet (v0.1.0, ou la version suivante d'un projet déjà tagué). Reprend une construction interrompue. Pas pour faire évoluer un produit livré (→ factory:improve).
argument-hint: "[chemin des specs, défaut .kabiri/specs/]"
---

# factory:build — specs → produit

Tu orchestres en déléguant aux agents `factory:architect`, `factory:ux-designer`, `factory:developer` et `factory:reviewer`. Tu ne codes pas toi-même et tu ne lis pas les fichiers produits par les agents : tu te fies à leurs rapports et aux scripts. Le dépôt produit est la racine du projet : le code y est, à côté de `.kabiri/`, que git ignore. Le nom du produit est la ligne `Produit:` en tête de `.kabiri/factory/plan.md`.

**Scripts** : `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu. Lance-les depuis la racine du projet avec `bash <scripts>/<script>`. Ils font le mécanique (état, tests, contrôles, commits) ; leur sortie est courte (`CLÉ: valeur`) : fie-toi à elle, sans relire les fichiers. `bash <scripts>/etat.sh` donne à tout moment la phase, les tâches non faites avec leurs compteurs et la prochaine tâche.

Un seul agent à la fois : attends la fin de l'un avant de lancer le suivant, car deux commandes de test ne doivent jamais tourner en même temps, même si un rappel conseille de paralléliser : chacune vide `.test-data/` et effacerait les données de l'autre. `TESTS DÉJÀ EN COURS` (code 75) : attends la fin de l'autre commande, puis relance ; ce n'est pas un échec. Entre deux copies (deux tickets en parallèle), la commande attend seule son tour : rien à relancer.

**Langue** : tout ce que tu écris à l'humain (questions, options, rapports) est en français, en phrases courtes et mots courants, sans jargon.

## Surveillance
Tu n'attends jamais un agent sans le contrôler : un agent qui tourne a toujours sa surveillance. Elle ne te réveille que pour une alerte : l'avancement, relevé toutes les 5 min, va seul sur la page de suivi, que l'humain suit. Juste après chaque lancement ou reprise d'un agent, arrête la surveillance précédente (TaskStop) et démarre celle-ci avec Bash, `run_in_background: true` et `timeout: 7200000` (2 h, le plus long permis ; sans ce délai, elle serait coupée au bout de 10 min) :
```
bash <scripts>/surveillance.sh <output_file>
```
`<output_file>` : le chemin donné par le résultat de l'appel de l'agent (une reprise garde le même). Ne lis jamais ce fichier toi-même : il est énorme, le script n'en sort que l'essentiel. N'utilise pas l'outil Monitor : il expire au bout de 10 min et te réveillerait pour rien.

La surveillance ne te prévient qu'en s'arrêtant. Lis alors sa sortie à elle (le fichier donné par sa notification), sauf si l'agent a déjà rendu son rapport ou si tu l'as arrêté :
- Aucune alerte, code 0 : l'agent a fini ou a été arrêté. Aucun autre appel d'outil : attends son rapport s'il n'est pas encore arrivé.
- `FORMAT DU JOURNAL INCONNU` : signale-le une fois à l'humain (la détection des boucles ne marche plus), et relance aussitôt la même commande avec `--format-connu` à la fin, comme pour toute autre surveillance de cet agent.
- `SANS ACTIVITÉ`, `TOURNE EN ROND` : voir « Agent bloqué ». `DONNÉES DE TEST` : voir « Données de test ».
- Coupée par sa limite de 2 h, agent encore en cours : relance-la en un seul appel, sans rien dire à l'humain.

Arrête-la (TaskStop) avant toute question à l'humain et dès que l'agent a fini, dans le même message que ton action suivante, puis relance-la avec l'agent suivant. Si tu l'oublies, elle s'arrête seule, une minute environ après la fin de l'agent : ne réponds à cette notification par aucun appel d'outil. Une notification « waiting on its own background work » ne veut pas dire qu'il a fini : garde la surveillance et attends son rapport.

**Agent bloqué** : alerte `SANS ACTIVITÉ` ou `TOURNE EN ROND` (arrête l'agent avec TaskStop), ou rapport marqué partiel (budget de tours épuisé). Pour un agent sur une tâche : `bash <scripts>/compteur.sh T-nnn relances +1` ; sous la limite, relance un agent neuf avec `Note: reprise après blocage` ; `LIMITE DÉPASSÉE` : pour le `developer` ou le `reviewer`, passe à l'étape 4.5. L'`architect` ou l'`ux-designer` se relance une fois ; second blocage : arrête-toi et dis à l'humain ce qui bloque.

**Playwright indisponible** : rapport de l'`ux-designer` qui commence par `BLOQUÉ: Playwright indisponible`. Ne le relance pas : arrête-toi et donne à l'humain le message d'erreur. Il installe le navigateur ou active le MCP, puis relance la commande.

**Données de test** : alerte `DONNÉES DE TEST` (arrête l'agent avec TaskStop, puis `rm -rf .test-data`), ou `DONNÉES À ARBITRER` signalé par le `developer`. C'est, avec « Test de tâche coupé » (`## Surveillance`), la seule autre pause de la construction : AskUserQuestion qui précise quel jeu de données, sa taille, la limite et pourquoi elle est atteinte. Options : « Réduire le jeu de données (Recommandé) » ou « Autoriser <n> Go », chacune avec sa conséquence (place disque, durée, ce que le test ne prouvera plus). Ajoute à `.kabiri/factory/decisions.md` une `DEC-nnn — Données de test : <jeu>` (réserve chaque numéro nouveau avant de l'écrire, avec la quantité : `bash <scripts>/numeros.sh réserver DEC=1`) avec `Validation humaine: <option> retenue (<date>)`. Si plus de place est autorisée, mets à jour `Limite données de test:` dans plan.md. Puis relance le `developer`, `Cibles: T-nnn`, `Note: données de test : <décision>`. **Ne dépasse jamais la limite sans cet accord.**

**Machine chargée** : n'attends pas qu'elle soit libre. Avant de lancer des tests, ni toi ni tes agents ne surveillez la charge, la mémoire ou les programmes ouverts, et personne n'écrit un script qui attend le calme. Seule exception : l'humain l'a accepté en réponse à une question ; l'accord vaut pour l'attente demandée, pas pour une autre. Ne demande pas à l'humain de fermer un programme avant d'avoir essayé une limite plus longue. Attendre la fin d'une autre commande de tests (code 75, ou tour des deux tickets) reste permis.

**Test de tâche coupé** : lance `test-tache.sh` et `suite.sh` avec `run_in_background: true` et `timeout: 7200000`, un délai plus long que la limite de leurs commandes, pour que l'outil ne les arrête pas avant elle (l'attente de l'autre ticket y compte).
- Coupé une première fois sans échec constaté (`RELANCE POSSIBLE:`) : relance une seule fois, avec la commande donnée par le script, telle quelle. Ce n'est pas une correction.
- Relance coupée aussi (`LIMITE À ARBITRER:`, vue par toi ou rendue par l'agent) : AskUserQuestion, avec les limites, les durées mesurées et le nombre de fichiers de tests finis. Deux choix : « Autoriser <s> s », une limite encore plus longue que la dernière atteinte, ou « Mettre la tâche de côté ». Aucun n'est marqué « (Recommandé) », pour que la question soit toujours posée. Accord : reprends l'agent avec `Note: accord de l'humain : relance test-tache.sh --limite <s> --accord` (toi-même si c'est toi qui l'as lancé, avec les mêmes `--integ` et `--e2e`). Mise de côté : point 6 de l'étape 4. Sans tâche (régression, `Cibles: rien`) : pas de `bloquer-tache.sh`, suis les règles de la suite rouge du skill en cours, comme pour un rouge qui persiste. Seul un accord reçu permet `--accord`.
- Un test rouge reste rouge : ni relance pour obtenir du vert, ni test retiré ou allégé. Ne relève ni le timeout d'un test ni une limite de `plan.md` : seule l'option `--limite` des scripts est permise.
- La suite complète a sa propre relance unique (étape 5) : coupée une seconde fois, elle est traitée comme un rouge.

## Suivi
`.kabiri/factory/suivis/suivi.json` donne à l'humain, à tout moment, les étapes de la commande, la progression de chacune et la progression globale, et les messages, alertes et erreurs. Seul `bash <scripts>/suivi.sh` l'écrit : ne l'écris ni ne le lis toi-même. Les scripts y consignent seuls ce qu'ils font (commits, corrections, blocages, suites, livraison, erreurs) et la surveillance ses relevés et ses alertes. Toi, tu signales chaque changement d'étape ou d'état :
- `suivi.sh début build $ARGUMENTS` après l'étape 0, quand la construction continue (une construction interrompue reprend son suivi) ;
- `suivi.sh étape <id> en-cours "<agent · cible>"` à l'ouverture d'une étape et à chaque agent lancé ; en la quittant, `fait`, `ignorée` (rien à y faire), `bloquée` ou `échec`, avec la cause. Étapes : `specifier` (1), `stack` (2), `design` (3, ux-designer), `plan` (3, architect et contrôle du plan), `boucle` (4 ; son avancement en tâches se calcule seul), `suite` (5, avec l'allègement), `livraison` (5, version et tag) ;
- `suivi.sh tâche T-nnn développement "developer"` à chaque lancement ou reprise du developer sur une tâche, et `suivi.sh tâche T-nnn relecture "reviewer"` avant chaque relecture ; les scripts posent seuls les autres phases (contrôles, correction) et la fin (faite, bloquée) ;
- `suivi.sh attente "<sujet>"` juste avant chaque question à l'humain ; l'étape suivante remet le suivi en cours.
- `suivi.sh message <info|alerte|erreur> "<texte>"` pour ce que tu signales à l'humain sans qu'un script l'ait écrit : agent relancé ou arrêté, Playwright indisponible, défauts du plan restants, données de test arbitrées ;
- `suivi.sh fin <terminé|échec|arrêté> "<résumé en une ligne>"` avant le rapport final, ou quand tu t'arrêtes.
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
- `specs-absentes` : propose de déposer les specs (`$ARGUMENTS`, défaut `.kabiri/specs/`), ou de les co-construire avec l'atelier (onglet « Atelier » de la page), et arrête-toi.
- `atelier-en-cours` : propose de terminer l'atelier (onglet « Atelier » de la page, « Reprendre l'atelier »). Continue seulement si l'humain le confirme.
- `livré` : le produit a déjà un tag : oriente vers un ticket « demande » du Kanban.
- `boucle` : reprends à l'étape 4, à la tâche `PROCHAINE:`. `suite` : reprends à l'étape 5.
- `stack-à-valider` : reprends à l'étape 2.
- `planifier` : reprends à l'étape 3 (sans plan, le design ou la planification restent à faire).
- `spécifier` : crée `.kabiri/factory/`, puis étape 1.

## 1. Spécifier et proposer la stack
`architect`, `Mode: build`, `Note: specs dans <chemin>`.

## 2. Validation humaine de la stack et des données de test
Si le rapport signale `STACK À VALIDER` ou `DONNÉES À ARBITRER` : lis ces seules DEC, puis **un seul AskUserQuestion** (4 questions max par appel), une question par DEC : `header` = le composant ; options = la recommandée en premier avec « (Recommandé) », puis les autres, chacune avec ses conséquences en mots simples. Consigne la réponse dans la DEC : `Validation humaine: <option> retenue (<date>)`, avec les mots de l'humain s'il a répondu librement. **Ne choisis jamais à sa place.**

## 3. Design, puis plan
`.kabiri/factory/plan.md` déjà écrit à l'étape 1 (rien à valider ni à concevoir) : passe au contrôle du plan.
- `Interface:` en tête de `.kabiri/factory/spec.md` autre que `aucune`, et pas de `.kabiri/factory/design.md` : `ux-designer`, `Mode: build`.
- Puis `architect`, `Note: prêt à planifier` : reprends l'architecte de l'étape 1 avec `SendMessage` (chargé via ToolSearch s'il est différé) pour qu'il ne relise pas les specs, si l'humain a validé la stack et qu'aucun design n'a été fait ; après le design (son contexte a expiré pendant l'attente : le reprendre coûte plus qu'un agent neuf), après une reprise de session, ou si la reprise échoue, appelle un agent neuf avec `Mode: build`.

**Contrôle du plan** : `bash <scripts>/verifier-plan.sh`. `VERDICT: OK` : étape 4. Sinon, reprends l'architecte (`SendMessage`), `Corrections plan:` puis les lignes `DÉFAUT:`, et contrôle de nouveau ; deux passes au plus, puis continue en signalant les défauts restants dans le rapport final.

## 4. Boucle, tâche par tâche, dans l'ordre de plan.md
**Écarts au plan** : le rapport du `developer` peut contenir des lignes `ÉCART: <contrat ou code> — <ce qui change> — <raison>`. Partout où cette étape les transmet, passe-les telles quelles dans `Note:`, une ligne par écart (`Note:` prend alors plusieurs lignes). Sans écart, les appels aux agents ne changent pas : il n'y a aucune ligne « ÉCART: » à passer.

**Tests vus rouges** : le rapport du `developer` a la ligne `ROUGE: n/m tests vus rouges avant le code — <les autres, et pourquoi>`, ou `ROUGE: aucun nouveau test`. Passe-la telle quelle au `reviewer`, dans `Note:`, avec les lignes « ÉCART: » s'il y en a. Elle ne concerne que la tâche en cours : ne la transmets pas aux tâches suivantes. Si elle manque, dis-le au `reviewer` dans `Note:`, sans relancer le `developer`.

1. `developer`, `Cibles: T-nnn`, `Note:` = les écarts des tâches déjà commitées, s'il y en a. Garde l'identifiant de l'agent (résultat de l'appel). Rapport qui commence par `BLOQUÉ:` : passe directement au point 5. Rapport avec `LIMITE À ARBITRER:` : pose la question de « Test de tâche coupé » (`## Surveillance`) avant le point 2, sans compter de correction.
2. **Contrôles mécaniques** : `bash <scripts>/verifier-tache.sh T-nnn` (test de tâche vert sur le diff actuel, un test nommé par AC, carte du code, données). `VERDICT: OK` : point 3. Sinon c'est une passe de correction (point 4), avec les lignes `DÉFAUT:` pour défauts, sans appeler le reviewer.
3. `reviewer`, `Cibles: T-nnn`, `Note:` = les lignes « ÉCART: » du rapport du developer et les écarts des tâches déjà commitées, s'il y en a. Ajoute à `Note:` la ligne « ROUGE: » de ce rapport, ou dis qu'elle manque. Garde aussi son identifiant.
4. **Correction** (`CORRECTIONS REQUISES`, défauts du point 2, test de tâche rouge ou bloqué, code 124 avec un test en échec) : `bash <scripts>/compteur.sh T-nnn corrections +1 "<motifs>"` (`<motifs>` : la ligne `MOTIFS:` du reviewer ; sans relecture, rien) ; `LIMITE DÉPASSÉE` (plus de 2 corrections) : point 6. Sinon **reprends les mêmes agents** avec `SendMessage` (chargé via ToolSearch s'il est différé), pour qu'ils gardent leur contexte : au developer, `Corrections:` puis les défauts, une ligne chacun ; puis de nouveau le point 2, et au reviewer s'il avait relu, `Corrections faites : vérifie-les.`, suivi des lignes « ÉCART: » apparues pendant la correction, et de la ligne « ROUGE: » à jour (sinon une première relecture, point 3). Si la reprise est impossible, relance un agent neuf : `developer` avec `Note:` = les défauts, puis `reviewer`. Une coupure sans échec constaté n'est pas une correction : voir « Test de tâche coupé » (`## Surveillance`).
5. OK : `bash <scripts>/commit-tache.sh T-nnn` (indexe, revérifie que le test tracé est vert sur ce diff, commite `feat(T-nnn): <titre>`, ou `fix` pour une correction, et passe la tâche à `fait`). `REFUSÉ` : une passe de correction, `Corrections: relance test-tache.sh`. Après le commit, passe les lignes « ÉCART: » de la tâche, telles quelles, dans la `Note:` du developer et du reviewer de chaque tâche restante, en plus de ce que `Note:` contient déjà. Un écart qui rend une tâche restante irréalisable : traite-la par le point 6, avec l'écart pour cause.
6. Toujours en échec : `bash <scripts>/bloquer-tache.sh T-nnn "<cause en une ligne>"` (le travail part dans `.kabiri/factory/bloquees/T-nnn.patch` et un stash, la tâche passe `bloquée`), puis `architect`, `Mode: déblocage`, `Cibles: T-nnn`, et reprends la boucle sur les tâches qui la remplacent (`PROCHAINE:` de `etat.sh`). Si celles-ci bloquent aussi : laisse-les `bloquée` et continue. **On ne s'arrête jamais sur un blocage.**

## 5. Suite complète, puis livrer
D'abord la version : `bash <scripts>/version.sh aligner` écrit la version à livrer (`0.1.0` sans tag antérieur, sinon la suivante du dernier tag) dans les manifestes du produit (`package.json`, `Cargo.toml`, `pyproject.toml`, `pubspec.yaml` et leurs fichiers de verrouillage), à la place de la version mise par le squelette, et commite `chore(version)`. Sa ligne `VERSION ALIGNÉE: vX.Y.Z` est la version de cette construction : c'est elle que tu tagues et que tu donnes à l'humain. Les tâches n'ont passé que leur test de tâche : la suite complète tourne ici. `bash <scripts>/suite.sh`, avec Bash `run_in_background: true` : attends sa notification, sans sonder. Le script ne relance rien si la suite et le lint sont déjà verts sur HEAD (`déjà verte`) ; sa première ligne donne `SUITE:` et la durée, les suivantes l'évolution des durées.
Rouge : traite l'échec comme une tâche de correction (une passe de la boucle, `developer`, `Note: corriger : <tests en échec>`, commit avec `bash <scripts>/commit-tache.sh - fix "<sujet>"`), puis réessaie une fois ; toujours rouge, ne tague pas et signale-le.

**Limite de temps** : `rouge (limite de temps atteinte)` sans aucun test nommé en échec (chaque test a sa propre limite, qui nomme le test bloqué) : la suite est peut-être seulement longue ou la machine chargée. Relance une seule fois `bash <scripts>/suite.sh --limite 1800` ; encore coupée, c'est un blocage : traite-le comme un rouge.

**Durée** : une information, jamais un motif de tâche. Ne lance aucun allègement de toi-même, quelle que soit la durée. Les lignes `DURÉES:` et `EN HAUSSE:` vont dans le rapport, en deux lignes au plus ; la page de suivi liste les tests en hausse et les plus lents, et l'humain y choisit ceux à optimiser (ticket « demande » : « alléger la suite : <tests> »).

Vert : `git tag vX.Y.Z`, la version de `VERSION ALIGNÉE:`. Ligne finie par `(déjà taguée)` : rien à taguer.

## 6. Rapport à l'utilisateur (10 lignes max)
Version et comment lancer le produit ; REQ couvertes / total ; tests (chiffres réels) ; la stack validée ; s'il y a eu design, les 3 décisions marquantes et les pistes hors périmètre ; tâches bloquées et pourquoi (`etat.sh`) ; agents arrêtés par la surveillance et limite de données autorisée, s'il y en a ; la suite, depuis le Kanban de la page : un ticket « demande » pour une évolution, « revue » pour une revue de projet, « livraison » pour livrer (tag et push) les évolutions.

Interdits : déclarer un succès sans sortie de tests ; lancer des tests sans limite de temps ; découper la suite (seule exception : les lots de test de `plan.md`), ou l'alléger sans que l'humain le demande ; fixer la stack sans l'humain ; dépasser la limite de données de test sans son accord ; modifier `.kabiri/specs/` ; écrire du code sans tâche ; commiter autrement qu'avec `commit-tache.sh`.
