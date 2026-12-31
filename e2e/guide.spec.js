// V-011 — le guide, ouvert par le bouton « ? » de l'en-tête.
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, lancerKabiri } from './aides.js';

const ONGLETS = [
  'Atelier',
  'Discussion',
  'Kanban',
  'Revues',
  'Statistiques',
  'Versions',
  'Analyse',
  'Développement',
  'Durée des tests',
  'Configuration',
];
const TITRES = [
  '1. Préparer un projet et le construire',
  '2. Demander un changement avec un ticket',
  '3. Répondre à une question ou à une autorisation',
  '4. Reprendre après une pause',
  '5. Suivre le travail',
];
// Ce que chaque partie explique, dans l'ordre des titres.
const EXPLIQUE = [
  [/« Atelier »/, /« Construire »/],
  [/« Nouveau ticket »/, /« Mettre dans Prêt »/],
  [/« Envoyer la réponse »/, /« Autoriser » ou « Refuser »/],
  [/se met en pause/, /« Continuer »/],
  [/Revues\./, /Statistiques\./, /Versions\./, /Analyse\./, /Développement\./, /Durée des tests\./],
];
// La fin de la partie 1 : un projet qui a déjà du code, texte de `maquettes/V-011-v3.html`.
const EXISTANT = [
  'Un projet qui a déjà du code. Lance Kabiri dans son dossier. Il faut un dépôt git avec au moins un commit. « Atelier » propose alors « Prendre en charge ce projet ? ». Commite tes fichiers, puis clique sur « Prendre en charge ».',
  "Kabiri lit le code, lance l'installation et les tests, puis note ce que le projet fait déjà. Il ne modifie pas tes fichiers. Si la prise en charge s'interrompt, « Atelier » dit pourquoi : clique sur « Reprendre la prise en charge ».",
  "À la fin, le ticket « Préparer le projet » t'attend dans « À trier ». Mets-le dans « Prêt » en premier : il prépare le projet pour les tickets suivants.",
];
// Le début de la partie 2 : quand choisir chacun des trois, texte de `maquettes/V-011-v4.html`.
const FACONS = [
  'Pour changer un produit déjà livré, tu as trois façons de commencer.',
  "Discussion. Pour une décision qui donne plusieurs tickets. L'agent te conseille, puis te propose les tickets. Tu les relis avant de les créer.",
  'Atelier. Pour une évolution à spécifier en détail. Kabiri te pose des questions, puis prépare un ticket complet.',
  'Nouveau ticket. Pour une demande simple, que tu peux décrire en quelques phrases.',
  "La discussion marche aussi pendant qu'un ticket est en cours. Elle consomme alors le budget Claude en même temps que lui.",
];
// Les ajouts, textes de `maquettes/V-011-v6.html`.
const MCP = [
  "Les MCP. Ce sont des outils ajoutés à Claude Code. « Configuration » en donne la liste. Au départ, tous sont actifs dans les sessions : décoche « Actif dans les sessions » pour ceux dont ton projet n'a pas besoin. Coche « Utilisable par les agents » pour ceux que les agents de Kabiri peuvent utiliser aussi. Coche « Utilisable en discussion » pour ceux que l'agent de la discussion peut utiliser : il s'en sert sans te demander, même pour modifier ou envoyer des données.",
  "Ton choix vaut à partir de la prochaine session, c'est-à-dire du prochain travail que Kabiri lance. Une session en cours garde ses MCP. Pour la discussion, ton choix vaut dès le message suivant.",
];
const DISCUSSION = [
  "Se servir de la discussion. Ouvre « Discussion », écris ton message, puis clique sur « Envoyer ». La réponse s'affiche au-dessus. L'agent lit le projet et cherche sur le net, mais il ne modifie rien, sauf avec un MCP que tu as coché « Utilisable en discussion ».",
  "Quand l'idée est mûre, demande-lui des tickets. Ouvre chaque ticket pour le relire. Tu peux changer son titre et son texte, le déplacer avec « Monter » et « Descendre », ou l'enlever avec « Retirer ». Puis crée-les avec le bouton du bas, par exemple « Créer les 3 tickets ». Ils vont dans « Prêt », donc ils démarrent seuls.",
  // Retrouver une discussion (AC-034-38, AC-034-40).
  "Retrouver une discussion. Dans « Discussion », la liste « Historique » garde toutes tes discussions, la plus récente en haut. Sur un petit écran, elle s'ouvre avec le bouton « Historique ». Clique sur une discussion pour la relire. Pour la continuer, écris un message : l'agent se souvient de ce que vous avez dit.",
  "L'agent ne répond qu'à un message à la fois. Pendant ce temps, tu peux relire les autres discussions ou préparer un message, puis l'envoyer après sa réponse.",
];
const MODELES = [
  // biome-ignore lint/suspicious/noTemplateCurlyInString: texte affiché tel quel (AC-034-33).
  'Modèles de tickets. Pour une demande que tu fais souvent, ouvre « Configuration » et clique sur « Nouveau modèle ». Dans « Demande », écris un paramètre à chaque endroit qui change, sous la forme ${nom}. Par exemple : Traduis les recettes en ${langue}. Choisis le type de chaque paramètre, puis clique sur « Enregistrer le modèle ».',
  'Ensuite, dans « Nouveau ticket », choisis-le dans la liste « Modèle ». Remplis ses champs, puis clique sur « Créer le ticket ».',
];
const PREVENU =
  "Être prévenu. Kabiri annonce les questions, les tickets qui changent de colonne et les pauses. C'est une notification si ton navigateur l'autorise, sinon un message dans la page. Garde une page de Kabiri ouverte, même en arrière-plan : sans elle, rien ne s'annonce.";
