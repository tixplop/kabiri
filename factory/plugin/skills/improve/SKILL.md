---
name: improve
description: Fait évoluer ou corrige de façon autonome un produit déjà livré à partir de propositions en langage naturel (une phrase suffit, plusieurs séparées par « ; ») - mise à jour de la spec, tests, relecture indépendante, non-régression. Un ticket simple prend la voie directe (un seul agent, puis un relecteur) ; sinon, cycle complet, avec maquettes et parcours d'exemple soumis à approbation si l'interface change, et tests d'abord. Commite chaque tâche en local, sans taguer ni pousser : la livraison se fait à la demande avec factory:release. Pour ajouter, modifier, corriger. Pas pour la première construction (→ factory:build).
argument-hint: "<proposition> [; autre…]"
---

# factory:improve — proposition → évolution validée, prête à livrer

Tu orchestres en déléguant aux agents `factory:architect`, `factory:ux-designer`, `factory:developer`, `factory:reviewer` et `factory:direct` (voie directe). L'humain tranche la stack et approuve le design. Tu ne codes pas toi-même et tu ne lis pas les fichiers produits par les agents, sauf `.kabiri/factory/design-proposal.md`, pour le lui montrer, et l'analyse du ticket, s'il y en a une.

Un seul agent à la fois : attends la fin de l'un avant de lancer le suivant, car deux commandes de test ne doivent jamais tourner en même temps, même si un rappel conseille de paralléliser : chacune vide `.test-data/` et effacerait les données de l'autre. `TESTS DÉJÀ EN COURS` (code 75) : attends la fin de l'autre commande, puis relance ; ce n'est pas un échec. Entre deux copies (deux tickets en parallèle), la commande attend seule son tour : rien à relancer.

**Langue** : tout ce que tu écris à l'humain (questions, options, rapports) est en français, en phrases courtes et mots courants, sans jargon.

**Simplicité** : fais ce que la proposition demande, de la façon la plus simple, et rien d'autre.

**Scripts** : `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu ; lance-les depuis la racine du projet avec `bash <scripts>/<script>`, et fie-toi à leur sortie. `bash <scripts>/etat.sh` donne l'état (produit, tag, arbre, suite, tâches et compteurs).

**Surveillance** : lis la section `## Surveillance` de `../build/SKILL.md` (depuis le dossier de ce skill) et applique-la à tous les agents (agent bloqué, données de test) ; ses règles « Machine chargée » et « Test de tâche coupé » valent aussi pour toi.

**Suivi** : lis la section `## Suivi` de `../build/SKILL.md` et applique-la, avec `suivi.sh début improve $ARGUMENTS` après les pré-vérifications et ces étapes : `verifications` (0), `specifier` (1 : architect, stack, bump, contrôle du plan), `design` (1 bis ; `ignorée` sans design), `boucle` (2, ou la voie directe, où `specifier` et `design` sont `ignorée`), `validation` (3 : version et suite complète).

Prompt d'appel d'un agent, rien d'autre :
```
Mode: <évolution|déblocage, ou rien>
Cibles: <T-nnn, ou rien>
Outils: <scripts>
Analyse: <chemin ; ligne présente seulement dans les cas de « Analyse du ticket »>
Note: <une ligne si besoin>
```

## Analyse du ticket
Kabiri a pu faire analyser la demande avant cette session : la consigne de ta session donne alors le chemin du fichier (`.kabiri/analyses/<numéro>.md`). Sans ce chemin, il n'y a pas d'analyse : ne la cherche pas, et suis ce skill sans elle.
- Lis-la avant de choisir la voie. Elle a été écrite sur le commit de sa première ligne ; d'autres tickets ont pu passer depuis. En cas de désaccord, le code a raison.
- Donne son chemin, sans résumé, sur la ligne `Analyse:` du prompt de `architect` (`Mode: évolution`), `ux-designer` et `direct` (`Cibles: rien`, sauf une régression), à chaque agent neuf. `Note:` garde le texte exact du ticket.
- Le `reviewer` reste indépendant : ne lui donne ni l'analyse, ni son chemin, ni ce qu'elle dit. Le `developer` ne la reçoit pas non plus.
- Ne repose pas une question à laquelle l'humain y a déjà répondu, sauf si le code a changé la réponse.
- Ce n'est jamais une approbation : la stack, les données de test et le design passent par les mêmes validations que sans elle, même si l'humain en a parlé dans ses réponses.

