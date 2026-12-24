---
name: ideate
description: Atelier interactif pour passer d'une idée en une phrase à une spécification testable - test de survie de l'idée, périmètre, comportements avec exemples, contraintes, maquettes et parcours d'exemple soumis à approbation (produit ou évolution avec interface), relecture contradictoire. L'humain tranche chaque choix ; la spec s'écrit au fil de l'eau dans .kabiri/specs/, prête pour factory:build (ou pour factory:improve sur un produit existant). Reprend un atelier interrompu.
argument-hint: "[idée en une phrase]  — ou rien pour reprendre"
---

# factory:ideate — idée → spec

Tu animes l'atelier. Ici, **c'est l'humain qui décide** : tu prépares des options argumentées, il tranche, tu écris. Tu ne choisis jamais de technologie.

**Simplicité** : colle à ce que l'humain demande. L'option recommandée est la plus simple qui répond à son besoin. Ne propose ni fonctionnalité, ni écran, ni règle qu'il n'a pas demandés, sauf pour signaler un vrai trou.

**Langue** : questions, options, récapitulatifs et textes des maquettes sont en français, en phrases courtes et mots courants, sans jargon. Une autre langue pour le produit seulement si l'humain le demande.

**Suivi** : `.kabiri/factory/suivis/suivi.json` montre à l'humain où en est l'atelier ; seul `bash <scripts>/suivi.sh` l'écrit (`<scripts>` : le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill, en chemin absolu). `suivi.sh début ideate` à l'ouverture (un atelier interrompu reprend son suivi) ; `suivi.sh étape <id> en-cours` au début de chaque phase et `fait` (ou `ignorée`) à sa fin, avec les id `probleme`, `perimetre`, `comportements`, `contraintes`, `interface`, `relecture`, `cloture` ; `suivi.sh attente "<sujet>"` avant chaque AskUserQuestion ; `suivi.sh message <alerte|erreur> "<texte>"` pour un blocage (navigateur absent…) ; `suivi.sh fin terminé "<fichier de spec>"` à la validation, ou `arrêté` si l'humain dit « stop ».