const RECOMMANDATIONS = [
  'Suivre les recommandations. Dans « Configuration », coche « Accepter automatiquement les recommandations ». Kabiri choisit alors pour toi la réponse marquée « (Recommandé) », sans te montrer la question. Cela vaut aussi pour les choix techniques et les maquettes.',
  "Il te pose toujours les demandes d'autorisation, les questions sans recommandation claire, celles de la discussion et celle d'une analyse qui propose « Rien à développer ».",
];
// La fin de la partie 4 : le travail gardé (AC-034-54).
// La partie 4 sur la limite d'usage, avant « Arrêter un ticket en cours. » (AC-034-59).
const LIMITE = [
  "Limite d'usage atteinte. Quand tu atteins une limite de ton abonnement Claude, Kabiri se met en pause. Si l'avis donne une heure, le ticket reprend seul à ce moment-là : laisse Kabiri tourner, tu peux fermer la page. « Continuer » essaie tout de suite. Un ticket mis dans « Prêt » attend son tour.",
  'Un atelier, une construction ou une prise en charge ne reprend pas seul : il faut un clic, même après l\'heure affichée.',
];
// La session bloquée (AC-034-61), entre la limite d'usage et « Arrêter un ticket en cours. ».
const BLOQUEE = [
  "Session bloquée. Si une session n'avance plus, Kabiri l'arrête, puis la relance une fois tout seul. Si elle se bloque encore, il se met en pause. « Continuer » reprend alors le ticket en premier.",
  "Une question qui attend ta réponse n'est jamais un blocage. Une analyse bloquée est arrêtée sans relance : le ticket est développé sans elle.",
];
const TRAVAIL = [
  'Arrêter un ticket en cours. Ouvre-le dans « Kanban », clique sur « Arrêter et remettre à trier », puis confirme. Kabiri se met en pause et le ticket revient dans « À trier ». Une demande garde son travail, et rien n\'arrive dans ton projet.',
  'Reprendre ou repartir de zéro. Une demande arrêtée ou bloquée garde son travail. Ouvre-la, puis clique sur « Mettre dans Prêt » : elle reprend là où elle en était. « Repartir de zéro » efface ce travail et la refait depuis le projet à jour.',
  'Fini, pas encore dans le projet. Ouvre le ticket : il dit ce qui bloque et quoi faire. Si des fichiers ne sont pas commités, commite-les, ou mets-les de côté avec git stash -u et reprends-les plus tard avec git stash pop. Si des tests échouent encore après la fusion, Kabiri peut réessayer. Dans les deux cas, clique ensuite sur « Mettre dans Prêt ».',
];
const BUDGET =
  'Budget Claude restant. En haut de chaque onglet, ce qui te reste pour chaque limite de ton abonnement Claude, comme la session ou la semaine. La jauge se vide avec le budget et devient rouge sous 20 %.';
