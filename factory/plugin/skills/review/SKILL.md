---
name: review
description: Lance à la demande une revue de projet d'un produit de la factory - qualité, stabilité, sécurité - et écrit le rapport par sévérité dans .kabiri/reviews/. Périmètre au choix (dépôt entier, depuis un tag) ; par défaut, ce qui n'est pas encore livré, ou tout le dépôt si rien n'a changé depuis le dernier tag. Ne modifie pas le code, ne tague pas.
argument-hint: "[dépôt entier | <tag> | <tag>..<ref>] [slug]"
---

# factory:review — revue de projet à la demande

Tu délègues à l'agent `factory:release-reviewer`. Tu ne modifies aucun fichier (hors suivi), tu ne commites ni ne tagues rien, tu ne lis pas le rapport : tu te fies au retour de l'agent.

**Langue** : tout ce que tu écris à l'humain est en français, en phrases courtes et mots courants, sans jargon.

**Suivi** : lis la section `## Suivi` de `../build/SKILL.md` et applique-la, avec `suivi.sh début review $ARGUMENTS` après les pré-vérifications et ces étapes : `perimetre` (1), `revue` (2), `rapport` (3). C'est le seul fichier que tu fais écrire.

## 0. Pré-vérifications
`<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu ; lance-les depuis la racine du projet avec `bash <scripts>/<script>`.
- Pas de `.kabiri/factory/plan.md`, ou pas de ligne `Produit:` en tête : aucun produit à relire ici ; oriente vers « Construire », dans l'onglet « Atelier » de la page, et arrête-toi. Le code du produit est à la racine du projet.

## 1. Périmètre, version, slug
`bash <scripts>/perimetre-review.sh $ARGUMENTS` (`$ARGUMENTS` : un périmètre, `dépôt entier`, `<tag>` ou `<tag>..<ref>`, puis un slug éventuel). Il donne `PÉRIMÈTRE:`, `VERSION:` (un tag exact = version livrée ; `vX.Y.Z-n-g<hash>` = non livrée) et `SLUG:`. Code 3 (`ARRÊT:` : dépôt absent ou sans commit, tag ou ref inconnus, avec la liste des tags) : dis-le à l'humain et arrête-toi. `ARBRE:` : préviens que les modifications non commitées ne seront pas relues, et continue.

## 2. Revue
`release-reviewer`, avec ce prompt et rien d'autre :
```
Outils: <scripts>
Note: version <version>, slug <slug>, périmètre: <dépôt entier | tag..ref>
```
Surveille-le comme le décrit `../build/SKILL.md`, section `## Surveillance` (chemin depuis le dossier de ce skill ; le script est `<scripts>/surveillance.sh`), sauf pour les alertes : arrête l'agent (TaskStop), relance-le une fois s'il est bloqué, puis arrête-toi et dis à l'humain ce qui bloque. Sur `DONNÉES DE TEST`, ne le relance pas : `rm -rf .test-data`, et dis-le à l'humain. Sa règle « Machine chargée » vaut aussi pour toi.

## 3. Rapport à l'utilisateur (6 lignes max)
D'abord, `bash <scripts>/kanban.sh rapport <chemin du rapport>` : il apparaît dans l'onglet « Revues » de la page du projet. `À CORRIGER:` et `LIVRAISON REPORTÉE:` (verdict « à corriger avant livraison ») : des tickets attendent dans « À trier », dis-le à l'humain. `ERREUR:` forme inattendue : reprends l'agent une fois avec ce message (`SendMessage`), pour qu'il remette le rapport au format, puis relance la commande.

Chemin du rapport, périmètre et version relus, verdict, nombre de constats par sévérité, constats critiques en une ligne chacun. S'il y a des constats critiques ou majeurs : un ticket « demande » par proposition, prêtes dans la section « Propositions » du rapport ; sinon, si la version n'est pas livrée : un ticket « livraison ».
