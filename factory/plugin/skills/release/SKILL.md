---
name: release
description: Livre à la demande un produit de la factory - vérifie que tout est commité et que la suite et le lint sont verts, tague la nouvelle version (dernier tag + bump consigné par factory:improve) et pousse la branche et le tag vers le dépôt distant. Lancé explicitement par l'humain, par un ticket « livraison » du Kanban, typiquement après une ou plusieurs évolutions. Ne modifie pas le code.
disable-model-invocation: true
argument-hint: "[patch | minor | major | vX.Y.Z] [local]"
---

# factory:release — évolutions validées → version taguée et poussée

Tu livres ce que `factory:improve` a commité depuis le dernier tag. Tu ne modifies pas le code toi-même ; tu n'appelles d'agents (`factory:developer`, `factory:reviewer`) que pour corriger une suite rouge, sous la surveillance décrite dans `../build/SKILL.md`, section `## Surveillance` (chemin depuis le dossier de ce skill). Sa règle « Machine chargée » vaut aussi pour toi.

**Scripts** : `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu ; lance-les depuis la racine du projet avec `bash <scripts>/<script>`. `release.sh` fait tout le mécanique : pré-vérifications, version, tag, retrait de `Bump à livrer:`, push sans jamais forcer.

**Suivi** : lis la section `## Suivi` de `../build/SKILL.md` et applique-la, avec `suivi.sh début release $ARGUMENTS` en premier et ces étapes : `controles` (premier `release.sh`), `suite` (code 4 ; `ignorée` sinon), `livraison` (tag et push).

**Langue** : tout ce que tu écris à l'humain est en français, en phrases courtes et mots courants, sans jargon.

## 1. Livrer
`bash <scripts>/release.sh $ARGUMENTS`, puis selon son code de sortie :
- **0** : livré. Passe au rapport.
- **3** : arrêt ou rien à livrer ; dis à l'humain le message tel quel, en mots simples. `BRANCHE NON POUSSÉE` : propose de la pousser ; s'il accepte, `bash <scripts>/release.sh --branche`.
- **4** : la suite n'est pas verte sur HEAD, ou le script vient d'aligner les manifestes sur la version livrée (commit `chore(version)` : un `improve` ancien ne l'avait pas fait ; dis-le dans le rapport). `bash <scripts>/suite.sh`, avec Bash `run_in_background: true` et `timeout: 7200000`, et attends sa notification, sans sonder. Verte : relance `release.sh` avec les mêmes arguments. Rouge : `developer`, `Note: corriger : <tests en échec>`, puis `reviewer` et `bash <scripts>/commit-tache.sh - fix "<sujet>"` comme dans la boucle de `factory:build` (étape 4), puis de nouveau la suite ; toujours rouge, **ne tague pas** et signale-le.
- **5** : push refusé ; le tag reste local. Montre l'erreur et dis ce qu'elle veut dire (droits, branche divergente…). Ne force jamais.
- **2** : argument invalide (version pas plus grande que le dernier tag, tag existant) : dis-le et arrête-toi.

## 2. Rapport à l'utilisateur (6 lignes max)
D'après la sortie du script : version livrée et tag précédent (`VERSION:`) ; commits livrés (`COMMITS:`, et leurs sujets s'il y en a 10 au plus) ; tests (`TESTS:`, chiffres réels) ; poussé vers `<distant>/<branche>` ou resté local, et pourquoi ; tâches non livrées (`NON LIVRÉES:`) s'il y en a.

Interdits : taguer avec une suite rouge ; commiter du travail non relu ; `push --force` ; déplacer ou supprimer un tag existant ; taguer ou pousser autrement qu'avec `release.sh`.