// Les coûts et leurs tokens (AC-034-62, AC-034-63), juste après le budget.
const COUTS =
  "Coûts et tokens. Les coûts sont des estimations, en euros. À côté, la page montre le total des tokens. Avec un abonnement, rien n'est facturé à l'appel. Pour changer le taux qui convertit les dollars en euros, ouvre « Configuration », puis va à « Taux de l'euro ».";
const JOURNAL =
  "Le journal d'un ticket. Dans « Kanban », ouvre le ticket en cours, puis clique sur « Lire le journal ». Tu y vois ce que font la session et ses agents, sans les déranger. Il se lit seulement pendant que la session tourne.";
const DUREE =
  'Durée des tests. Les tests qui ont ralenti et les plus lents. Coche ceux à améliorer, puis clique sur « Créer le ticket ».';
// Le paragraphe sur « Prêt » (AC-034-46), puis l'analyse (AC-034-43), textes de `design.md`, V-011.
const PRET =
  'Kabiri traite « Prêt » de haut en bas. Un ticket mis dans « Prêt » démarre seul. Pendant un atelier ou une construction, il attend.';
const ANALYSE = [
  "Analyse. Pendant un développement, Kabiri analyse les demandes suivantes, une à une. Si rien n'est en développement et qu'aucune analyse n'attend, la demande démarre sans analyse. Une session lit le code et prépare le travail, sans rien modifier. Elle peut te poser des questions. Les livraisons, les revues et les audits ne sont pas analysés.",
  "Pour suivre une analyse, ouvre l'onglet « Analyse » : il montre le travail en cours. Une fois l'analyse terminée, clique sur le ticket, puis sur « Lire l'analyse ». « Arrêter et remettre à trier » arrête l'analyse sans mettre Kabiri en pause.",
  // Ce que le ticket attend et comment le corriger (AC-034-51).
  "L'analyse dit aussi de quelles demandes le ticket dépend. Tant qu'elles ne sont pas dans « Fait », sa carte écrit « Attend #41 », et les demandes qui n'attendent rien passent devant. Pour corriger la liste, ouvre le ticket, coche ou décoche des demandes sous « Dépend de », puis clique sur « Enregistrer ».",
  "Une analyse échouée ne bloque rien : le ticket est développé sans elle, après toutes les demandes qui le précédaient. L'analyse consomme le budget Claude en même temps que le développement.",
  // Rien à développer (AC-034-50).
  "Si l'analyse montre qu'il n'y a rien à développer, Kabiri te le demande. Réponds « Rien à développer » : le ticket passe dans « Fait » sans développement. Ouvre-le pour lire l'analyse et ce qu'il te reste à faire.",
];
// La partie 5 : l'onglet « Analyse » (AC-034-49), juste avant « Développement. ».
const ONGLET_ANALYSE =
  'Analyse. Ce que Kabiri prépare maintenant : le ticket analysé, depuis combien de temps, et le journal de sa session. En dessous, les tickets déjà analysés, qui attendent leur tour.';
