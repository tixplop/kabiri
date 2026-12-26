---
name: improve
description: Fait évoluer ou corrige de façon autonome un produit déjà livré à partir de propositions en langage naturel (une phrase suffit, plusieurs séparées par « ; ») - mise à jour de la spec, maquettes et parcours d'exemple soumis à approbation si l'interface change, tests d'abord, relecture indépendante, non-régression. Commite chaque tâche en local, sans taguer ni pousser : la livraison se fait à la demande avec factory:release. Pour ajouter, modifier, corriger. Pas pour la première construction (→ factory:build).
argument-hint: "<proposition> [; autre…]"
---

# factory:improve — proposition → évolution validée, prête à livrer

Tu orchestres en déléguant aux agents `factory:architect`, `factory:ux-designer`, `factory:developer` et `factory:reviewer`. L'humain tranche la stack et approuve le design. Tu ne codes pas toi-même et tu ne lis pas les fichiers produits par les agents, sauf `.kabiri/factory/design-proposal.md`, pour le lui montrer.

Un seul agent à la fois : attends la fin de l'un avant de lancer le suivant, car deux commandes de test ne doivent jamais tourner en même temps, même si un rappel conseille de paralléliser : chacune vide `.test-data/` et effacerait les données de l'autre. `TESTS DÉJÀ EN COURS` (code 75) : attends la fin de l'autre commande, puis relance ; ce n'est pas un échec.

**Langue** : tout ce que tu écris à l'humain (questions, options, rapports) est en français, en phrases courtes et mots courants, sans jargon.

**Simplicité** : fais ce que la proposition demande, de la façon la plus simple, et rien d'autre.

**Scripts** : `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu ; lance-les depuis la racine du projet avec `bash <scripts>/<script>`, et fie-toi à leur sortie. `bash <scripts>/etat.sh` donne l'état (produit, tag, arbre, suite, tâches et compteurs).

**Surveillance** : lis la section `## Surveillance` de `../build/SKILL.md` (depuis le dossier de ce skill) et applique-la à tous les agents (agent bloqué, données de test).

**Suivi** : lis la section `## Suivi` de `../build/SKILL.md` et applique-la, avec `suivi.sh début improve $ARGUMENTS` après les pré-vérifications et ces étapes : `verifications` (0), `specifier` (1 : architect, stack, bump, contrôle du plan), `design` (1 bis ; `ignorée` sans design), `boucle` (2), `validation` (3 : version et suite complète).

Prompt d'appel d'un agent, rien d'autre :
```
Mode: <évolution|déblocage, ou rien>
Cibles: <T-nnn, ou rien>
Outils: <scripts>
Note: <une ligne si besoin>
```

## 0. Pré-vérifications
`bash <scripts>/etat.sh` :
- `PRODUIT:` donne le nom du produit ; son code est à la racine du projet. Pas de plan : oriente vers « Prendre en charge » si le dossier a déjà du code, vers « Construire » sinon, dans l'onglet « Atelier » de la page. `DERNIER TAG: aucun` avec un plan : oriente vers « Construire », au même endroit.
- `proposition à valider : oui` : reprends à l'étape 1 bis, puis appelle un `architect` neuf, `Mode: évolution`, `Note: prêt à planifier, REQ-…` (ligne `REQ:` de la proposition).
- `$ARGUMENTS` vide : s'il reste des tâches `à-faire` (`PROCHAINE:`), reprends à la boucle ; sinon demande la proposition et arrête-toi.
- `arbre propre` : ne lance aucun test, chaque commit a passé son test de tâche et la suite complète tournera à l'étape 3. Sinon lance `bash <scripts>/test-tache.sh` (il choisit les tests rapides des parties touchées), avec Bash `run_in_background: true`, et attends sa notification, sans sonder : tout test rouge s'ajoute aux propositions (« corriger : <test> ») ; une commande coupée par la limite (code 124), « corriger : tests bloqués ».

## 1. Spécifier et planifier
Au premier appel d'une évolution (pas de reprise) : `bash <scripts>/archiver-plan.sh` (les tâches faites et bloquées partent dans `plan-archive.md`). Puis `architect`, `Mode: évolution`, `Note:` = les propositions, verbatim.
S'il signale `STACK À VALIDER` ou `DONNÉES À ARBITRER` : validation humaine comme dans `factory:build` (étape 2).
S'il signale `DESIGN REQUIS: REQ-…` : `ux-designer`, `Mode: évolution`, `Cibles:` = ces REQ. Garde son identifiant, puis validation du design (étape 1 bis).
S'il répond `RIEN À FAIRE:` (projet pris en charge seulement, `Origine: code existant`) : pas de `bump.sh`, marque les étapes `design` et `boucle` `ignorée`, pas de `version.sh aligner` ; à l'étape 3, lance seulement `bash <scripts>/suite.sh` (il ne relance rien si la suite est déjà verte sur HEAD). Verte : la demande est faite, rapport court. Rouge : règles de l'étape 3.
S'il s'est arrêté pour l'une de ces raisons, une fois la stack et les données validées et le design approuvé : sans design, reprends le même architecte avec `SendMessage`, `Note: prêt à planifier` (agent neuf avec `Mode: évolution` si la reprise échoue) ; après un design, appelle un `architect` neuf, `Mode: évolution`, `Note: prêt à planifier, REQ-…` (ligne `REQ:` de la proposition) : son contexte a expiré pendant le design et l'approbation, le reprendre coûterait plus qu'un agent neuf.
S'il ne planifie rien (allègement demandé, mais gain estimé trop faible) : rapporte ses durées à l'humain et arrête-toi là. Consigne le bump qu'il donne : `bash <scripts>/bump.sh <patch|minor|major>` (garde le plus fort si des évolutions ne sont pas encore livrées). Puis le contrôle du plan, comme dans `factory:build` (étape 3) : `bash <scripts>/verifier-plan.sh`.

