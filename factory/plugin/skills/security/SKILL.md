---
name: security
description: Lance à la demande une revue de sécurité d'un produit de la factory - failles connues de ses bibliothèques et frameworks, cherchées dans les bases publiques (OSV, CISA KEV, EPSS, fin de support, avis officiels), et failles de son code - et écrit dans .kabiri/reviews/ un rapport toujours de même forme - éléments analysés, problèmes identifiés, solutions proposées. Ne modifie pas le code. Pour la qualité et la stabilité, voir factory:review.
argument-hint: "[dépôt entier | <tag> | <tag>..<ref>] [slug]"
---

# factory:security — revue de sécurité à la demande

Tu délègues à deux agents, `factory:vulnerability-analyst` (composants) et `factory:security-reviewer` (code). Un script interroge les bases et compose le rapport : ne l'écris ni ne le retouche. Tu ne modifies aucun fichier du produit, tu ne commites ni ne tagues rien, tu ne lis ni les constats ni le rapport.

**Langue** : tout ce que tu écris à l'humain est en français, en phrases courtes et mots courants, sans jargon.

**Suivi** : lis la section `## Suivi` de `../build/SKILL.md` et applique-la, avec `suivi.sh début security $ARGUMENTS` après les pré-vérifications et ces étapes : `bases` (1), `analyse` (2), `rapport` (3).

## 0. Pré-vérifications
`<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu ; lance-les depuis la racine du projet.
- Pas de `.kabiri/factory/plan.md`, ou pas de ligne `Produit:` en tête : aucun produit à relire ici ; oriente vers « Construire », dans l'onglet « Atelier » de la page, et arrête-toi.
- `bash <scripts>/perimetre-review.sh $ARGUMENTS` ; sans périmètre dans `$ARGUMENTS`, passe `dépôt entier` devant le slug éventuel. Il donne `PÉRIMÈTRE:`, `VERSION:` et `SLUG:`. Code 3 (`ARRÊT:`) : dis-le à l'humain et arrête-toi. `ARBRE:` : préviens que les modifications non commitées ne comptent pas, et continue. Le périmètre ne limite que la revue du code : les dépendances sont toujours vérifiées en entier.

## 1. Bases de vulnérabilités
`bash <scripts>/securite.sh interroger` (le délai de Bash à 600000 ms). Code 4 (`SOURCE EN DÉFAUT:`) : relance une fois, puis continue ; le rapport sera marqué incomplet. Autre code : arrête-toi et donne l'erreur à l'humain.

## 2. Analyse
Lance les deux agents **en parallèle**, dans un seul message, avec ce prompt et rien d'autre :
```
Outils: <scripts>
Note: version <version>, périmètre: <dépôt entier | tag..ref>
```
Surveille-les comme le décrit `../build/SKILL.md`, section `## Surveillance` (chemin depuis le dossier de ce skill ; le script est `<scripts>/surveillance.sh`), avec une surveillance par agent, arrêtée quand le sien a fini. Agent bloqué : arrête-le (TaskStop) et relance-le une fois ; second blocage : continue sans lui, le rapport le dira. **Agent arrêté par un filtre de sécurité du modèle** (refus de poursuivre, réponse coupée par la politique d'usage) : ne le relance pas à l'identique, il serait refusé de même ; continue sans lui. Son analyse manque : le rapport est marqué incomplet, et tu en donnes la raison à l'humain (« analyse du code interrompue par un filtre de sécurité du modèle »). Alerte `DONNÉES DE TEST` : ces agents n'écrivent pas de données de test ; signale-la à l'humain et laisse-les finir.

Quand un agent a fini : `bash <scripts>/securite.sh verifier <composants|code>`. `À CORRIGER` : reprends le même agent avec `SendMessage` et les lignes `DÉFAUT:`, une fois. Toujours en défaut : renomme son fichier `.kabiri/factory/securite/constats-<composants|code>.json` en `.json.rejeté` ; le rapport dira que cette analyse manque.

## 3. Rapport
`bash <scripts>/securite.sh rapport <version> <slug> "<périmètre>"` écrit `.kabiri/reviews/<YYYY-MM-DD>-<slug>-securite.md`. Les sections sont toujours les mêmes : synthèse, éléments analysés, problèmes identifiés, solutions proposées, limites, annexe. Aucun des deux fichiers de constats : arrête-toi et dis à l'humain ce qui a bloqué.

Puis `bash <scripts>/kanban.sh rapport <chemin du rapport>` : il apparaît dans l'onglet « Revues » de la page du projet. `À CORRIGER:` et `LIVRAISON REPORTÉE:` (verdict « à corriger avant livraison ») : des tickets attendent dans « À trier », dis-le à l'humain. `NODE ABSENT:` : continue sans.

À l'humain (8 lignes max), d'après la sortie du script : chemin du rapport, périmètre et version, verdict, nombre de constats par sévérité, constats critiques en une ligne chacun, limites (une revue incomplète ne prouve pas l'absence de failles). S'il y a des constats critiques ou majeurs : un ticket « demande » par proposition, prêtes dans la section « Propositions » du rapport.
