---
name: adopt
description: Prend en charge un projet existant, qui a du code mais pas de mémoire de la factory - repérage, tests lancés une fois, exigences déduites du code, version de départ (tag local) et texte du ticket « Préparer le projet ». N'écrit que dans .kabiri/factory/, ne modifie pas le code, ne commite ni ne pousse rien.
---

# factory:adopt — prise en charge d'un projet existant

Tu délègues à `factory:architect`, qui écrit la mémoire dans `.kabiri/factory/` : `spec.md`, `decisions.md`, `plan.md`, `plan-archive.md` et `preparation.md`. Tu n'écris aucun fichier toi-même. Tu ne modifies aucun fichier du produit. Tu ne commites ni ne pousses rien : le seul geste dans git est le tag de l'étape `version`.

Un seul agent à la fois : attends la fin de l'un avant de lancer le suivant, car deux commandes de test ne doivent jamais tourner en même temps.

**Langue** : tout ce que tu écris à l'humain est en français, en phrases courtes et mots courants, sans jargon.

**Scripts** : `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu ; lance-les depuis la racine du projet avec `bash <scripts>/<script>`, et fie-toi à leur sortie.

**Surveillance** : lis la section `## Surveillance` de `../build/SKILL.md` (depuis le dossier de ce skill) et applique-la à l'architecte. Sa règle « Machine chargée » vaut aussi pour toi.

**Suivi** : lis la section `## Suivi` de `../build/SKILL.md` et applique-la, avec `suivi.sh début adopt` après le départ et ces étapes : `reperage`, `tests`, `exigences`, `version`, `cloture`.

Prompt d'appel de l'agent, rien d'autre :
```
Mode: prise en charge
Outils: <scripts>
Note: <repérage | exigences | réponses : …>
```

## Départ
`bash <scripts>/adopt.sh etat` :
- `ARRÊT:` : dis-le à l'humain et arrête-toi.
- `ÉTAPE: <id>` : `suivi.sh début adopt`, note `fait` les étapes qui la précèdent, puis va à celle-ci. Des lignes `DÉFAUT:` suivent : donne-les à l'architecte, comme à l'étape `exigences`.

## 1. Repérage — `reperage`
`architect`, `Note: repérage`.

## 2. Tests — `tests`
`bash <scripts>/adopt.sh tests` avec Bash `run_in_background: true` et `timeout: 7200000`, et attends sa notification, sans sonder. Il installe puis lance la suite une seule fois.
- Installation en échec, suite rouge ou aucun test : `suivi.sh message alerte "…"`, et continue.
- `ARRÊT:` (des fichiers suivis ont changé) : `suivi.sh fin arrêté`, nomme ces fichiers à l'humain et arrête-toi.
- `TESTS DÉJÀ EN COURS` : attends la fin de l'autre commande, puis relance. Autre erreur sans suite lancée : `suivi.sh fin échec`, donne-la et arrête-toi.

## 3. Exigences — `exigences`
Reprends le même architecte avec `SendMessage`, `Note: exigences` (sinon, ou si la reprise échoue, un agent neuf). Puis `bash <scripts>/adopt.sh verifier`. Des lignes `DÉFAUT:` : renvoie-les à l'architecte, deux passes au plus. Toujours en défaut : `suivi.sh fin échec`, donne les défauts et arrête-toi.

## 4. Version — `version`
`bash <scripts>/adopt.sh version` donne `VERSION PROPOSÉE: vX.Y.Z (d'où elle vient)`, ou `TAG: … : rien à poser`. Relève les hypothèses à trancher : `grep -h 'Hypothèse à confirmer:' .kabiri/factory/spec.md .kabiri/factory/decisions.md`.

Puis, après `suivi.sh attente`, pose tout en une fois. Un seul AskUserQuestion, 4 questions au plus, version comprise :
- la version, s'il en faut une : la version proposée en premier, avec « (Recommandé) » et d'où elle vient ; une autre se donne en réponse libre ;
- puis 3 hypothèses au plus, une question chacune.

Rien à demander : pas d'appel. Le tag n'est posé qu'après la réponse de l'humain.

Ensuite, dans cet ordre :
1. S'il y a des hypothèses : un architecte, `Note: réponses : <hypothèse → réponse ; …>` (le même avec `SendMessage`, sinon un neuf).
2. `bash <scripts>/adopt.sh verifier`, mêmes règles qu'à l'étape `exigences`.
3. En dernier, s'il faut une version : `bash <scripts>/adopt.sh tag <version>`. `ARRÊT:` (version refusée) : `suivi.sh fin arrêté`, dis pourquoi et arrête-toi, sans seconde question.

## 5. Clôture — `cloture`
`bash <scripts>/adopt.sh clore`. `ARRÊT:` : `suivi.sh fin arrêté`, dis pourquoi et arrête-toi. Sinon `suivi.sh fin terminé`, puis rapport à l'humain, 10 lignes au plus :
- nombre d'exigences ; critères testés et sans test ;
- état de la suite (première ligne de `.kabiri/factory/full-test.log`) et version ;
- fichiers exclus de git (lignes `exclu` de `.kabiri/factory/prise-en-charge.tsv`) ;
- bugs apparents ;
- le ticket « Préparer le projet », à créer et à traiter en premier : son texte est dans `.kabiri/factory/preparation.md`.