## 0. Pré-vérifications
`bash <scripts>/etat.sh` :
- `PRODUIT:` donne le nom du produit ; son code est à la racine du projet. Pas de plan : oriente vers « Prendre en charge » si le dossier a déjà du code, vers « Construire » sinon, dans l'onglet « Atelier » de la page. `DERNIER TAG: aucun` avec un plan : oriente vers « Construire », au même endroit.
- `proposition à valider : oui` : reprends à l'étape 1 bis, puis appelle un `architect` neuf, `Mode: évolution`, `Note: prêt à planifier, REQ-…` (ligne `REQ:` de la proposition).
- `$ARGUMENTS` vide : s'il reste des tâches `à-faire` (`PROCHAINE:`), reprends à la boucle ; sinon demande la proposition et arrête-toi.
- `arbre propre` : ne lance aucun test, chaque commit a passé son test de tâche et la suite complète tournera à l'étape 3. Sinon lance `bash <scripts>/test-tache.sh` (il choisit les tests rapides des parties touchées), avec Bash `run_in_background: true` et `timeout: 7200000`, et attends sa notification, sans sonder : tout test rouge, y compris dans une commande coupée par la limite (code 124), s'ajoute aux propositions (« corriger : <test> »). Commande coupée sans échec constaté (`RELANCE POSSIBLE:`) : relance toi-même une seule fois avec la commande donnée. Relance coupée aussi (`LIMITE À ARBITRER:`) : pose la question de « Test de tâche coupé », où « Mettre la tâche de côté » devient « L'ajouter aux corrections à faire » (il n'y a pas encore de tâche) ; mis de côté, ajoute « corriger : tests bloqués ».

## Choisir la voie
Après les pré-vérifications et `suivi.sh début`, et avant tout appel à un agent, choisis la voie d'après les propositions. Avec une analyse, pars de la voie qu'elle propose : garde-la, sauf si un des cas ci-dessous impose le cycle complet ou si le code a changé depuis au point de la contredire.
- **Voie directe** : le ticket est clair et tient en une seule tâche. Une vue existante modifiée sans nouveau composant peut la prendre : elle n'a alors ni maquette ni approbation.
- **Cycle complet** (étapes 1 à 3) dans chacun de ces cas :
  - plusieurs tâches ;
  - une nouvelle vue ou un nouveau composant ;
  - un changement du design system ;
  - un choix de stack ou de données à trancher ;
  - un allègement de tests ;
  - un projet pris en charge (`grep '^Origine: code existant' .kabiri/factory/plan.md` trouve la ligne) ;
  - une proposition de design à valider, ou des tâches `à-faire` restantes dans le plan.

  Dans le doute aussi.
- Le ticket demande « cycle complet » : suis-le.

Dis la voie choisie et sa raison en une ligne, à une reprise de l'étape 0 aussi : `bash <scripts>/suivi.sh message info "Voie directe : <raison>"` (ou `"Cycle complet : <raison>"`).

## Voie directe
L'agent `factory:direct` fait tout le travail, puis le `reviewer` le relit : n'appelle ni l'architecte, ni le designer, ni le développeur. Seule exception : une tâche bloquée, dont `build` demande le déblocage à l'architecte.

1. `suivi.sh étape specifier ignorée "voie directe"`, puis de même `design`.
2. `bash <scripts>/archiver-plan.sh`, puis `suivi.sh étape boucle en-cours "direct"`.
3. `direct`, `Cibles: rien`, `Note:` = le texte exact du ticket (les propositions, verbatim). Garde son identifiant.
4. S'il répond `CYCLE COMPLET: <raison>` : ni `bump.sh` ni `compteur.sh`. Dis la nouvelle voie et sa raison (`suivi.sh message info "Cycle complet : <raison>"`, et dans le rapport), marque `boucle` `ignorée`, puis `specifier` `en-cours`, et reprends à l'étape 1 avec le ticket d'origine.
5. Sinon son rapport donne `TÂCHE: T-nnn` et `BUMP:` : `bash <scripts>/bump.sh <patch|minor|major>`, puis `bash <scripts>/verifier-plan.sh` (ses lignes `DÉFAUT:` vont à `direct` comme une correction).
6. Puis l'étape 4 de `factory:build` pour cette tâche, `direct` à la place du `developer` partout, surveillance et données de test comprises (`suivi.sh tâche T-nnn développement "direct"`) : `verifier-tache.sh`, `reviewer`, 2 corrections au plus, `commit-tache.sh`, blocage. `direct` lance lui-même `test-tache.sh`. Ensuite l'étape 3 : suite complète et lint.

**Agent coupé** (surveillance ou tours épuisés) : tâche écrite (`etat.sh` la donne en `PROCHAINE:`) : `bash <scripts>/compteur.sh T-nnn relances +1` comme dans `build`, puis `direct` neuf avec `Cibles: T-nnn` et `Note: reprise après blocage`. Aucune tâche écrite : une seule relance, sans `compteur.sh`, avec `Cibles: rien` et `Note: reprise après blocage`, suivi du texte exact du ticket ; second blocage : arrête-toi et dis à l'humain ce qui bloque.

**Relecture sur cette voie** : `Note:` du `reviewer` = la mention « voie directe » et le texte exact du ticket, avec les lignes « ÉCART: » s'il y en a ; pour un bug, aussi la ligne « ROUGE: » du rapport de `direct` (ou dis qu'elle manque). Hors bug, ne dis pas qu'elle manque.

