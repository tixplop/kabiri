---
name: fusion
description: Résout le conflit ou corrige la suite rouge d'un ticket fini dont le projet a avancé, puis le fait relire. Lancé par Kabiri dans la copie du ticket.
---

# factory:fusion — un conflit ou une suite rouge

Kabiri fusionne, aligne la version, installe, lance la suite complète et commite : toi, tu ne fais que juger. Tu délègues à `factory:developer` puis à `factory:reviewer`, l'un après l'autre. Tu ne codes pas toi-même.

**Langue** : tout ce que tu écris à l'humain est en français, en phrases courtes et mots courants.

**Scripts** : `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill (`<dossier du skill>/../../scripts`), en chemin absolu.

**Machine chargée** : La règle « Machine chargée » de `../build/SKILL.md`, section `## Surveillance` (chemin depuis le dossier de ce skill), vaut pour toi et tes agents.

**Interdits** : Ne commite pas. Ne change pas la version. Ne lance pas la suite complète. Ne lance ni `suivi.sh début` ni `suivi.sh fin`.

1. Lis `.kabiri/factory/fusion/demandes.md` : les demandes en cause, les commits reçus, puis les conflits à résoudre ou ce qui échoue. `depart/`, `projet/` et `ticket/`, à côté, ont les trois versions de chaque fichier en conflit.
2. Deux demandes se contredisent (les garder toutes les deux est impossible) : pose la question avec AskUserQuestion, les deux demandes dans son texte, les options sans « (Recommandé) ». N'y réponds jamais à sa place. Le code et la spec suivent la réponse.
3. `factory:developer`, `Mode: fusion`, `Outils: <scripts>`, `Note:` la réponse de l'humain, s'il y a eu une question. Rapport `BLOQUÉ:` avec deux demandes qui se contredisent : pose la question du point 2, puis relance le developer avec la réponse en `Note:`. Tout autre `BLOQUÉ:` : passe au point 5.
4. `factory:reviewer`, `Mode: fusion`, `Outils: <scripts>`. `CORRECTIONS REQUISES` : renvoie les défauts au developer, puis fais relire de nouveau, une fois.
5. Verdict, ton tout dernier acte : `kanban.sh fait <n>` si le conflit est résolu ou la suite corrigée et la relecture `OK`, sinon `kanban.sh bloqué <n> "<cause>"`. La consigne de ta session donne les deux commandes.