// La voie directe (AC-034-36), entre l'analyse et « Un ticket fini ».
const VOIE = [
  "Voie directe. Pour un ticket simple, Kabiri choisit seul une voie plus courte. Un seul agent fait tout le travail, puis un autre le relit. Tu n'as pas de maquette à approuver.",
  "Pour demander le cycle complet, écris cycle complet dans le ticket. Tu peux alors approuver les changements d'écran avant qu'ils soient faits.",
];
// La copie de travail et la fusion (AC-034-53), entre la voie directe et « Un ticket fini ».
const COPIE = [
  "Copie de travail. Kabiri développe chaque demande dans une copie de ton projet, à part. Ton projet ne change qu'une fois la demande finie. Sans dépôt git, Kabiri travaille directement dans ton projet.",
  'Les fichiers ignorés par git, comme .env, ne sont pas dans la copie. Si les tests en ont besoin, écris leurs noms dans un fichier .worktreeinclude, à la racine du projet. Kabiri les copie quand il commence un ticket neuf.',
  "Fusion. Si ton projet a reçu un commit pendant le travail, Kabiri réunit les deux et relance tous les tests, avant de toucher à ton projet. Si deux demandes se contredisent, il te pose la question. Ensuite, le ticket dit s'il y a eu un conflit, et où.",
];
// Deux demandes en même temps (AC-034-55, AC-034-56), juste après « Fusion. ».
const DEUX = [
  "Deux demandes en même temps. Kabiri développe ensemble deux demandes qui ne dépendent pas l'une de l'autre. Une demande qui en attend une autre ne démarre qu'après elle. Si tu arrêtes l'une, ou si elle échoue, l'autre continue.",
  "Les tests des deux passent l'un après l'autre. Deux développements consomment le budget Claude plus vite. Pour revenir à un seul, ouvre « Configuration ». Sous « Développements en même temps », choisis « 1 développement ».",
];
// La partie 5 : suivre un des deux tickets (AC-034-57).
const DEVELOPPEMENT =
  "Développement. Ce que Kabiri fait maintenant : les étapes, l'avancement, la durée et le coût. Si deux tickets avancent en même temps, clique en haut sur celui que tu veux suivre.";
// Les débuts en gras de chaque partie, dans l'ordre.
const GRAS = [
  ['Les MCP.', 'Un projet qui a déjà du code.'],
  ['Discussion.', 'Atelier.', 'Nouveau ticket.', 'Se servir de la discussion.', 'Retrouver une discussion.', 'Analyse.', 'Voie directe.', 'Copie de travail.', 'Fusion.', 'Deux demandes en même temps.', 'Modèles de tickets.'],
  ['Être prévenu.', 'Une question.', 'Une autorisation.', 'Suivre les recommandations.'],
  ['Limite d\'usage atteinte.', 'Session bloquée.', 'Arrêter un ticket en cours.', 'Reprendre ou repartir de zéro.', 'Fini, pas encore dans le projet.'],
  [
    'Budget Claude restant.',
    'Coûts et tokens.',
    'Revues.',
    'Statistiques.',
    'Versions.',
    'Analyse.',
    'Développement.',
    "Le journal d'un ticket.",
    'Durée des tests.',
  ],
];
// Fichier, nom, partie, texte de remplacement, début du texte que la capture illustre.
const CAPTURES = [
  [
    'atelier',
    "une question de l'atelier",
    0,
    "Une question de l'atelier avec ses trois choix, à côté de la liste des sept phases",
    'Kabiri te pose des questions.',
  ],
  [
    'kanban',
    'les colonnes du kanban',
    1,
    "Les six colonnes du kanban : À trier, Prêt, Analyse, Développement, Fait et Livré, avec un ticket en cours et sa barre d'avancement",
    'Pour lancer un ticket resté',
  ],
  [
    'question',
    "la question d'un ticket",
    2,
    "La question d'un ticket, avec deux choix, une réponse libre et le bouton « Envoyer la réponse »",
    'Une question.',
  ],
  [
    'statistiques',
    'les statistiques',
    4,
    'Les chiffres des statistiques et le graphique du coût par demande',
    'Statistiques.',
  ],
];

// Les colonnes que montre la capture : les bandes qui se détachent du fond, sur une ligne de pixels
// prise sous leur bord du haut et au-dessus de leurs titres.
const colonnesMontrees = (image) =>
  image.evaluate((img) => {
    const toile = document.createElement('canvas');
    toile.width = img.naturalWidth;
    toile.height = img.naturalHeight;
    const dessin = toile.getContext('2d');
    dessin.drawImage(img, 0, 0);
    const { data } = dessin.getImageData(0, 44, toile.width, 1);
    let bandes = 0;
    let largeur = 0;
    for (let x = 0; x < toile.width; x++) {
      const ecart = [0, 1, 2].reduce((somme, c) => somme + Math.abs(data[4 * x + c] - data[c]), 0);
      largeur = ecart > 8 ? largeur + 1 : 0;
      if (largeur === 100) bandes += 1;
    }
    return bandes;
  });