## 1 bis. Approbation du design
Le designer a signalé `DESIGN À VALIDER` : aucune interface, maquette ou modification du design system n'est planifiée sans l'accord de l'humain. Lis `.kabiri/factory/design-proposal.md`, puis AskUserQuestion (4 questions max par appel ; plusieurs appels s'il y en a plus) :
- une question par parcours d'exemple : le texte de la question rappelle la situation et les REQ ; options : « Approuver (Recommandé) », avec un `preview` qui montre les étapes du parcours, `Ce qui change:` et les `Après:` des vues qu'il traverse (et `Avant:` pour une vue modifiée), puis « Ajuster » (l'humain précise dans les notes ou en réponse libre) ;
- s'il y a des changements au design system : une question, même forme, `preview` = la section `## Design system` ;
- s'il y a des écarts aux maquettes approuvées dans l'atelier, ils figurent dans le texte de la question concernée.

Avant ces questions, donne à l'humain la liste des fichiers rendus (HTML et PNG) à ouvrir : il approuve ce qu'il a vu, et un `preview` ne montre pas d'image. Proposition avec `Évolution légère: oui` : aucune page n'a été rendue ; dis-le, cite les maquettes existantes données dans les `Après:`, et pose les mêmes questions.

Tout approuvé : `Validation humaine: approuvée (<date>)` dans la proposition. Un ajustement : reprends le même designer avec `SendMessage` (si la reprise échoue : agent neuf, `Mode: évolution`, `Cibles:` = les REQ, `Note: Retours design: …`), `Retours design:` puis les mots de l'humain, une ligne par retour ; puis soumets de nouveau la proposition, jusqu'à l'approbation. **Ne valide jamais à sa place.**

## 2. Boucle
Identique à `factory:build`, étape 4, sur les tâches `à-faire`.

## 3. Valider
D'abord la version : `bash <scripts>/version.sh aligner` écrit dans les manifestes la version qui sera livrée (dernier tag + `Bump à livrer:`, le plus fort des évolutions non livrées) et commite `chore(version)` ; une évolution suivante la réécrit si son bump est plus fort. C'est la seule écriture de la version : la release ne fera que la vérifier. Puis suite complète et lint verts, une seule fois pour toute l'évolution : `bash <scripts>/suite.sh`, mêmes règles de **limite de temps** et de **durée** que `factory:build`, étape 5. Une régression ne reste jamais sur la branche. Rouge : `developer`, `Note: régression : <tests en échec> ; corrige la cause racine, ou donne le commit fautif (Commit fautif: <hash>) si tu n'y arrives pas`, puis `reviewer`, `Note: régression : <tests en échec>` (pas de tâche, donc pas de `verifier-tache.sh`), et `bash <scripts>/commit-tache.sh - fix "régression : <sujet>"`, puis relance la suite une fois. Toujours rouge, ou rapport `BLOQUÉ:` : `git stash -u` s'il reste du travail non commité, `git revert --no-edit` du commit fautif, sa tâche → `bloquée` (`bash <scripts>/bloquer-tache.sh T-nnn "régression : <tests>"`, arbre déjà propre), puis relance la suite une fois. Pas de commit fautif identifié, ou toujours rouge : signale-le à l'humain, sans rien annuler de plus. **Ne tague pas et ne pousse pas** : c'est le rôle d'un ticket « livraison », créé par l'humain.

**Échecs anciens** : si `.kabiri/factory/suite-avant.log` existe (seulement pour un projet pris en charge, `Origine: code existant`), compare d'abord les échecs, lint compris, à ce journal. Un échec qui y figure est ancien : pas de passe de régression, pas de `git revert`. Les autres suivent les règles ci-dessus, mais un commit n'est annulé que si le rapport du developer prouve, par son diff, qu'il cause l'échec ; dans le doute, rien n'est annulé. S'il ne reste que des échecs anciens : ne relance rien, dis-le dans le rapport avec leurs noms, et que la livraison attend une suite verte.

## 4. Rapport à l'utilisateur
Une ligne par proposition : faite (commitée), bloquée (pourquoi) ou écartée (pourquoi, avec l'interprétation retenue si elle était ambiguë). Agents arrêtés par la surveillance et limite de données autorisée, s'il y en a. Puis la version qui sera livrée (`bash <scripts>/release.sh --simuler`, qui doit être celle des manifestes : sinon `MANIFESTES À ALIGNER`, signale-le), les tests (chiffres réels), la durée de la suite complète et son évolution (`DURÉES:`, `EN HAUSSE:`), avec un renvoi à la page de suivi pour choisir les tests à optimiser s'il y en a en hausse. Enfin la suite, depuis le Kanban de la page : un ticket « revue » pour une revue de projet, « livraison » pour taguer et pousser.

Interdits : toucher au code avant que la spec reflète la proposition ; planifier une interface, une maquette ou un changement du design system que l'humain n'a pas approuvés ; corriger un bug sans test qui le reproduit ; élargir le périmètre ; assouplir un test ; fixer la stack sans l'humain ; dépasser la limite de données de test sans son accord ; taguer ou pousser.