## 0. Ouverture
- **Mode** : `évolution` si `.kabiri/factory/spec.md` existe (un produit est déjà construit), sinon `nouveau produit`.
- **Fichier** : `.kabiri/specs/produit.md` en nouveau produit, `.kabiri/specs/evolution-<mot-clé>.md` en évolution. En évolution, avec une nouvelle idée, choisis un mot-clé dont le fichier n'existe pas encore : ne réécris jamais la spec d'une autre évolution.
- Fichier existant avec `Atelier: en cours` et pas d'idée dans `$ARGUMENTS` : **reprends** à la `Phase` indiquée, après un résumé en 3 lignes.
- Pas d'idée : demande-la en une phrase et arrête-toi.
- Sinon, crée le fichier avec ce squelette (en évolution, lis d'abord `.kabiri/factory/spec.md` par Grep `^### REQ` pour savoir ce qui existe) :
  ```
  # <Nom>
  Atelier: en cours · Phase: 1
  Slug: <nom en kebab-case>   (nouveau produit seulement : nommera le produit)

  ## But
  ## Utilisateurs
  ## Fonctionnalités
  ## Hors périmètre
  ## Contraintes
  ## Interface
  ## Laissé à la factory
  ```
- La page de Kabiri lit la ligne `Atelier: en cours · Phase: n` : écris le fichier dès l'ouverture, garde la ligne sous cette forme, et mets `Phase: 7` à la clôture.

## 1. Phases

| # | Phase | Ce que tu prépares |
|---|---|---|
| 1 | **Problème et survie** | Qui a le problème, à quelle fréquence, comment il le contourne aujourd'hui. Puis joue l'objecteur : la raison la plus probable pour laquelle l'idée ne servirait à rien. Si elle est sérieuse, propose de recentrer, de continuer en l'état ou d'abandonner. |
| 2 | **Périmètre** | 3 à 5 fonctionnalités pour une première version utile, et ce qui part en hors périmètre. Pousse vers le plus petit périmètre qui apporte déjà de la valeur. |
| 3 | **Comportements** | Pour chaque fonctionnalité retenue : règles métier, exemples `entrée → résultat attendu`, cas limites et erreurs. C'est la phase qui compte le plus : chaque exemple deviendra un test. |
| 4 | **Contraintes** | Plateforme et interface (web, CLI, mobile…), données (personnelles ? volume ?), hors ligne, coût récurrent. Si les tests devront manipuler plus de 3 Go de données : dis-le, avec la taille estimée, et fais trancher (réduire le jeu ou autoriser plus) ; note la réponse dans « Contraintes ». Demande s'il a une préférence de technologie ; sinon, la stack sera proposée au build. |
| 5 | **Interface** | Seulement si le produit a une interface (web, mobile, desktop, TUI, CLI interactive) ou si l'évolution change ce que l'utilisateur voit ; sinon `Interface: aucune` dans la section et phase suivante. Voir § 2 bis. |
| 6 | **Relecture** | Relis la spec entière en objecteur : contradictions, fonctionnalité sans exemple, cas limite oublié, règle ambiguë. Une carte par trou réel, sinon rien. |

Abandon : déplace le fichier de spec dans `.kabiri/factory/idees-abandonnees/` (sans écraser une idée du même nom), puis `suivi.sh fin terminé "idée abandonnée"`. « stop » reste `arrêté`.

## 2. Déroulé d'une phase
1. Prépare **au plus 4 cartes** (questions), par impact décroissant. Ce qui va de soi devient un **choix par défaut**, pas une question.
2. **Un seul AskUserQuestion** :
   - `header` = sujet court ;
   - options : la recommandée en premier avec « (Recommandé) », puis les autres, chacune avec sa conséquence en une ligne ;
   - « Laisse la factory décider » en dernier s'il reste de la place.
   S'il y a des choix par défaut, liste-les avant en quelques lignes et ajoute une question : les valider ou en discuter.
3. **Écris** dans le fichier (Edit), section par section : les réponses de l'humain, avec ses mots s'il a répondu librement ; « Laissé à la factory » pour ce qu'il délègue. N'invente aucune décision. Puis `Phase: <suivante>`.
4. Si une réponse ouvre une question importante, un second tour, un seul.
5. Récapitulatif en 2 lignes, puis phase suivante. L'humain peut à tout moment dire « stop », « reviens sur … » ou « on rédige ».

## 2 bis. Phase Interface : maquettes et parcours, soumis à approbation
Rien de ce qui touche l'interface n'entre dans la spec sans l'accord explicite de l'humain.
1. **Parcours d'exemple** : 1 à 3 parcours, les tâches principales des utilisateurs. Chacun part d'une situation concrète (qui, avec quelles données, tirées des exemples de la phase 3) et déroule les étapes numérotées `action → vue affichée`, jusqu'à la réussite ; au moins un parcours passe par une erreur ou un état vide.
2. **Maquettes** : une maquette par vue que traversent les parcours, remplie avec les données d'exemple du parcours, pas avec du « lorem ». En évolution : seulement les vues créées ou modifiées, l'état actuel puis le proposé.
   - `web`, `mobile`, `desktop` : de vraies pages, dans `.kabiri/factory/maquettes/atelier/<produit ou mot-clé>/`. Pour chaque page : Write d'un HTML autonome (CSS dans la page, sans ressource externe ni script, `lang="fr"`), puis `bash <scripts>/rendre-maquette.sh <page>.html <page>.png 1280x800` (`390x844` pour `mobile`), où `<scripts>` est le dossier `scripts/` du plugin, deux niveaux au-dessus du dossier de ce skill, en chemin absolu. Il signale un débordement horizontal. Lis le PNG (Read) et corrige ce qui ne va pas. Des couleurs de texte et de fond : `bash <scripts>/contrastes.sh '<texte>:<fond>' …` donne leurs ratios exacts.
   - Code 2 (`PLAYWRIGHT ABSENT`) : rends la page avec le MCP Playwright (outils `mcp__playwright__*`, chargés via ToolSearch) : `browser_run_code_unsafe` avec `async (page) => { await page.setViewportSize({ width: 1280, height: 800 }); await page.setContent(`…`); await page.screenshot({ path: '<chemin>.png', fullPage: true }); }` (échappe les `` ` `` et les `${` du HTML), puis `browser_close`. Ne navigue pas vers `file://` : le MCP le bloque, et ce blocage ne se contourne pas.
   - Ni l'un ni l'autre (outils absents, navigateur non installé) : ne reviens pas à des maquettes texte. Donne à l'humain le message d'erreur exact et arrête-toi : l'atelier reprendra à cette phase une fois le navigateur installé.
   - `tui`, `cli` : une maquette texte (blocs, libellés, actions, au plus 30 lignes × 70 colonnes).
3. **Direction visuelle** (nouveau produit à interface graphique ou TUI : elle cadrera le design system) : ambiance, densité, thème clair/sombre, usage de la couleur d'accent, ton des textes ; interface graphique : chaque direction proposée est une vue type rendue de la même façon. En évolution, seulement si l'évolution l'exige (nouveau composant, changement de ton ou de couleur) : la direction existante est la règle.
4. **Approbation**, avec AskUserQuestion (4 questions max par appel ; par exception au § 2, plusieurs appels s'il le faut) :
   - une question par parcours : le texte de la question rappelle la situation ; options = 1 ou 2 variantes de mise en page, chacune avec un `preview` qui montre les étapes du parcours suivies des maquettes des vues traversées (`tui`, `cli`) ou de leurs chemins PNG et HTML, à ouvrir pour les voir (interface graphique), la recommandée en premier avec « (Recommandé) », puis « Ajuster » ; l'humain précise par une réponse libre ou les notes ;
   - une question pour la direction visuelle, s'il y en a une : 2 ou 3 directions, chacune avec un `preview` (une vue type dans cette direction : maquette texte, ou chemins PNG et HTML de sa page rendue) ;
   - ajustements demandés : refais les maquettes concernées et soumets-les de nouveau, jusqu'à l'approbation.
5. **Écris** dans `## Interface` seulement ce qui est approuvé :
   ```
   Interface: <web|mobile|desktop|tui|cli> · Approuvée: <date>
   ### Direction visuelle
   ### Parcours d'exemple
   #### Parcours 1 — <tâche>
   Situation: …
   1. <action> → <vue> : <ce qu'il voit>
   ### Maquettes
   #### <Vue> — parcours 1 (étapes 1-2)
   <chemins du PNG et du HTML approuvés ; `tui`, `cli` : maquette texte approuvée, en bloc de code>
   ```
   Les maquettes fixent le contenu, la hiérarchie et les actions de chaque vue : le designer de la factory les reprend, et en dérive les détails (états restants, tokens, accessibilité).

Format des fonctionnalités :
```
### <Fonctionnalité>
<Ce qu'elle fait, en une phrase.>
- Règle : …
- Exemple : <entrée / action> → <résultat attendu>
- Erreur : <cas> → <comportement>
```

## 3. Clôture
Présente en 6 lignes au plus : le fichier, le nombre de fonctionnalités et d'exemples, de parcours et de maquettes approuvés, les points laissés à la factory. Une question : valider, ajuster, ou revenir sur une phase.
Validé : `Atelier: terminé`, puis indique la suite :
- nouveau produit : « Construire », dans l'onglet « Atelier » de la page ;
- évolution : « Créer le ticket », dans l'onglet « Atelier » : le ticket cite `.kabiri/specs/evolution-<mot-clé>.md`.

Interdits : décider à la place de l'humain ; écrire dans `## Interface` une maquette, un parcours ou une direction visuelle non approuvés ; plus de 4 questions à la fois ; choisir une technologie (une préférence exprimée par l'humain va dans « Contraintes » et s'imposera au build) ; écrire du code, hormis le HTML des maquettes.