let kabiri;
test.afterEach(() => kabiri?.arreter());

async function preparer(context) {
  kabiri = await lancerKabiri({ delai: 0 });
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
}

const aide = (page) => bouton(page, "Ouvrir l'aide");
const guide = (page) => page.getByRole('dialog', { name: 'Guide de Kabiri' });
const chargees = (cible) =>
  expect
    .poll(() => cible.locator('img').evaluateAll((i) => i.filter((x) => x.naturalWidth > 0).length))
    .toBe(CAPTURES.length);
// Au clavier, sans que la page défile jusqu'au bouton.
async function ouvrirAuClavier(page) {
  await aide(page).evaluate((b) => b.focus({ preventScroll: true }));
  await page.keyboard.press('Enter');
  await expect(guide(page)).toBeVisible();
}

test('REQ034_AC1_AC2_AC3_AC5_AC6_AC8_AC9_AC10_AC11_AC12_AC13_AC14_AC15_AC16_AC17_AC18_AC19_AC20_AC21_AC23_AC24_AC25_AC26_AC27_AC28_AC29_AC30_AC32_AC33_AC34_AC36_AC38_AC40_AC42_AC43_AC45_AC46_AC49_AC50_AC51_AC52_AC53_AC54_AC55_AC56_AC57_AC58_AC59_AC60_AC61_AC62_AC63 : le guide depuis les dix onglets (P-007)', async ({
  page,
  context,
  request,
}) => {
  await preparer(context);
  kabiri.ecrire('factory/suivis/kanban.json', {
    $schema: 'kanban.schema.json',
    format: 1,
    suivant: 7,
    questions: [],
    tickets: [],
  });
  kabiri.kanban(['soumettre', 'prêt'], 'Importer une recette depuis un lien');
  await kabiri.attendreSession(1);
  const demandes = [];
  context.on('request', (demande) => demandes.push(demande));
  await page.setViewportSize({ width: 1280, height: 500 });
  await page.goto(`${kabiri.adresse}/#/`);
  kabiri.demander('7', 'AskUserQuestion', { questions: [{ question: 'Quelle base ?' }] });
  const question = page.getByText('#7 te pose une question.');
  await expect(question).toBeVisible();

  const nav = page.getByRole('navigation', { name: 'Vues' });
  const panneau = guide(page);
  const fermer = bouton(panneau, 'Fermer');
  // Juste avant le bouton de thème, à la souris comme à la tabulation.
  await expect(page.locator('.haut .ouvrir-aide + .theme')).toHaveCount(1);
  await nav.getByRole('link', { name: ONGLETS.at(-1) }).focus();
  await page.keyboard.press('Tab');
  await expect(aide(page)).toBeFocused();
  await expect(aide(page)).toHaveText('?');
  await expect(aide(page)).toHaveCSS('border-radius', '50%');
  await expect(aide(page)).toHaveAttribute('aria-haspopup', 'dialog');

  // La place dans l'en-tête, dont la largeur change avec la vue.
  const place = () =>
    aide(page).evaluate((b) => {
      const haut = b.closest('.haut').getBoundingClientRect();
      const moi = b.getBoundingClientRect();
      return [haut.right - moi.right, moi.top - haut.top];
    });
  const attendue = await place();
  for (const nom of ONGLETS) {
    await nav.getByRole('link', { name: nom, exact: true }).click();
    await expect(nav.getByRole('link', { name: nom, exact: true })).toHaveAttribute('aria-current', 'page');
    expect(await place(), nom).toEqual(attendue);
    const adresse = page.url();
    await aide(page).click();
    await expect(panneau).toBeVisible();
    await expect(fermer).toBeFocused();
    expect(page.url(), nom).toBe(adresse);
    await page.keyboard.press('Enter');
    await expect(panneau).toHaveCount(0);
    await expect(nav.getByRole('link', { name: nom, exact: true })).toHaveAttribute('aria-current', 'page');
    expect(page.url(), nom).toBe(adresse);
  }
  // Vers 1024 px, l'en-tête n'a presque plus de place : « ? » reste au même endroit, que l'onglet
  // ouvert, en gras, soit court ou long.
  await page.setViewportSize({ width: 1024, height: 500 });
  await nav.getByRole('link', { name: ONGLETS[0] }).click();
  await expect(nav.getByRole('link', { name: ONGLETS[0] })).toHaveAttribute('aria-current', 'page');
  const etroite = await place();
  for (const nom of ONGLETS) {
    await nav.getByRole('link', { name: nom, exact: true }).click();
    await expect(nav.getByRole('link', { name: nom, exact: true })).toHaveAttribute('aria-current', 'page');
    expect(await place(), `1024 px, ${nom}`).toEqual(etroite);
  }
  await page.setViewportSize({ width: 1280, height: 500 });

  await nav.getByRole('link', { name: 'Kanban' }).click();
  // La nouvelle vue s'ouvre en haut : attendue avant de défiler.
  await expect(bouton(page, 'Nouveau ticket')).toBeVisible();

  // Fermer de trois façons, la page défilée au-delà du bouton.
  await page.evaluate(() => scrollTo(0, 100));
  const adresse = page.url();
  for (const quitter of [
    () => fermer.click(),
    () => page.keyboard.press('Escape'),
    () => page.mouse.click(40, 300),
  ]) {
    await ouvrirAuClavier(page);
    await expect(fermer).toBeFocused();
    await quitter();
    await expect(panneau).toHaveCount(0);
    await expect(aide(page)).toBeFocused();
    expect(await page.evaluate(() => scrollY)).toBe(100);
    expect(page.url()).toBe(adresse);
  }

  await ouvrirAuClavier(page);
  await expect(panneau.getByRole('heading', { level: 2 })).toHaveText(TITRES);
  // Le texte de chaque partie, d'un titre au suivant.
  const parties = await panneau.locator('.texte-md').evaluate((bloc) => {
    const lues = [];
    for (const enfant of bloc.children) {
      if (enfant.matches('h2')) lues.push('');
      else lues[lues.length - 1] += `${enfant.textContent}\n`;
    }
    return lues.map((partie) => partie.replaceAll('\u00a0', ' '));
  });
  EXPLIQUE.forEach((attendus, i) => {
    for (const attendu of attendus) expect(parties[i]).toMatch(attendu);
  });
  const lignes = parties.map((partie) => partie.trimEnd().split('\n'));
  // La partie 1 finit par les MCP, puis les trois paragraphes sur un projet existant.
  expect(lignes[0].slice(-(MCP.length + EXISTANT.length))).toEqual([...MCP, ...EXISTANT]);
  // La partie 2 commence par le choix puis la discussion, avant « Nouveau ticket » au kanban, et
  // finit par les modèles.
  const demander = [...FACONS, ...DISCUSSION];
  expect(lignes[1].slice(0, demander.length)).toEqual(demander);
  expect(lignes[1][demander.length]).toMatch(/^Dans « Kanban », clique sur « Nouveau ticket »/);
  expect(lignes[1].slice(-MODELES.length)).toEqual(MODELES);
  const traite = lignes[1].findIndex((l) => l.startsWith('Kabiri traite « Prêt » de haut en bas'));
  const suite = [PRET, ...ANALYSE, ...VOIE, ...COPIE, ...DEUX];
  expect(lignes[1].slice(traite, traite + suite.length)).toEqual(suite);
  expect(lignes[1][traite + suite.length]).toMatch(/^Un ticket fini passe dans « Fait »\./);
  expect(lignes[2][1]).toBe(PREVENU);
  expect(lignes[2][2]).toMatch(/^Une question\./);
  expect(lignes[2].slice(-RECOMMANDATIONS.length)).toEqual(RECOMMANDATIONS);
  const fin = [...LIMITE, ...BLOQUEE, ...TRAVAIL];
  expect(lignes[3].slice(-fin.length)).toEqual(fin);
  expect(lignes[3].at(-fin.length - 1)).toMatch(/^Si la session s'est coupée/);
  expect(lignes[4][0]).toBe(BUDGET);
  expect(lignes[4][1]).toBe(COUTS);
  expect(lignes[4][2]).toMatch(/^Revues\./);
  expect(lignes[4].at(-4)).toBe(ONGLET_ANALYSE);
  expect(lignes[4].at(-3)).toBe(DEVELOPPEMENT);
  expect(parties.join('')).not.toContain('un ticket à la fois');
  expect(lignes[4].slice(-2)).toEqual([JOURNAL, DUREE]);
  // Les paragraphes titrés de chaque partie ; la partie 5 nomme chaque écran comme son onglet.
  const titres = await panneau.locator('.texte-md').evaluate((bloc) => {
    const lus = [];
    for (const enfant of bloc.children) {
      if (enfant.matches('h2')) lus.push([]);
      else if (enfant.matches('p')) {
        lus.at(-1).push(...[...enfant.querySelectorAll('b')].map((b) => b.textContent));
      }
    }
    return lus;
  });
  expect(titres).toEqual(GRAS);
  // biome-ignore lint/suspicious/noTemplateCurlyInString: texte affiché tel quel (AC-034-33).
  await expect(panneau.locator('.texte-md code')).toHaveText([
    'cycle complet',
    '.env',
    '.worktreeinclude',
    // biome-ignore lint/suspicious/noTemplateCurlyInString: texte affiché tel quel (AC-034-33).
    '${nom}',
    // biome-ignore lint/suspicious/noTemplateCurlyInString: texte affiché tel quel (AC-034-33).
    'Traduis les recettes en ${langue}',
    'git stash -u',
    'git stash pop',
  ]);
  // Le « cycle complet » à écrire, pas celui qu'on demande.
  const avant = await panneau
    .locator('.texte-md code')
    .first()
    .evaluate((c) => c.previousSibling.textContent);
  expect(avant).toMatch(/, écris $/);
  await expect(panneau).not.toContainText('Commande en cours.');
  await chargees(panneau);
  await expect(panneau.locator('img')).toHaveCount(CAPTURES.length);
  for (const [i, [fichier, nom, partie, alt, illustre]] of CAPTURES.entries()) {
    const image = panneau.locator('img').nth(i);
    await expect(image).toHaveAttribute('alt', alt);
    await expect(image).toHaveAttribute('src', `/captures/${fichier}.png`);
    const autour = await image.evaluate((img) => {
      const bloc = img.closest('.images');
      let titre = bloc;
      while (!titre.matches('h2')) titre = titre.previousElementSibling;
      return [titre.textContent, bloc.previousElementSibling.textContent];
    });
    expect(autour[0]).toBe(TITRES[partie]);
    expect(autour[1].startsWith(illustre), autour[1]).toBe(true);
    await expect(
      panneau.getByRole('link', { name: `Ouvrir en grand : ${nom}`, exact: true }),
    ).toHaveText('Ouvrir en grand');
    const servie = await page.request.get(`${kabiri.adresse}/captures/${fichier}.png`);
    expect(servie.headers()['content-type']).toBe('image/png');
    expect((await servie.body()).equals(readFileSync(`docs/captures/${fichier}.png`))).toBe(true);
    // Sans le cookie de la page, rien n'est servi.
    const refusee = await request.get(`${kabiri.adresse}/captures/${fichier}.png`);
    expect(refusee.headers()['content-type']).not.toBe('image/png');
  }

  expect(await colonnesMontrees(panneau.locator('img[src="/captures/kanban.png"]'))).toBe(6);

  // Une mise à jour de la page pendant la lecture.
  const lien = panneau.getByRole('link', { name: 'Ouvrir en grand : les colonnes du kanban' });
  await lien.focus();
  await panneau.evaluate((d) => {
    d.scrollTop = 500;
    d.dataset.lu = 'oui';
  });
  await expect(panneau.getByRole('heading', { name: 'Guide de Kabiri' })).toBeInViewport();
  await expect(fermer).toBeInViewport({ ratio: 1 });
  kabiri.relire();
  kabiri.kanban(['soumettre', 'à-trier'], 'Exporter en PDF');
  await expect(page.locator('.ticket', { hasText: 'Exporter en PDF' })).toBeVisible();
  await expect(panneau).toHaveAttribute('data-lu', 'oui');
  await expect(lien).toBeFocused();
  expect(await panneau.evaluate((d) => d.scrollTop)).toBe(500);

  const [onglet] = await Promise.all([context.waitForEvent('page'), lien.click()]);
  await onglet.waitForLoadState();
  expect(onglet.url()).toBe(`${kabiri.adresse}/captures/kanban.png`);
  await onglet.close();
  await expect(panneau).toBeVisible();

  // Le travail en cours n'a pas changé : la question attend toujours.
  await fermer.click();
  await expect(question).toBeVisible();
  expect(existsSync(kabiri.session(2, 'pid'))).toBe(false);

  await page.route('**/captures/kanban.png', (route) => route.abort());
  await page.reload();
  await aide(page).click();
  await expect(panneau.getByText('Image introuvable : les colonnes du kanban')).toBeVisible();
  await expect(panneau.getByText('Kabiri traite « Prêt » de haut en bas')).toBeVisible();
  await expect(panneau.getByRole('heading', { level: 2 })).toHaveText(TITRES);
  await expect(panneau.locator('img')).toHaveCount(CAPTURES.length - 1);

  // Rien vers un autre site, et le guide n'envoie rien.
  const origines = new Set(demandes.map((d) => new URL(d.url()).origin));
  expect([...origines]).toEqual([kabiri.adresse]);
  const envois = demandes.filter((d) => d.method() !== 'GET');
  expect(envois.map((d) => d.url())).toEqual([]);
});

test('REQ034_AC7_AC8_AC13_AC16 : sur téléphone, Kabiri en pause (P-007)', async ({ page, context }) => {
  await preparer(context);
  kabiri.kanban(['soumettre', 'prêt'], 'Copier la liste');
  await kabiri.attendreSession(1);
  kabiri.kanban(['bloqué', '1', "tests rouges sur l'impression."]);
  kabiri.finir(1, '{"is_error": false, "result": "bloqué"}');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`${kabiri.adresse}/#/`);
  const pause = page.getByRole('status').filter({ hasText: 'En pause.' });
  await expect(pause).toBeVisible();

  await expect(aide(page)).toBeInViewport({ ratio: 1 });
  await aide(page).click();
  const panneau = guide(page);
  await expect(panneau).toBeVisible();
  await chargees(panneau);
  expect((await panneau.boundingBox()).width).toBe(390);
  const largeurs = () =>
    page.evaluate(() => {
      const d = document.querySelector('dialog[open]');
      return [document.documentElement.scrollWidth, d.scrollWidth - d.clientWidth];
    });
  expect(await largeurs()).toEqual([390, 0]);
  for (const image of await panneau.locator('img').all()) {
    const boite = await image.boundingBox();
    expect(boite.x).toBeGreaterThanOrEqual(0);
    expect(boite.x + boite.width).toBeLessThanOrEqual(390);
  }

  await panneau.evaluate((d) => {
    d.scrollTop = d.scrollHeight;
  });
  await expect(panneau.getByText('Durée des tests.')).toBeInViewport();
  await expect(panneau.getByRole('heading', { name: 'Guide de Kabiri' })).toBeInViewport({
    ratio: 1,
  });
  await expect(bouton(panneau, 'Fermer')).toBeInViewport({ ratio: 1 });
  await bouton(panneau, 'Fermer').click();
  await expect(panneau).toHaveCount(0);
  await expect(pause).toBeVisible();
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeEnabled();
  expect(existsSync(kabiri.session(2, 'pid'))).toBe(false);
});