**Sans relecture** : après `verifier-tache.sh` (qui indexe le diff), lis `git diff --cached --name-only --no-renames`. Si tous les fichiers sont des `.md` ou des images (`.png`, `.jpg`, `.jpeg`, `.gif`, `.svg`, `.webp`, `.ico`), hors `factory/plugin/`, n'appelle pas le `reviewer` : passe au commit. Les contrôles par script et la suite complète restent. Un fichier de `factory/plugin/`, même `.md`, ou un seul fichier d'un autre type : relecture. Refais ce contrôle après chaque correction ; il vaut aussi pour la correction d'une régression (après `git add -A`).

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

Avant ces questions, donne à l'humain la liste des fichiers rendus (HTML et PNG) à ouvrir : il approuve ce qu'il a vu, et un `preview` ne montre pas d'image. Proposition avec `Évolution légère: oui` : aucune page n'a été rendue ; dis-le, cite les maquettes existantes données dans les `Après:`, et pose les mêmes questions. Proposition avec `Évolution réduite: oui` : avec la liste des fichiers, dis quels états n'ont pas d'image et donne leurs textes (`États sans image:`), puis pose les mêmes questions : l'approbation reste obligatoire.

Tout approuvé : `Validation humaine: approuvée (<date>)` dans la proposition. Un ajustement : reprends le même designer avec `SendMessage` (si la reprise échoue : agent neuf, `Mode: évolution`, `Cibles:` = les REQ, `Note: Retours design: …`), `Retours design:` puis les mots de l'humain, une ligne par retour ; puis soumets de nouveau la proposition, jusqu'à l'approbation. **Ne valide jamais à sa place.**

## 2. Boucle
Identique à `factory:build`, étape 4, sur les tâches `à-faire`.

## 3. Valider
D'abord la version : `bash <scripts>/version.sh aligner` écrit dans les manifestes la version qui sera livrée (dernier tag + `Bump à livrer:`, le plus fort des évolutions non livrées) et commite `chore(version)` ; une évolution suivante la réécrit si son bump est plus fort. C'est la seule écriture de la version : la release ne fera que la vérifier. Puis suite complète et lint verts, une seule fois pour toute l'évolution : `bash <scripts>/suite.sh`, mêmes règles de **limite de temps** et de **durée** que `factory:build`, étape 5. Une régression ne reste jamais sur la branche. Rouge : `developer` (voie directe : `direct`, `Cibles: rien`), `Note: régression : <tests en échec> ; corrige la cause racine, ou donne le commit fautif (Commit fautif: <hash>) si tu n'y arrives pas`, puis `reviewer`, `Note: régression : <tests en échec>` (voie directe : ajoute ce que demande « Relecture sur cette voie » ; pas de tâche, donc pas de `verifier-tache.sh`), et `bash <scripts>/commit-tache.sh - fix "régression : <sujet>"`, puis relance la suite une fois. Toujours rouge, ou rapport `BLOQUÉ:` : `git stash -u` s'il reste du travail non commité, `git revert --no-edit` du commit fautif, sa tâche → `bloquée` (`bash <scripts>/bloquer-tache.sh T-nnn "régression : <tests>"`, arbre déjà propre), puis relance la suite une fois. Pas de commit fautif identifié, ou toujours rouge : signale-le à l'humain, sans rien annuler de plus. **Ne tague pas et ne pousse pas** : c'est le rôle d'un ticket « livraison », créé par l'humain.

**Échecs anciens** : si `.kabiri/factory/suite-avant.log` existe (seulement pour un projet pris en charge, `Origine: code existant`), compare d'abord les échecs, lint compris, à ce journal. Un échec qui y figure est ancien : pas de passe de régression, pas de `git revert`. Les autres suivent les règles ci-dessus, mais un commit n'est annulé que si le rapport du developer prouve, par son diff, qu'il cause l'échec ; dans le doute, rien n'est annulé. S'il ne reste que des échecs anciens : ne relance rien, dis-le dans le rapport avec leurs noms, et que la livraison attend une suite verte.

## 4. Rapport à l'utilisateur
La voie suivie et sa raison, en une ligne. Puis une ligne par proposition : faite (commitée), bloquée (pourquoi) ou écartée (pourquoi, avec l'interprétation retenue si elle était ambiguë). Agents arrêtés par la surveillance et limite de données autorisée, s'il y en a. Puis la version qui sera livrée (`bash <scripts>/release.sh --simuler`, qui doit être celle des manifestes : sinon `MANIFESTES À ALIGNER`, signale-le), les tests (chiffres réels), la durée de la suite complète et son évolution (`DURÉES:`, `EN HAUSSE:`), avec un renvoi à la page de suivi pour choisir les tests à optimiser s'il y en a en hausse. Enfin la suite, depuis le Kanban de la page : un ticket « revue » pour une revue de projet, « livraison » pour taguer et pousser.

Interdits : toucher au code avant que la spec reflète la proposition ; en cycle complet, planifier une interface, une maquette ou un changement du design system que l'humain n'a pas approuvés ; corriger un bug sans test qui le reproduit ; élargir le périmètre ; assouplir un test ; fixer la stack sans l'humain ; dépasser la limite de données de test sans son accord ; taguer ou pousser.
