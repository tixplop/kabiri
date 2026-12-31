// V-016 — Discussion : écrire, lire, questions, arrêt, reprise et recommencer ; sans produit et fil
// illisible (P-018, P-019) ; retrouver et continuer (P-022) ; fil long sur trois largeurs.
import { appendFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import {
  annonces,
  bouton,
  debordement,
  ecouterSons,
  espionner,
  git,
  lancerKabiri,
  lancerTraitement,
  choisirTaux,
} from './aides.js';

const FICHIER = 'factory/suivis/discussion.json';
const VIDE = "Écris ton message avant de l'envoyer.";
const TROP_LONG = 'Message trop long : 4 000 caractères au plus.';
const ATTENTE = "L'agent prépare sa réponse…";
const SUITE = 'Tu pourras envoyer la suite après sa réponse.';
const QUESTION = "Question de l'agent : réponds-lui au-dessus.";
const SANS_REPONSE = 'Pas de réponse. Le détail est dans le fil.';
const repondAilleurs = (titre) =>
  `L'agent répond dans « ${titre} ». Tu pourras envoyer ton message après sa réponse.`;
const demandeAilleurs = (titre) =>
  `L'agent attend ta réponse dans « ${titre} ». Réponds-lui avant d'envoyer ton message.`;
const HORS_LIGNE =
  "Cette discussion ne peut pas être lue pour l'instant. Elle s'affichera au retour de Kabiri.";

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri({ titre: true });
  choisirTaux(kabiri);
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
});
test.afterEach(() => kabiri?.arreter());

// Un produit livré : un plan et un tag.
function livrer() {
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  git(kabiri.dossier, 'init', '--quiet');
  git(kabiri.dossier, 'commit', '--quiet', '--allow-empty', '-m', 'v');
  git(kabiri.dossier, 'tag', 'v0.1.0');
}

const champDe = (page) => page.getByRole('textbox', { name: 'Ton message' });
const filDe = (page) => page.getByRole('list', { name: 'Fil de la discussion' });
const deMoi = (page) => filDe(page).locator('.echange.toi');
const titreDe = (page) => page.locator('.discussion .outils h2');
const cout = (page) => page.getByText(/^Coût estimé de la discussion/);
const ligneEtat = (page) => page.locator('.collee [role="status"]');
const historiqueDe = (page) => page.getByRole('navigation', { name: 'Historique' });
const ligneDe = (page, titre) => historiqueDe(page).getByRole('link', { name: new RegExp(`^${titre}`) });
// L'adresse d'une discussion enregistrée.
const ADRESSE = /#\/discussion\/(premiere|[0-9a-f]{64})$/;
const NOUVELLE = /#\/discussion\/nouvelle$/;
const idDe = (page) => new URL(page.url()).hash.split('/')[2];
// L'identifiant que la page prend après son premier message.
async function idRecu(page) {
  await expect(page).toHaveURL(ADRESSE);
  return idDe(page);
}
const aller = (page, id) =>
  page.evaluate((hash) => {
    location.hash = hash;
  }, `#/discussion/${id}`);
const poster = (context, corps) =>
  context.request.post(`${kabiri.adresse}/api/discussion`, {
    headers: { Origin: kabiri.adresse },
    data: corps,
  });
const enMemoire = (nom) => join(kabiri.dossier, '.kabiri', nom);
const filDeId = (id) => (id === 'premiere' ? FICHIER : `factory/suivis/discussions/${id}.json`);
// Le fil que la page montre, tel qu'écrit.
const fichier = (page) => readFileSync(enMemoire(filDeId(idDe(page))), 'utf8');

// La réponse du faux claude à la session de ce rang.
// `tokens` : le total de ceux de la session, s'il est connu.
async function repondre(rang, result, total_cost_usd, tokens) {
  await kabiri.attendreSession(rang);
  const modelUsage = tokens && {
    'claude-grand': {
      inputTokens: tokens,
      outputTokens: 0,
      cacheReadInputTokens: 0,
      cacheCreationInputTokens: 0,
    },
  };
  kabiri.finir(rang, JSON.stringify({ is_error: false, result, total_cost_usd, modelUsage }));
}
async function repondreErreur(rang, result) {
  await kabiri.attendreSession(rang);
  kabiri.finir(rang, JSON.stringify({ is_error: true, result }));
}
const argument = (rang, nom) => {
  const appel = readFileSync(kabiri.session(rang, 'arguments'), 'utf8').split('\0');
  return appel[appel.indexOf(nom) + 1];
};

// La zone qui défile (REQ-070) : ce qui lui reste à défiler, en bas, et remontée tout en haut.
const zoneDe = (page) => page.getByRole('region', { name: 'Conversation' });
const allerEnBas = (page) => page.getByRole('button', { name: 'Aller en bas' });
const resteDe = (page) => zoneDe(page).evaluate((e) => e.scrollHeight - e.clientHeight - e.scrollTop);
const enBas = async (page) => {
  await expect.poll(() => resteDe(page), { message: 'défilement' }).toBeLessThanOrEqual(4);
  await expect(allerEnBas(page)).toHaveCount(0);
};
const positionDe = (page) => zoneDe(page).evaluate((e) => e.scrollTop);
const defiler = (page, haut) =>
  zoneDe(page).evaluate((e, h) => {
    e.scrollTop = h;
  }, haut);
const remonter = async (page) => {
  await defiler(page, 0);
  await expect(allerEnBas(page)).toBeVisible();
};
const yDe = async (lieu) => (await lieu.boundingBox()).y;
const seCouvrent = (a, b) =>
  a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
const couvre = async (dessus, dessous) =>
  seCouvrent(await dessus.boundingBox(), await dessous.boundingBox());

// Deux images : le dessin est fait, les observateurs sont passés.
const dessin = (page) =>
  page.evaluate(() => new Promise((fini) => requestAnimationFrame(() => requestAnimationFrame(fini))));

// Un message répondu, comme Kabiri l'écrit dans un fil.
const echangeEcrit = (id, texte, reponse, date = '2026-12-01T10:00:00Z') => ({
  id,
  date,
  texte,
  etat: 'repondu',
  cause: null,
  questions: [],
  reponse: { date, texte: reponse },
});
const agents = (page) => filDe(page).locator('.echange.agent');
// Les questions ouvertes, entre le fil et la saisie.
const questionsDe = (page) => page.getByRole('region', { name: "Question de l'agent" });
const pastilleDe = (element) => element.locator('.qui .pastille-s');
const groupe = (page, sujet) => page.getByRole('group', { name: sujet });
const question = (header, texte, ...labels) => ({
  header,
  question: texte,
  options: labels.map((label) => ({ label, description: `Détail de « ${label} ».` })),
});
// L'agent de la discussion pose cette question, comme Claude Code.
const demander = (...questions) => kabiri.demander('discussion', 'AskUserQuestion', { questions });
async function envoyerLeMessage(page, texte) {
  await champDe(page).fill(texte);
  await bouton(page, 'Envoyer').click();
}
const attribut = async (...elements) => {
  for (const element of elements) await expect(element).toHaveAttribute('disabled', '');
};

// Le clic ouvre un `confirm()` : accepté.
async function confirmer(page, element) {
  page.once('dialog', (dialogue) => dialogue.accept());
  await element.click();
}

// Un clic qui ne doit ouvrir aucune fenêtre : une confirmation serait refusée, puis signalée.
async function cliquerSansConfirmation(page, element) {
  const vues = [];
  const noter = (dialogue) => {
    vues.push(dialogue.message());
    return dialogue.dismiss();
  };
  page.on('dialog', noter);
  await element.click();
  page.off('dialog', noter);
  expect(vues).toEqual([]);
}

test('REQ070_AC2_AC3_AC5_AC11_REQ053_AC1_AC2_AC10_AC13_AC14_AC15_AC18_AC20 REQ065_AC11_AC16 REQ055_AC9 REQ056_AC15 REQ064_AC7_AC12 REQ107_AC6 : écrire, lire la réponse, relancer, recommencer (P-018)', async ({
  page,
  context,
}) => {
  livrer();
  const envois = [];
  page.on('request', (r) => r.method() === 'POST' && envois.push(r.postDataJSON()));
  await page.goto(`${kabiri.adresse}/#/discussion`);
  const champ = champDe(page);
  const envoyer = bouton(page, 'Envoyer');
  const nouvelle = bouton(page, 'Nouvelle discussion');
  const arreter = bouton(page, 'Arrêter la réponse');

  // Fil vide.
  await expect(page).toHaveURL(NOUVELLE);
  await expect(titreDe(page)).toHaveText('Nouvelle discussion');
  await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
  await expect(page.getByText(/^Écris une idée/)).toHaveText(
    "Écris une idée, même vague. L'agent lit le projet, cherche sur le net et te conseille. Il ne modifie rien, sauf avec un MCP que tu as coché dans « Configuration ». Tu peux aussi lui demander des tickets\u00a0: tu les relis avant de les créer.",
    { useInnerText: true },
  );
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : 0,00 €');
  await expect(champ).toHaveAttribute('placeholder', 'Ton message');
  await expect(envoyer).toBeEnabled();
  await expect(nouvelle).toHaveCount(0);
  await expect(arreter).toHaveCount(0);
  const titre = await page.title();

  // Vide ou trop long : refusé sur la page, sans envoi, le texte et le focus gardés.
  const erreur = page.getByRole('alert');
  await envoyer.click();
  await expect(erreur).toHaveText(VIDE);
  await expect(champ).toBeFocused();
  await champ.fill('é'.repeat(4001));
  await envoyer.click();
  await expect(erreur).toHaveText(TROP_LONG);
  await expect(champ).toHaveValue('é'.repeat(4001));
  await expect(champ).toBeFocused();
  expect(envois).toEqual([]);

  // Refusé par Kabiri : son message tel quel.
  const refus = "Message non envoyé : l'agent répond déjà. Attends la fin de sa réponse.";
  await page.route('**/api/discussion', (route) => route.fulfill({ status: 400, json: { erreur: refus } }));
  await champ.fill('Partager une recette ?');
  await envoyer.click();
  await expect(erreur).toHaveText(refus);
  await expect(champ).toHaveValue('Partager une recette ?');
  await expect(champ).toBeFocused();
  await expect(filDe(page)).toHaveCount(0);
  await page.unroute('**/api/discussion');

  // Entrée va à la ligne ; le bouton envoie.
  envois.length = 0;
  await champ.press('End');
  await champ.press('Enter');
  await champ.pressSequentially('Avec mes amis.');
  expect(envois).toEqual([]);
  await envoyer.click();
  await expect(deMoi(page).locator('.texte')).toHaveText('Partager une recette ?\nAvec mes amis.', {
    useInnerText: true,
  });
  await expect(champ).toHaveValue('');
  await expect(champ).toBeFocused();
  await expect(erreur).toHaveCount(0);

  // Pendant la réponse.
  const premiere = await idRecu(page);
  await expect(filDe(page).getByText(ATTENTE)).toBeVisible();
  await expect(envoyer).toBeDisabled();
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(envoyer).toHaveAccessibleDescription('Tu pourras envoyer la suite après sa réponse.');
  await expect(nouvelle).toBeEnabled();
  await expect(arreter).toBeEnabled();
  await expect(champ).toBeEditable();
  const second = await poster(context, { action: 'envoyer', discussion: premiere, texte: 'Et aussi ?' });
  expect(second.status()).toBe(400);
  expect((await second.json()).erreur).toBe(refus);
  expect(JSON.parse(fichier(page)).messages).toHaveLength(1);
  // « Nouvelle discussion » marche pendant la réponse, qui continue dans la sienne.
  await cliquerSansConfirmation(page, nouvelle);
  await expect(page).toHaveURL(NOUVELLE);
  await expect(filDe(page)).toHaveCount(0);
  await expect(champ).toBeFocused();
  await expect(arreter).toHaveCount(0);
  await ligneDe(page, 'Partager une recette').click();
  await expect(filDe(page).getByText(ATTENTE)).toBeVisible();

  const noeud = await deMoi(page).elementHandle();

  // La réponse, d'un bloc et mise en forme ; assez longue pour dépasser la fenêtre.
  const sources = Array.from({ length: 40 }, (_, i) => `- Source ${i}`).join('\n');
  await repondre(1, `Je conseille **un lien secret**.\n\n${sources}`, 0.42, 460_000);
  const reponse = filDe(page).locator('.echange.agent .texte-md');
  await expect(reponse.locator('b')).toHaveText('un lien secret');
  await expect(reponse.getByRole('listitem')).toHaveCount(40);
  await expect(cout(page)).toHaveText(
    'Coût estimé de la discussion : au moins 0,38 € · 460 k tokens',
  );
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  await expect(page.getByText(ATTENTE)).toHaveCount(0);
  await expect(envoyer).toBeEnabled();
  await expect(nouvelle).toBeEnabled();
  await expect(arreter).toHaveCount(0);
  await expect(page).toHaveTitle(titre);
  // Le message n'est pas refait : une sélection de son texte reste.
  expect(await deMoi(page).evaluate((actuel, avant) => actuel === avant, noeud)).toBe(true);

  // Relance : la même session, et le fil est placé en bas.
  await champ.fill('Combien de temps doit-il marcher ?');
  // Même remonté : après un envoi, le fil est en bas.
  await remonter(page);
  await envoyer.click();
  await expect(deMoi(page)).toHaveCount(2);
  await expect(ligneEtat(page)).toHaveText('Tu pourras envoyer la suite après sa réponse.');
  await enBas(page);
  await champ.fill('La suite');
  // La saisie est gardée en changeant d'onglet ; au retour, le fil est en bas.
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();
  await expect(champ).toHaveCount(0);
  await page.getByRole('link', { name: 'Discussion', exact: true }).click();
  await expect(champ).toHaveValue('La suite');
  await enBas(page);
  // En bas, le fil suit ce qui arrive.
  await repondre(2, Array.from({ length: 30 }, (_, i) => `- Jour ${i}`).join('\n'), 0.5, 600_000);
  await expect(reponse.last().getByRole('listitem')).toHaveCount(30);
  // La session reprise donne son total : la première réponse n'y est pas comptée deux fois.
  await expect(cout(page)).toHaveText(
    'Coût estimé de la discussion : au moins 0,45 € · 600 k tokens',
  );
  await enBas(page);
  // « Aller en bas », à la souris puis au clavier : le focus va à la zone, le fil suit de nouveau.
  for (const activer of [
    () => allerEnBas(page).click(),
    async () => {
      await allerEnBas(page).focus();
      await page.keyboard.press('Enter');
    },
  ]) {
    await remonter(page);
    await activer();
    await enBas(page);
    await expect(zoneDe(page)).toBeFocused();
  }
  // Revenir en bas en défilant fait de même.
  await remonter(page);
  await defiler(page, 100000);
  await enBas(page);
  await champ.focus();
  expect(argument(2, '--resume')).toBe(argument(1, '--session-id'));
  await expect(champ).toHaveValue('La suite');
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");

  // Une réponse d'avant l'ouverture de la page n'est pas annoncée ; une adresse ouverte
  // directement montre le dernier message.
  await page.reload();
  await expect(deMoi(page)).toHaveCount(2);
  await enBas(page);
  await expect(ligneEtat(page)).toHaveText('');

  await champ.fill('Gardé');
  // Un clic suffit, sans rien envoyer : fil vide, coût à zéro, le focus dans le champ, le texte
  // resté avec l'ancienne, qui reste dans l'historique.
  const ancienne = idDe(page);
  envois.length = 0;
  await cliquerSansConfirmation(page, nouvelle);
  await expect(page).toHaveURL(NOUVELLE);
  await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
  await expect(filDe(page)).toHaveCount(0);
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : 0,00 €');
  await expect(page.locator('.proposition')).toHaveCount(0);
  await expect(nouvelle).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(champ).toBeFocused();
  await expect(champ).toHaveValue('');
  await expect(historiqueDe(page).getByRole('link')).toHaveCount(1);
  await expect(historiqueDe(page).locator('[aria-current]')).toHaveCount(0);
  expect(envois).toEqual([]);
  await champ.fill('Autre idée');
  await aller(page, ancienne);
  await expect(deMoi(page)).toHaveCount(2);
  await expect(champ).toHaveValue('Gardé');
  await aller(page, 'nouvelle');
  await expect(filDe(page)).toHaveCount(0);
  await expect(champ).toHaveValue('Autre idée');

  // Un refus qui arrive quand la page en montre une autre : il est pour la discussion du départ.
  await aller(page, ancienne);
  await expect(deMoi(page)).toHaveCount(2);
  let lacher;
  const libre = new Promise((resoudre) => {
    lacher = resoudre;
  });
  await page.route('**/api/discussion', async (route) => {
    await libre;
    await route.fulfill({ status: 400, json: { erreur: refus } });
  });
  await envoyer.click();
  await expect(bouton(page, 'Envoi…')).toHaveAttribute('aria-busy', 'true');
  await aller(page, 'nouvelle');
  await expect(filDe(page)).toHaveCount(0);
  await expect(envoyer).toBeEnabled();
  const reponseRefusee = page.waitForResponse('**/api/discussion');
  lacher();
  await reponseRefusee;
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(champ).toHaveValue('Autre idée');
  await aller(page, ancienne);
  await expect(page.getByRole('alert')).toHaveText(refus);
  await expect(champ).toHaveValue('Gardé');
  await page.unroute('**/api/discussion');
  await aller(page, 'nouvelle');
  await expect(filDe(page)).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(0);
  // Avec une session neuve.
  await envoyer.click();
  await kabiri.attendreSession(3);
  expect(argument(3, '--session-id')).not.toBe(argument(1, '--session-id'));
});

test('REQ071_AC1_AC2_AC3_AC4_AC5_AC6_AC7_AC11_AC12_AC14_AC15_AC16_REQ053_AC1_AC14 : la réponse lue pendant qu’elle s’écrit (P-018)', async ({
  page,
  context,
}) => {
  livrer();
  const autreId = 'd'.repeat(64);
  const ecrireDelta = (titre) =>
    kabiri.ecrire(filDeId(autreId), {
      titre,
      session: null,
      cout_anterieur: 0,
      cout_session: 0,
      messages: Array.from({ length: 12 }, (_, i) =>
        echangeEcrit(`e${i}`, `Question ${i}`, `Réponse ${i}`),
      ),
    });
  ecrireDelta('Delta');
  await page.goto(`${kabiri.adresse}/#/discussion/nouvelle`);
  const champ = champDe(page);
  const envoyer = bouton(page, 'Envoyer');
  const arreter = bouton(page, 'Arrêter la réponse');
  const nouvelle = bouton(page, 'Nouvelle discussion');
  const vite = { timeout: 2000 };
  const textes = (p) => filDe(p).locator('.echange.agent .texte-md');
  const reponse = textes(page).last();
  const agent = agents(page).last();
  const heure = agent.locator('.qui time');
  const attente = page.getByText(ATTENTE);
  const conseil = 'Je te conseille **30 jours** par défaut, voir [le guide](https://guide.test/a).';
  const code = `\`\`\`\n${'const duree = 30; '.repeat(20)}\n\`\`\``;
  const sources = (debut, fin) =>
    Array.from({ length: fin - debut }, (_, i) => `- Source ${debut + i}`).join('\n');
  const paragraphe = reponse.locator('p', { hasText: 'Je te conseille' });
  const lien = reponse.getByRole('link', { name: 'le guide' });
  const bloc = reponse.locator('pre');

  // Avant le premier texte : l'attente, et rien d'autre à envoyer.
  await envoyerLeMessage(page, 'Combien de temps doit-il marcher ?');
  const id = await idRecu(page);
  await kabiri.attendreSession(1);
  await expect(deMoi(page).locator('.texte')).toHaveText('Combien de temps doit-il marcher ?');
  await expect(filDe(page).getByText(ATTENTE)).toBeVisible();
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(envoyer).toHaveAccessibleDescription(SUITE);
  await expect(arreter).toBeEnabled();
  await expect(nouvelle).toBeEnabled();
  await expect(champ).toBeEditable();

  // Une autre page montre une autre discussion, remontée, avec un message en cours.
  const autre = await context.newPage();
  await autre.goto(`${kabiri.adresse}/#/discussion/${autreId}`);
  await expect(deMoi(autre)).toHaveCount(12);
  await champDe(autre).fill('Ailleurs');
  await remonter(autre);
  await defiler(autre, 80);
  const filAilleurs = await filDe(autre).textContent();

  // Ici, un message en cours et son curseur.
  await page.bringToFront();
  await champ.fill('La suite');
  await champ.focus();
  await champ.evaluate((e) => e.setSelectionRange(2, 2));
  const selectionner = () =>
    deMoi(page).first().locator('.texte').evaluate((e) => getSelection().selectAllChildren(e));
  const selection = () => page.evaluate(() => getSelection().toString());
  const intacte = async () => {
    await expect(champ).toBeFocused();
    await expect(champ).toHaveValue('La suite');
    expect(await champ.evaluate((e) => [e.selectionStart, e.selectionEnd])).toEqual([2, 2]);
  };

  // Le premier texte prend la place de l'attente, sans heure ni annonce.
  kabiri.ecrireTexte(1, "Je regarde d'abord le **projet**.", { bloc: true });
  await expect(reponse.locator('b')).toHaveText('projet', vite);
  await expect(attente).toHaveCount(0);
  await expect(agents(page)).toHaveCount(1);
  await expect(agent.locator('.qui b')).toHaveText('Agent');
  await expect(heure).toHaveCount(0);
  expect(await reponse.evaluate((e) => e.closest('[role="status"], [role="alert"], [aria-live]'))).toBeNull();
  await expect(ligneEtat(page)).toHaveText(SUITE);
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(arreter).toBeEnabled();
  await intacte();

  // Une sélection dans un autre message. Après une recherche : à la suite, dans un paragraphe à part.
  await selectionner();
  kabiri.ecrireTexte(1, `${conseil}\n\n${code}\n\n`, { bloc: true });
  await expect(lien).toBeVisible(vite);
  await expect(reponse.locator('p')).toHaveText([/^Je regarde d'abord le projet\.$/, /^Je te conseille/]);
  await expect(champ).toBeFocused();
  await expect(champ).toHaveValue('La suite');
  expect(await selection()).toBe('Combien de temps doit-il marcher ?');

  // L'autre page n'en montre rien et ne bouge pas.
  await autre.bringToFront();
  // Un changement fait après ces textes : quand elle le montre, elle a relu ses données depuis.
  ecrireDelta('Delta relu');
  await expect(titreDe(autre)).toHaveText('Delta relu', vite);
  await expect(autre.getByText('Je regarde')).toHaveCount(0);
  expect(await filDe(autre).textContent()).toBe(filAilleurs);
  expect(await positionDe(autre)).toBe(80);
  await expect(champDe(autre)).toHaveValue('Ailleurs');
  // Ouverte sur celle-ci en cours de réponse, puis rechargée : le texte déjà écrit.
  await aller(autre, id);
  await expect(textes(autre)).toContainText("Je regarde d'abord le projet.", vite);
  await autre.reload();
  await expect(textes(autre)).toContainText('Je te conseille 30 jours');

  // Un lien a le focus, un bloc de code est défilé : la suite arrive, les deux pages l'ont.
  await page.bringToFront();
  await lien.focus();
  await bloc.evaluate((e) => {
    e.scrollLeft = 120;
  });
  kabiri.ecrireTexte(1, `${sources(0, 30)}\n`);
  await expect(reponse.getByRole('listitem')).toHaveCount(30, vite);
  await expect(heure).toHaveCount(0);
  await expect(lien).toBeFocused();
  expect(await bloc.evaluate((e) => e.scrollLeft)).toBe(120);
  kabiri.ecrireTexte(1, sources(30, 60));
  await expect(reponse.getByRole('listitem')).toHaveCount(60, vite);
  // En bas, le fil suit.
  await enBas(page);
  await autre.bringToFront();
  await expect(textes(autre).getByRole('listitem')).toHaveCount(60, vite);

  // Remonté dans le texte : il ne bouge pas quand la suite arrive.
  await page.bringToFront();
  await zoneDe(page).evaluate((zone) => {
    const premier = zone.querySelector('.echange.agent .texte-md p');
    zone.scrollTop += premier.getBoundingClientRect().top - zone.getBoundingClientRect().top;
  });
  await expect(allerEnBas(page)).toBeVisible();
  const y = await yDe(paragraphe);
  const enPlace = async () => expect(Math.abs((await yDe(paragraphe)) - y)).toBeLessThanOrEqual(1);
  kabiri.ecrireTexte(1, '\n- Source 60');
  await expect(reponse.getByRole('listitem')).toHaveCount(61, vite);
  await enPlace();

  // Une question ne cache pas le texte ; répondue, elle se place avant lui sans le déplacer.
  const posee = demander(question('Destinataires', 'À qui iront les liens ?', 'Aux amis'));
  await expect(groupe(page, 'Destinataires')).toBeVisible();
  await expect(reponse).toContainText('Je te conseille');
  await expect(attente).toHaveCount(0);
  await groupe(page, 'Destinataires').getByRole('radio', { name: 'Aux amis' }).check();
  await bouton(page, 'Envoyer la réponse').click();
  await posee;
  await expect(agents(page)).toHaveCount(2);
  await expect(agents(page).first()).toContainText('Ta réponse : Aux amis');
  await expect(attente).toHaveCount(0);
  await enPlace();

  // La réponse finale remplace tout le texte provisoire : ce qu'on lit reste, le focus aussi.
  await lien.focus({ preventScroll: true });
  await selectionner();
  const finale = `${conseil}\n\n${code}\n\n${sources(0, 61)}`;
  await repondre(1, finale, 0.1);
  await expect(heure).toHaveCount(1, vite);
  await expect(reponse).not.toContainText('Je regarde');
  await expect(agents(page)).toHaveCount(2);
  await expect(lien).toBeFocused();
  await enPlace();
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  await expect(champ).toHaveValue('La suite');
  expect(await selection()).toBe('Combien de temps doit-il marcher ?');
  expect(JSON.parse(fichier(page)).messages[0].reponse.texte).toBe(finale);
  await autre.bringToFront();
  await expect(textes(autre)).not.toContainText('Je regarde', vite);
  await autre.close();
  await page.bringToFront();

  // Arrêtée : le texte disparaît, et le focus qui y était va à la conversation.
  await envoyerLeMessage(page, 'Et les autres carnets ?');
  await kabiri.attendreSession(2);
  expect(argument(2, '--resume')).toBe(argument(1, '--session-id'));
  kabiri.ecrireTexte(2, 'Début arrêté, voir [ici](https://ici.test/).', { bloc: true });
  await reponse.getByRole('link', { name: 'ici' }).focus();
  expect((await poster(context, { action: 'arreter', discussion: id })).ok()).toBe(true);
  const moi = deMoi(page).last();
  await expect(pastilleDe(moi)).toHaveText('Arrêté');
  await expect(moi.locator('.suite p')).toHaveText('Tu as arrêté la réponse.');
  await expect(page.getByText('Début arrêté')).toHaveCount(0);
  await expect(zoneDe(page)).toBeFocused();

  // Renvoyé : l'ancien texte ne revient pas. En erreur, même chose qu'à l'arrêt.
  await bouton(page, 'Renvoyer').click();
  await kabiri.attendreSession(3);
  await expect(attente).toBeVisible();
  await expect(page.getByText('Début arrêté')).toHaveCount(0);
  kabiri.ecrireTexte(3, 'Début en erreur, voir [là](https://la.test/).', { bloc: true });
  await expect(reponse).toHaveText('Début en erreur, voir là (la.test).', vite);
  await reponse.getByRole('link', { name: 'là' }).focus();
  await repondreErreur(3, 'jeton refusé.');
  await expect(pastilleDe(moi)).toHaveText('Sans réponse');
  await expect(bouton(page, 'Renvoyer')).toBeEnabled();
  await expect(page.getByText('Début en erreur')).toHaveCount(0);
  await expect(zoneDe(page)).toBeFocused();

  // Aucun paragraphe lu n'est dans la réponse finale : le fil ne défile pas.
  await bouton(page, 'Renvoyer').click();
  await kabiri.attendreSession(4);
  const lignes = (mot) => Array.from({ length: 40 }, (_, i) => `${mot} ${i}.`).join('\n\n');
  kabiri.ecrireTexte(4, lignes('Brouillon'), { bloc: true });
  await expect(reponse.locator('p')).toHaveCount(40, vite);
  await zoneDe(page).evaluate((zone) => {
    zone.scrollTop = zone.scrollHeight - zone.clientHeight - 300;
  });
  await expect(allerEnBas(page)).toBeVisible();
  const position = await positionDe(page);
  // La saisie, son curseur et le focus restent aussi à la fin.
  await champ.fill('La suite');
  await champ.focus();
  await champ.evaluate((e) => e.setSelectionRange(2, 2));
  await repondre(4, lignes('Définitif'), 0.2);
  await expect(heure).toHaveCount(1, vite);
  expect(await positionDe(page)).toBe(position);
  await intacte();

  // La réponse finale n'a plus le lien qui a le focus : il va à la conversation.
  await envoyerLeMessage(page, 'Sans le lien ?');
  await kabiri.attendreSession(5);
  kabiri.ecrireTexte(5, 'Voir [ceci](https://ceci.test/).', { bloc: true });
  await reponse.getByRole('link', { name: 'ceci' }).focus();
  await repondre(5, 'Plus aucun lien.', 0.3);
  await expect(reponse).toHaveText('Plus aucun lien.', vite);
  await expect(zoneDe(page)).toBeFocused();

  // Kabiri arrêté : le texte déjà reçu reste lisible.
  await envoyerLeMessage(page, 'Encore ?');
  await kabiri.attendreSession(6);
  kabiri.ecrireTexte(6, 'Déjà reçu.', { bloc: true });
  await expect(reponse).toHaveText('Déjà reçu.', vite);
  await kabiri.couper();
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(arreter).toBeDisabled();
  await expect(reponse).toHaveText('Déjà reçu.');
});

test('REQ070_AC9_REQ064_AC4_AC5_AC9_AC13_AC14 : le début du message, puis le titre reçu', async ({ page, context }) => {
  livrer();
  writeFileSync(join(kabiri.titre, 'attendre'), '');
  await page.setViewportSize({ width: 1280, height: 400 });
  await page.goto(`${kabiri.adresse}/#/discussion`);
  const autre = await context.newPage();
  await autre.goto(`${kabiri.adresse}/#/discussion`);
  await expect(titreDe(autre)).toHaveText('Nouvelle discussion');

  // En attendant le titre : le début du premier message, sur une ligne, la balise en texte.
  await envoyerLeMessage(page, 'Partager <b>une  recette</b>\n\navec   mes amis, sans créer de compte ?');
  await aller(autre, await idRecu(page));
  const debut = 'Partager <b>une recette</b> avec mes amis, sans…';
  for (const vue of [page, autre]) {
    await expect(titreDe(vue)).toHaveText(debut, { useInnerText: true });
    await expect(titreDe(vue).locator('*')).toHaveCount(0);
  }
  await repondre(1, Array.from({ length: 30 }, (_, i) => `- Point ${i}`).join('\n'), 0.1);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");

  // Une saisie en cours, le focus et une page défilée.
  const champ = champDe(page);
  await champ.fill('La suite');
  await champ.evaluate((e) => e.setSelectionRange(2, 2));
  await page.evaluate(() => scrollTo(0, 150));
  const avant = await page.evaluate(() => scrollY);
  expect(avant).toBeGreaterThan(0);
  const onglet = await page.title();
  const noeud = await titreDe(page).elementHandle();
  // Le fil, plus haut que sa zone, est en bas.
  expect(await positionDe(page)).toBeGreaterThan(0);
  await enBas(page);

  await expect.poll(() => existsSync(join(kabiri.titre, 'pid')), { message: 'titre demandé' }).toBe(true);
  writeFileSync(join(kabiri.titre, 'titre'), 'Partager une recette sans créer de compte\n');
  writeFileSync(join(kabiri.titre, 'fin'), '');
  const recu = 'Partager une recette sans créer de compte';
  await Promise.all(
    [page, autre].map((vue) => expect(titreDe(vue)).toHaveText(recu, { timeout: 2000 })),
  );

  expect(await titreDe(page).evaluate((actuel, ancien) => actuel === ancien, noeud)).toBe(true);
  expect(await titreDe(page).evaluate((e) => e.closest('[aria-live], [role="status"], [role="alert"]'))).toBeNull();
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  await expect(page).toHaveTitle(onglet);
  await expect(champ).toHaveValue('La suite');
  await expect(champ).toBeFocused();
  expect(await champ.evaluate((e) => e.selectionStart)).toBe(2);
  expect(await page.evaluate(() => scrollY)).toBe(avant);
  await enBas(page);
  // La saisie plus haute, puis la fenêtre redimensionnée : toujours en bas.
  await champ.evaluate((e) => {
    e.style.height = '150px';
  });
  await enBas(page);
  for (const [width, height] of [
    [390, 844],
    [1280, 720],
  ]) {
    await page.setViewportSize({ width, height });
    await enBas(page);
  }
});

test('REQ053_AC11_AC20_AC21 REQ055_AC8_AC12_AC21 REQ064_AC12 REQ065_AC5_AC6_AC12_AC23 : sans produit livré, puis repartir d’une adresse perdue et d’un fil illisible (P-019)', async ({
  page,
  context,
}) => {
  await page.goto(`${kabiri.adresse}/#/discussion`);
  await expect(page.getByRole('heading', { name: 'Pas encore de produit à discuter' })).toBeVisible();
  await expect(
    page.getByText(
      "L'agent te conseille d'après ton projet. Il faut donc d'abord un premier produit livré. Pour partir d'une idée, commence par l'atelier.",
    ),
  ).toBeVisible();
  await expect(page.getByRole('textbox')).toHaveCount(0);
  await expect(bouton(page, 'Envoyer')).toHaveCount(0);
  const refuse = await poster(context, { action: 'envoyer', discussion: 'nouvelle', texte: 'Une idée' });
  expect(refuse.status()).toBe(400);
  expect((await refuse.json()).erreur).toBe(
    "Message non envoyé : il n'y a pas encore de produit livré. Commence par l'atelier.",
  );
  await bouton(page, "Ouvrir l'Atelier").click();
  await expect(page).toHaveURL(/#\/atelier$/);

  livrer();
  // Le fil d'avant, puis celui d'une autre discussion, au nom le plus long.
  const avis = page.getByRole('alert').filter({ hasText: 'illisible' });
  const nouvelle = avis.getByRole('button', { name: 'Nouvelle discussion' });
  const envoyer = bouton(page, 'Envoyer');
  const abimes = ['premiere', 'a'.repeat(64)];
  for (const id of abimes) {
    const fil = filDeId(id);
    kabiri.ecrire(fil, '{ abîmé');
    await page.goto(`${kabiri.adresse}/#/discussion/${id}`);
    await expect(avis.locator('span')).toHaveText(
      `Le fil de la discussion est illisible. Kabiri ne touche pas au fichier .kabiri/${fil}. Répare-le pour retrouver ce fil, ou commence une nouvelle discussion : le fichier restera en place.`,
    );
    await expect(avis.locator('b')).toHaveText('Le fil de la discussion est illisible.');
    await expect(titreDe(page)).toHaveText('Discussion');
    await expect(bouton(page, 'Nouvelle discussion')).toHaveCount(1);
    await expect(envoyer).toHaveAttribute('disabled', '');
    await expect(envoyer).toHaveAccessibleDescription('Le fil est illisible : aucun message ne peut partir.');
    await expect(cout(page)).toBeHidden();
    await expect(filDe(page)).toHaveCount(0);
    // La zone reste, vide : la saisie est toujours en bas.
    await expect(zoneDe(page)).toBeVisible();
    await expect(zoneDe(page)).toHaveText('', { useInnerText: true });
    expect(await yDe(page.locator('.collee'))).toBeGreaterThanOrEqual(
      (await yDe(zoneDe(page))) + (await zoneDe(page).boundingBox()).height,
    );
    expect((await poster(context, { action: 'envoyer', discussion: id, texte: 'Une idée' })).status()).toBe(400);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 720 });
      await expect(nouvelle).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth), `${width} px`).toBe(width);
    }

    await cliquerSansConfirmation(page, nouvelle);
    await expect(page).toHaveURL(NOUVELLE);
    await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
    await expect(avis).toHaveCount(0);
    await expect(cout(page)).toHaveText('Coût estimé de la discussion : 0,00 €');
    await expect(envoyer).toBeEnabled();
    await expect(champDe(page)).toBeFocused();
    // Le fichier illisible reste tel quel.
    expect(readFileSync(enMemoire(fil), 'utf8')).toBe('{ abîmé');
  }

  // Dans la liste, signalées ; aucune lisible : `#/discussion` n'en ouvre pas, le fil est vide.
  const liste = historiqueDe(page).getByRole('link');
  await expect(liste).toHaveText(['DiscussionIllisible', 'DiscussionIllisible']);
  await page.goto(`${kabiri.adresse}/#/discussion`);
  await expect(page).toHaveURL(NOUVELLE);
  await expect(titreDe(page)).toHaveText('Nouvelle discussion');

  // Une lisible à côté d'elles s'ouvre, se continue et garde son titre.
  const lisible = 'b'.repeat(64);
  kabiri.ecrire(filDeId(lisible), {
    titre: 'Trier par saison',
    session: '00000000-0000-4000-8000-000000000000',
    cout_anterieur: 0,
    cout_session: 0,
    messages: [echangeEcrit('a', 'Comment trier ?', 'Par mois.')],
  });
  await expect(ligneDe(page, 'Trier par saison')).toBeVisible();
  await page.goto(`${kabiri.adresse}/#/discussion`);
  await expect(page).toHaveURL(new RegExp(`#/discussion/${lisible}$`));
  await expect(titreDe(page)).toHaveText('Trier par saison');
  await envoyerLeMessage(page, 'Et les fruits ?');
  await repondre(1, 'Aussi.', 0.1);
  await expect(agents(page).last().locator('.texte-md')).toHaveText('Aussi.');

  // Une adresse qui ne mène à rien : dite, sans champ ; rien n'est créé, la liste reste utilisable.
  const fils = () => readdirSync(enMemoire('factory/suivis/discussions')).sort();
  const avant = fils();
  const envois = [];
  page.on('request', (r) => r.method() === 'POST' && envois.push(r.url()));
  for (const perdue of ['c'.repeat(64), '..%2F..%2Fplan']) {
    await aller(page, perdue);
    const carte = page.locator('.discussion [role="alert"]');
    await expect(carte.getByRole('heading', { level: 2 })).toHaveText('Discussion introuvable');
    await expect(carte.locator('p')).toHaveText(
      "Aucune discussion n'a cette adresse. Choisis-en une dans « Historique », ou commence une nouvelle discussion.",
    );
    await expect(carte.getByRole('button', { name: 'Nouvelle discussion' })).toBeEnabled();
    await expect(page.getByRole('textbox')).toHaveCount(0);
    await expect(envoyer).toHaveCount(0);
    await expect(filDe(page)).toHaveCount(0);
    // Sans saisie, la liste n'a rien à laisser sous elle.
    await expect(page.locator('html')).toHaveCSS('--h-saisie', '0px');
    await expect(historiqueDe(page).locator('[aria-current]')).toHaveCount(0);
    await ligneDe(page, 'Trier par saison').click();
    await expect(deMoi(page)).toHaveCount(2);
    await page.goBack();
    await cliquerSansConfirmation(page, bouton(page, 'Nouvelle discussion'));
    await expect(page).toHaveURL(NOUVELLE);
    await expect(champDe(page)).toBeFocused();
  }
  expect(fils()).toEqual(avant);
  expect(envois).toEqual([]);
});

test('REQ053_AC3_AC6_AC8_AC16_AC17_AC18_AC26_AC30_AC31_AC32 REQ010_AC1_AC27 REQ070_AC3_AC10 : question, arrêt, renvoi et erreur (P-018)', async ({
  page,
  context,
}) => {
  // Un ticket en cours : sa session est la première, l'arrêt ne doit pas la toucher.
  await kabiri.arreter();
  kabiri = await lancerTraitement(context, 'Exporter en PDF');
  livrer();
  await context.grantPermissions(['notifications']);
  await page.addInitScript(espionner);
  await page.addInitScript(ecouterSons);
  const envois = [];
  page.on('request', (r) => r.method() === 'POST' && envois.push(r.postDataJSON()));
  await page.goto(`${kabiri.adresse}/#/discussion`);
  const champ = champDe(page);
  const envoyer = bouton(page, 'Envoyer');
  const arreter = bouton(page, 'Arrêter la réponse');
  const renvoyer = bouton(page, 'Renvoyer');
  await expect(champ).toBeVisible();
  const titre = await page.title();
  expect(titre).toBe('recettes');
  // Ni notification, ni toast, ni avis, ni titre changé, et `sons` sons en tout.
  const rienNAnnonce = async (sons) => {
    expect(await annonces(page)).toEqual([]);
    expect(await page.evaluate(() => window.sons.length)).toBe(sons);
    await expect(page.locator('.toast')).toHaveCount(0);
    await expect(page.locator('.avis')).toHaveCount(0);
    await expect(page).toHaveTitle(titre);
  };

  // Sans question : pas de zone, et le champ a sa forme ordinaire.
  const questions = questionsDe(page);
  await expect(questions).toHaveCount(0);
  const hauteurDuChamp = async () => (await champ.boundingBox()).height;
  const ordinaire = await hauteurDuChamp();
  expect(ordinaire).toBeGreaterThan(44);

  // La question arrive pendant qu'un message s'écrit : au-dessus de la saisie, sans option cochée.
  const lignes = Array.from({ length: 30 }, (_, i) => `Détail ${i}`);
  await envoyerLeMessage(page, ['Combien de temps doit-il marcher ?', ...lignes].join('\n'));
  await kabiri.attendreSession(2);
  await expect(agents(page).getByText(ATTENTE)).toBeVisible();
  const ecrit = 'Un message\nen cours';
  await champ.fill(ecrit);
  await champ.evaluate((e) => e.setSelectionRange(3, 3));
  const durée = question('Durée du lien', 'À qui comptes-tu envoyer ces liens ?', 'À des proches', 'À tous');
  const decision = demander(durée);
  const carte = questions.getByRole('group', { name: 'Durée du lien' });
  await expect(carte.getByText(durée.question)).toBeVisible();
  for (const { label, description } of durée.options) {
    await expect(carte.getByRole('radio', { name: label })).not.toBeChecked();
    await expect(carte.getByText(description)).toBeVisible();
  }
  await expect(carte.getByRole('textbox', { name: 'Autre réponse ou précisions' })).toBeEditable();
  const repondreIci = questions.getByRole('button', { name: 'Envoyer la réponse' });
  await expect(repondreIci).toBeEnabled();
  // Une section, entre la conversation et la saisie, hors de la zone qui défile ; rien dans le fil.
  expect(
    await questions.evaluate((e) => [
      e.tagName,
      e.previousElementSibling.querySelector('[aria-label="Conversation"]') !== null,
      e.nextElementSibling.classList.contains('collee'),
      e.closest('section[aria-label="Conversation"]'),
    ]),
  ).toEqual(['SECTION', true, true, null]);
  await expect(agents(page)).toHaveCount(0);
  await expect(filDe(page).getByRole('radio')).toHaveCount(0);
  await expect(page.getByText(ATTENTE)).toHaveCount(0);
  await expect(champ).toBeFocused();
  await expect(champ).toHaveValue(ecrit);
  expect(await champ.evaluate((e) => [e.selectionStart, e.selectionEnd])).toEqual([3, 3]);
  expect(await hauteurDuChamp()).toBe(44);
  await enBas(page);
  await expect(ligneEtat(page)).toHaveText(QUESTION);
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(envoyer).toHaveAccessibleDescription(QUESTION);
  await expect(arreter).toBeEnabled();
  // Le son, une fois, et rien d'autre.
  await expect.poll(() => page.evaluate(() => window.sons.length)).toBe(1);
  await rienNAnnonce(1);
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Développement' })).toBeVisible();
  await rienNAnnonce(1);
  await page.getByRole('link', { name: 'Discussion', exact: true }).click();
  await expect(carte).toBeVisible();

  // Au clavier : « Nouvelle discussion », la conversation, la question, puis le champ.
  await bouton(page, 'Nouvelle discussion').focus();
  await page.keyboard.press('Tab');
  await expect(zoneDe(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(carte.getByRole('radio', { name: 'À des proches' })).toBeFocused();
  await repondreIci.focus();
  await page.keyboard.press('Tab');
  await expect(champ).toBeFocused();
  // Remonté, « Aller en bas » est entre la conversation et la question.
  await remonter(page);
  await allerEnBas(page).focus();
  await page.keyboard.press('Tab');
  await expect(carte.getByRole('radio', { name: 'À des proches' })).toBeFocused();
  await defiler(page, 100000);
  await enBas(page);

  // Sans réponse : l'erreur sous la question, le focus sur la première option, rien ne part.
  envois.length = 0;
  await repondreIci.click();
  await expect(carte.getByRole('alert')).toHaveText(
    'Choisis une réponse, ou écris la tienne : « Durée du lien ».',
  );
  await expect(carte.getByRole('radio', { name: 'À des proches' })).toBeFocused();
  await expect(carte.getByRole('radio', { name: 'À des proches' })).toBeInViewport({ ratio: 1 });
  expect(envois).toEqual([]);

  // Refusée : « Envoi… » et le formulaire inactif, puis l'erreur sous le bouton, les choix gardés.
  await carte.getByRole('radio', { name: 'À des proches' }).check();
  let refuser;
  await page.route('**/api/discussion', async (route) => {
    await new Promise((resoudre) => {
      refuser = resoudre;
    });
    await route.fulfill({ status: 409, json: { erreur: 'Réponse refusée.' } });
  });
  await repondreIci.click();
  const envoiEnCours = questions.getByRole('button', { name: 'Envoi…' });
  await expect(envoiEnCours).toBeDisabled();
  // Un dessin de plus ne rend pas la main.
  await page.setViewportSize({ width: 1281, height: 720 });
  await dessin(page);
  await expect(carte.getByRole('radio', { name: 'À tous' })).toBeDisabled();
  await expect(carte.getByRole('textbox')).toBeDisabled();
  refuser();
  const refus = questions.locator('.actions').getByRole('alert');
  await expect(refus).toHaveText('Réponse refusée.');
  expect(await yDe(refus)).toBeGreaterThanOrEqual((await yDe(repondreIci)) + (await repondreIci.boundingBox()).height);
  await expect(repondreIci).toBeFocused();
  await expect(carte.getByRole('radio', { name: 'À des proches' })).toBeChecked();
  await expect(carte.getByRole('radio', { name: 'À tous' })).toBeEnabled();
  await page.unroute('**/api/discussion');

  // Répondue : la réponse arrive à l'agent, qui continue ; la question rejoint le fil.
  await repondreIci.click();
  expect((await decision).updatedInput.answers).toEqual({ [durée.question]: 'À des proches' });
  const finie = agents(page).first();
  await expect(finie.locator('.repondu')).toHaveText([
    'Durée du lien',
    durée.question,
    'Ta réponse : À des proches',
  ]);
  await expect(questions).toHaveCount(0);
  await expect(page.getByRole('radio')).toHaveCount(0);
  await expect(pastilleDe(finie)).toHaveText('Question');
  await expect(pastilleDe(finie)).toHaveClass('pastille-s');
  await expect(agents(page).last().getByText(ATTENTE)).toBeVisible();
  await expect(zoneDe(page)).toBeFocused();
  await enBas(page);
  expect(await hauteurDuChamp()).toBe(ordinaire);
  await expect(champ).toHaveValue(ecrit);
  await expect(ligneEtat(page)).toHaveText(SUITE);
  await repondre(2, 'Trente jours.', 0.1);
  await expect(agents(page).last().locator('.texte-md')).toHaveText('Trente jours.');
  await expect(finie).toContainText('Ta réponse : À des proches');
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");

  // Arrêtée pendant une question à deux sujets.
  await envoyerLeMessage(page, 'Regarde les autres carnets.');
  await kabiri.attendreSession(3);
  demander(question('Carnets', 'Lesquels ?', 'Les libres'), question('Pays', 'Où ?', 'En France'));
  await expect(questions.getByRole('button', { name: 'Envoyer les réponses' })).toBeEnabled();
  const numero = (rang, nom) => Number(readFileSync(kabiri.session(rang, nom), 'utf8'));
  const vivant = (pid) => existsSync(`/proc/${pid}`);
  const arretes = [numero(3, 'pid'), numero(3, 'enfant')];
  const autres = [numero(1, 'pid'), numero(1, 'enfant')];
  let lacher;
  await page.route('**/api/discussion', async (route) => {
    await new Promise((resoudre) => {
      lacher = resoudre;
    });
    await route.continue();
  });
  // Le focus dans le formulaire quand l'arrêt le retire : il va à la conversation. Le clic est
  // donné par programme, pour ne pas prendre ce focus.
  await arreter.dispatchEvent('click');
  await expect(bouton(page, 'Arrêt en cours…')).toBeDisabled();
  await questions.getByRole('radio', { name: 'Les libres' }).focus();
  lacher();
  const moi = deMoi(page).last();
  await expect(pastilleDe(moi)).toHaveText('Arrêté');
  await page.unroute('**/api/discussion');
  await expect(pastilleDe(moi)).toHaveClass('pastille-s');
  await expect(moi.locator('.suite p')).toHaveText('Tu as arrêté la réponse.');
  await expect(renvoyer).toHaveCount(1);
  await expect(renvoyer).toHaveAccessibleDescription('Tu as arrêté la réponse.');
  await expect(agents(page).last().locator('.repondu')).toHaveText([
    'Carnets',
    'Lesquels ?',
    'Sans réponse',
    'Pays',
    'Où ?',
    'Sans réponse',
  ]);
  await expect(questions).toHaveCount(0);
  await expect(zoneDe(page)).toBeFocused();
  await expect(arreter).toHaveCount(0);
  await expect(ligneEtat(page)).toHaveText(SANS_REPONSE);
  for (const pid of arretes) await expect.poll(() => vivant(pid), { message: `processus ${pid}` }).toBe(false);
  expect(autres.map(vivant)).toEqual([true, true]);

  // Renvoyé : le même message, le fil replacé en bas ; la saisie en cours reste.
  await champ.fill('En cours de saisie');
  await remonter(page);
  // Hors de la zone remontée, le bouton est atteint par programme : un clic la ferait défiler.
  await renvoyer.dispatchEvent('click');
  await expect(agents(page).last().getByText(ATTENTE)).toBeVisible();
  await expect(renvoyer).toHaveCount(0);
  await expect(pastilleDe(moi)).toHaveCount(0);
  await expect(deMoi(page)).toHaveCount(2);
  await enBas(page);
  await expect(champ).toHaveValue('En cours de saisie');

  // La limite de Claude Code : la cause est écrite, « Renvoyer » reste possible.
  await repondreErreur(4, "limite d'usage atteinte.");
  await expect(pastilleDe(moi)).toHaveText('Sans réponse');
  await expect(pastilleDe(moi)).toHaveClass('pastille-s critique');
  await expect(moi.locator('.suite p')).toHaveText(
    "Claude Code a rendu une erreur : limite d'usage atteinte.",
  );
  await expect(renvoyer).toBeEnabled();
  await expect(ligneEtat(page)).toHaveText(SANS_REPONSE);

  // Un autre message à la place : l'ancien garde sa pastille, sans bouton.
  await envoyerLeMessage(page, 'Et sinon ?');
  await expect(deMoi(page)).toHaveCount(3);
  await expect(pastilleDe(deMoi(page).nth(1))).toHaveText('Sans réponse');
  await expect(renvoyer).toHaveCount(0);
  await repondre(5, 'Rien de plus.', 0.2);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  // Deux questions posées, deux sons ; les réponses d'ici n'en ont pas donné.
  await rienNAnnonce(2);

  // Témoin : la question d'un ticket, elle, est annoncée.
  kabiri.demander('1', 'AskUserQuestion', { questions: [{ question: 'Quelle base ?' }] });
  await expect
    .poll(() => annonces(page))
    .toEqual([['#1 te pose une question', 'Quelle base ?']]);
  expect(await page.evaluate(() => window.sons.length)).toBe(3);
});

test('REQ070_AC4_REQ055_AC3_AC7_AC10_AC11_AC13 REQ065_AC7_AC17_AC24 REQ053_AC25_AC28_AC31 : deux pages, Kabiri coupé puis relancé', async ({ page, context }) => {
  livrer();
  const autre = await context.newPage();
  await autre.setViewportSize({ width: 900, height: 500 });
  for (const p of [page, autre]) await p.goto(`${kabiri.adresse}/#/discussion`);
  const vite = { timeout: 2000 };
  await autre.evaluate(() => {
    window.sansRechargement = true;
  });
  // Derrière, une page attend 2 s à chaque clic : celle où l'on clique passe devant.
  await page.bringToFront();
  // La discussion commencée sur une page entre dans la liste de l'autre, sans la déplacer.
  await envoyerLeMessage(page, 'Un');
  const id = await idRecu(page);
  await expect(historiqueDe(autre).getByRole('link')).toHaveCount(1, vite);
  await expect(autre).toHaveURL(NOUVELLE);
  await expect(filDe(autre)).toHaveCount(0);
  await autre.bringToFront();
  await historiqueDe(autre).getByRole('link').click();
  await expect(deMoi(autre)).toContainText('Un', vite);
  // En commencer une sur la première ne change pas la seconde.
  await page.bringToFront();
  await bouton(page, 'Nouvelle discussion').click();
  await expect(page).toHaveURL(NOUVELLE);
  await expect(filDe(page)).toHaveCount(0);
  await expect(deMoi(autre)).toContainText('Un');
  expect(idDe(autre)).toBe(id);
  await aller(page, id);
  const saisie = champDe(autre);
  await saisie.fill('Saisie de la seconde page');
  await saisie.focus();
  const intacte = async () => {
    await expect(saisie).toHaveValue('Saisie de la seconde page');
    await expect(saisie).toBeFocused();
  };

  // Un changement du fil apparaît sur l'autre page, sans recharger.
  await kabiri.attendreSession(1);
  const premiere = demander(question('Premier', 'Un premier choix ?', 'Oui'));
  await expect(groupe(autre, 'Premier')).toBeVisible(vite);
  demander(question('Second', 'Un second choix ?', 'Non'));
  const second = groupe(autre, 'Second');
  await expect(second).toBeVisible(vite);
  await autre.bringToFront();
  await second.getByRole('radio', { name: 'Non' }).check();
  await second.getByRole('textbox').fill('Ma précision');
  await saisie.focus();
  // Répondue sur l'autre page : le focus, ailleurs, ne bouge pas ; les choix d'ici restent.
  await page.bringToFront();
  await groupe(page, 'Premier').getByRole('radio', { name: 'Oui' }).check();
  await questionsDe(page)
    .locator('form')
    .filter({ has: groupe(page, 'Premier') })
    .getByRole('button', { name: 'Envoyer la réponse' })
    .click();
  await premiere;
  await expect(agents(autre).first()).toContainText('Ta réponse : Oui', vite);
  await expect(groupe(autre, 'Premier')).toHaveCount(0);
  await expect(second.getByRole('radio', { name: 'Non' })).toBeChecked();
  await expect(second.getByRole('textbox')).toHaveValue('Ma précision');
  // Le fil était en bas : il le reste.
  await enBas(autre);
  await intacte();
  // Répondue sur l'autre page, le focus dans son formulaire : il va à la conversation.
  await second.getByRole('radio', { name: 'Non' }).focus();
  await groupe(page, 'Second').getByRole('radio', { name: 'Non' }).check();
  await questionsDe(page).getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(questionsDe(autre)).toHaveCount(0, vite);
  await expect(zoneDe(autre)).toBeFocused();

  // La réponse reçue : ni le défilement, ni la saisie, ni la sélection ne bougent.
  await deMoi(autre).locator('.texte').evaluate((e) => getSelection().selectAllChildren(e));
  await defiler(autre, 60);
  await expect(allerEnBas(autre)).toBeVisible();
  const avantLaReponse = await positionDe(autre);
  await repondre(1, Array.from({ length: 30 }, (_, i) => `- Point ${i}`).join('\n'), 0.1);
  await expect(agents(autre).last().getByRole('listitem')).toHaveCount(30, vite);
  expect(await positionDe(autre)).toBe(avantLaReponse);
  expect(await autre.evaluate(() => getSelection().toString())).toBe('Un');
  await expect(saisie).toHaveValue('Saisie de la seconde page');
  expect(await autre.evaluate(() => window.sansRechargement)).toBe(true);
  // Restée devant, elle ferait brider la première : chaque clic y attendrait 2 s.
  await autre.close();

  // Kabiri coupé pendant une réponse : le fil reste, le champ aussi, le reste est inactif.
  const champ = champDe(page);
  const envoyer = bouton(page, 'Envoyer');
  const nouvelle = bouton(page, 'Nouvelle discussion');
  const arreter = bouton(page, 'Arrêter la réponse');
  const renvoyer = bouton(page, 'Renvoyer');
  await envoyerLeMessage(page, 'Deux');
  await kabiri.attendreSession(2);
  await expect(page.getByText(ATTENTE)).toBeVisible();
  await kabiri.couper();
  await expect(page.getByText(ATTENTE)).toHaveCount(0);
  await attribut(envoyer, arreter, nouvelle);
  await expect(deMoi(page)).toHaveCount(2);
  await expect(agents(page).filter({ hasText: 'Point 29' })).toBeVisible();
  await champ.fill('Écrit pendant la coupure');

  // Relancé : « Interrompu », renvoyable ; puis de nouveau coupé, « Renvoyer » est inactif.
  await kabiri.relancer();
  const moi = deMoi(page).last();
  await expect(pastilleDe(moi)).toHaveText('Interrompu');
  await expect(pastilleDe(moi)).toHaveClass('pastille-s majeure');
  await expect(moi.locator('.suite p')).toHaveText("Kabiri s'est arrêté pendant la réponse.");
  await expect(renvoyer).toBeEnabled();
  await expect(nouvelle).toBeEnabled();
  await expect(champ).toHaveValue('Écrit pendant la coupure');
  await kabiri.couper();
  await attribut(envoyer, renvoyer, nouvelle);
  await kabiri.relancer();
  await expect(renvoyer).toBeEnabled();

  // Renvoyé, le message n'est pas en double ; coupé pendant une question.
  await renvoyer.click();
  await kabiri.attendreSession(3);
  await expect(deMoi(page)).toHaveCount(2);
  expect(JSON.parse(fichier(page)).messages.map((m) => m.texte)).toEqual(['Un', 'Deux']);
  // Remonté dans le fil quand la question arrive : ce qu'on lit ne bouge pas, et le fil défile.
  await remonter(page);
  await defiler(page, 40);
  const repere = deMoi(page).first();
  const avantLaQuestion = await yDe(repere);
  demander(question('Troisième', 'Encore un ?', 'Peut-être'));
  const carte = groupe(page, 'Troisième');
  await expect(carte).toBeVisible();
  expect(Math.abs((await yDe(repere)) - avantLaQuestion)).toBeLessThanOrEqual(1);
  await defiler(page, 100);
  expect(await positionDe(page)).toBe(100);
  await carte.getByRole('radio', { name: 'Peut-être' }).check();
  const repondreIci = bouton(page, 'Envoyer la réponse');
  await kabiri.couper();
  await expect(repondreIci).toBeDisabled();
  await attribut(envoyer, arreter, repondreIci, nouvelle);
  await expect(carte.getByRole('radio', { name: 'Peut-être' })).toBeDisabled();
  await expect(carte.getByRole('radio', { name: 'Peut-être' })).toBeChecked();
  await expect(carte.getByRole('textbox')).toBeDisabled();
  await expect(champ).toBeEditable();
  // Ses commandes inactives, la zone des questions s'atteint avec Tab.
  await expect(carte).toBeVisible();
  await zoneDe(page).focus();
  await page.keyboard.press('Tab');
  await expect(allerEnBas(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(questionsDe(page)).toBeFocused();
  await kabiri.relancer();
  await expect(pastilleDe(moi)).toHaveText('Interrompu');
  await expect(agents(page).last()).toContainText('Sans réponse');
  await expect(repondreIci).toHaveCount(0);

  // En erreur.
  await renvoyer.click();
  await repondreErreur(4, 'jeton refusé.');
  await expect(pastilleDe(moi)).toHaveText('Sans réponse');
  await expect(moi.locator('.suite p')).toHaveText('Claude Code a rendu une erreur : jeton refusé.');
  await expect(renvoyer).toBeEnabled();
  await expect(deMoi(page)).toHaveCount(2);

  // Une discussion jamais lue ici, qui répond : coupé, plus rien ne répond.
  const autreId = 'd'.repeat(64);
  const enCours = { ...echangeEcrit('z', 'Question delta', ''), etat: 'en-cours', reponse: null };
  kabiri.ecrire(filDeId(autreId), {
    titre: 'Delta',
    session: null,
    cout_anterieur: 0,
    cout_session: 0,
    messages: [enCours],
  });
  await expect(ligneEtat(page)).toHaveText(repondAilleurs('Delta'));
  await expect(renvoyer).toHaveAttribute('disabled', '');
  await kabiri.couper();
  await attribut(envoyer, renvoyer, nouvelle);
  await expect(ligneEtat(page)).toHaveText('');
  await expect(renvoyer).toHaveAccessibleDescription('Claude Code a rendu une erreur : jeton refusé.');

  // La liste reste lisible ; la discussion pas encore chargée le dit, sans le fil d'une autre.
  await expect(historiqueDe(page).getByRole('link')).toHaveText([/^Un/, /^Delta/]);
  await ligneDe(page, 'Delta').click();
  await expect(titreDe(page)).toHaveText('Delta');
  await expect(page.locator('.discussion').getByText(HORS_LIGNE)).toBeVisible();
  await expect(page.getByText('Chargement de la discussion…')).toHaveCount(0);
  await expect(filDe(page)).toHaveCount(0);
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(envoyer).toHaveAccessibleDescription(HORS_LIGNE);
  await expect(champ).toBeEditable();
  await kabiri.relancer();
  await expect(deMoi(page).locator('.texte')).toHaveText(['Question delta']);
  await expect(page.getByText(HORS_LIGNE)).toHaveCount(0);
  await expect(envoyer).toBeEnabled();
});

const propositionDe = (page) => page.getByRole('region', { name: 'Proposition de tickets' });
const titresDe = (page) => propositionDe(page).locator('summary');
const ouverts = (page) => propositionDe(page).locator('details[open]');
const demandes = (...titres) => titres.map((titre) => ({ titre, texte: `But : ${titre}.` }));
const proposer = async (...liste) => {
  const resultat = await kabiri.proposer({ besoin: 'Partager une recette.', demandes: liste });
  expect(resultat.isError ?? false, resultat.content[0].text).toBe(false);
};
const REMPLACEE = 'Nouvelle proposition. Elle remplace la précédente. Tes retouches sont perdues.';

test('REQ056_AC1_AC11_AC12_AC13_REQ070_AC3_REQ053_AC18_AC20_REQ057_AC2_AC3_AC9_AC10_AC11 : proposition et retouches (P-020)', async ({
  page,
  context,
}) => {
  livrer();
  await page.setViewportSize({ width: 1280, height: 500 });
  const autre = await context.newPage();
  for (const p of [autre, page]) await p.goto(`${kabiri.adresse}/#/discussion`);
  // Devant, la seconde page ralentirait chaque clic de la première.
  await page.bringToFront();
  const champ = champDe(page);
  const carte = propositionDe(page);
  const titres = titresDe(page);
  const enTete = carte.getByRole('heading', { level: 2 });
  const nouvelle = bouton(page, 'Nouvelle discussion');
  const avis = carte.locator('.avis');
  await expect(champ).toBeVisible();
  const titre = await page.title();
  expect(titre).toBe('recettes');
  const place = () => page.evaluate(() => scrollY);

  // Reçue pendant la réponse, sans défiler ni prendre le focus du message en cours d'écriture.
  await envoyerLeMessage(page, "D'accord pour le lien secret. Prépare les tickets.");
  await kabiri.attendreSession(1);
  await aller(autre, await idRecu(page));
  await champ.fill('Un message en cours');
  await champ.evaluate((e) => e.setSelectionRange(3, 3));
  await page.evaluate(() => scrollTo(0, 40));
  expect(await place()).toBe(40);
  const texte = 'But : partager.\n\nExemple : <b>gras</b>\nHors périmètre : rien.';
  const quatre = demandes('Créer un lien secret', 'Ouvrir le lien', 'Retirer un lien secret', 'Image');
  quatre[0].texte = texte;
  await proposer(...quatre);
  await expect(enTete).toHaveText('4 tickets proposés');
  await expect(ligneEtat(page)).toHaveText(
    "L'agent propose 4 tickets, sous le fil. Tu pourras envoyer la suite après sa réponse.",
  );
  expect(await place()).toBe(40);
  await expect(champ).toBeFocused();
  await expect(champ).toHaveValue('Un message en cours');
  expect(await champ.evaluate((e) => e.selectionStart)).toBe(3);

  // Sous le fil et avant la saisie, sans vide réservé entre les deux ; titres numérotés, fermés.
  expect(
    await carte.evaluate((e) => [
      e.previousElementSibling?.getAttribute('aria-label'),
      e.nextElementSibling,
      e.closest('section[aria-label="Conversation"]') !== null,
    ]),
  ).toEqual(['Fil de la discussion', null, true]);
  expect(await yDe(carte)).toBeLessThan(await yDe(page.locator('.collee')));
  // Le fil était en bas : il le reste.
  await enBas(page);
  const dernier = filDe(page).locator('.echange').last();
  await expect(dernier).toHaveCSS('min-height', 'auto');
  const fin = await filDe(page).boundingBox();
  const haut = await carte.boundingBox();
  expect(Math.abs(haut.y - (fin.y + fin.height) - 24)).toBeLessThanOrEqual(1);
  const recus = ['1. Créer un lien secret', '2. Ouvrir le lien', '3. Retirer un lien secret', '4. Image'];
  await expect(titres).toHaveText(recus);
  await expect(ouverts(page)).toHaveCount(0);
  // Sur toutes les pages ouvertes.
  await expect(titresDe(autre)).toHaveText(recus);
  await expect(bouton(page, 'Créer les 4 tickets')).toBeEnabled();

  // Une question en attente garde sa phrase.
  const decision = demander(question('Durée', 'Combien de temps ?', 'Un mois'));
  await expect(ligneEtat(page)).toHaveText(QUESTION);
  await groupe(page, 'Durée').getByRole('radio', { name: 'Un mois' }).check();
  await bouton(page, 'Envoyer la réponse').click();
  await decision;
  await repondre(1, 'Voici quatre tickets.', 0.1);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu. Il propose 4 tickets, sous le fil.");
  await expect(page).toHaveTitle(titre);

  // Retouches : texte, retrait et ordre ; le texte est entier, une balise reste du texte.
  await titres.first().click();
  const texteDe = carte.getByRole('textbox', { name: 'Texte' });
  await expect(texteDe).toHaveValue(texte);
  await expect(carte.locator('b')).toHaveCount(0);
  await texteDe.fill('Mon texte');
  await confirmer(page, bouton(page, 'Retirer : Image'));
  await bouton(page, 'Monter : Retirer un lien secret').click();
  const retouches = ['1. Créer un lien secret', '2. Retirer un lien secret', '3. Ouvrir le lien'];
  await expect(titres).toHaveText(retouches);
  const gardees = async () => {
    await expect(titres).toHaveText(retouches);
    await expect(ouverts(page)).toHaveCount(1);
    await expect(texteDe).toHaveValue('Mon texte');
  };
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();
  await expect(carte).toHaveCount(0);
  await page.getByRole('link', { name: 'Discussion', exact: true }).click();
  await gardees();

  // Une réponse sans proposition : les retouches, le focus, le curseur et la place du champ
  // restent, pour qui est remonté jusqu'à lui.
  await envoyerLeMessage(page, 'Et les images ?');
  await kabiri.attendreSession(2);
  await expect(filDe(page).getByText(ATTENTE)).toBeVisible();
  await texteDe.evaluate((e) => {
    const conversation = e.closest('section[aria-label="Conversation"]');
    conversation.scrollTop += e.getBoundingClientRect().top - conversation.getBoundingClientRect().top - 8;
    e.focus({ preventScroll: true });
    e.setSelectionRange(2, 5);
  });
  await expect(allerEnBas(page)).toBeVisible();
  const avant = await yDe(texteDe);
  const haut2 = await positionDe(page);
  await repondre(2, Array.from({ length: 30 }, (_, i) => `- Point ${i}`).join('\n'), 0.2);
  await expect(filDe(page).locator('.texte-md li')).toHaveCount(30);
  expect(await positionDe(page)).toBeGreaterThan(haut2);
  expect(Math.abs((await yDe(texteDe)) - avant)).toBeLessThanOrEqual(1);
  await expect(texteDe).toBeFocused();
  expect(await texteDe.evaluate((e) => [e.selectionStart, e.selectionEnd])).toEqual([2, 5]);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  await gardees();

  // Remplacée après des retouches : l'avis, et le focus passe au titre de la nouvelle.
  await page.setViewportSize({ width: 1280, height: 500 });
  await envoyerLeMessage(page, "Finalement, le lien doit s'arrêter seul après 30 jours.");
  await kabiri.attendreSession(3);
  await texteDe.focus();
  await proposer(...demandes('Lien de 30 jours', 'Ouvrir le lien', 'Retirer un lien secret'));
  await expect(enTete).toHaveText('3 tickets proposés');
  await expect(enTete).toBeFocused();
  await expect(avis).toHaveText(REMPLACEE);
  await expect(ouverts(page)).toHaveCount(0);
  await expect(titres.first()).toHaveText('1. Lien de 30 jours');
  // L'autre page n'avait rien retouché.
  await expect(titresDe(autre).first()).toHaveText('1. Lien de 30 jours');
  await expect(autre.getByText(/^Nouvelle proposition/)).toHaveCount(0);
  // Restée devant, elle ferait brider la première : chaque clic y attendrait 2 s.
  await autre.close();
  await repondre(3, 'La liste est refaite.', 0.3);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu. Il propose 3 tickets, sous le fil.");
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();
  await page.getByRole('link', { name: 'Discussion', exact: true }).click();
  await expect(avis).toHaveText(REMPLACEE);

  // Une autre proposition, sans retouche : pas d'avis, et le focus ailleurs ne bouge pas.
  await envoyerLeMessage(page, 'Un seul ticket.');
  await kabiri.attendreSession(4);
  await champ.focus();
  await proposer(...demandes('Partager'));
  await expect(enTete).toHaveText('1 ticket proposé');
  await expect(avis).toHaveCount(0);
  await expect(champ).toBeFocused();
  await expect(ligneEtat(page)).toHaveText(
    "L'agent propose 1 ticket, sous le fil. Tu pourras envoyer la suite après sa réponse.",
  );
  await repondre(4, 'Un seul.', 0.4);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu. Il propose 1 ticket, sous le fil.");

  // Nouvelle discussion, proposition pas encore créée : un clic, elle et son avis disparaissent.
  const retoucher = async () => {
    await titres.first().click();
    await carte.getByRole('textbox', { name: 'Titre' }).fill('À moi');
  };
  await retoucher();
  await envoyerLeMessage(page, 'Encore.');
  await kabiri.attendreSession(5);
  await proposer(...demandes('Refait'));
  await expect(avis).toHaveText(REMPLACEE);
  await repondre(5, 'Refait.', 0.5);
  await expect(nouvelle).toBeEnabled();
  await retoucher();
  await champ.fill('Gardé');
  const ancienne = idDe(page);
  await cliquerSansConfirmation(page, nouvelle);
  await expect(carte).toHaveCount(0);
  await expect(avis).toHaveCount(0);
  await expect(champ).toBeFocused();
  await expect(champ).toHaveValue('');

  // Une autre discussion puis retour : les retouches et la saisie sont là.
  await aller(page, ancienne);
  await expect(titres).toHaveText(['1. À moi']);
  await expect(champ).toHaveValue('Gardé');

  // Remplacée pendant qu'on en montre une autre : l'avis attend le retour.
  const ailleurs = { action: 'envoyer', discussion: ancienne, texte: 'Ailleurs.' };
  expect((await poster(context, ailleurs)).ok()).toBe(true);
  await kabiri.attendreSession(6);
  await expect(deMoi(page).last()).toContainText('Ailleurs.');
  await aller(page, 'nouvelle');
  await expect(filDe(page)).toHaveCount(0);
  await proposer(...demandes('Pendant ce temps'));
  await repondre(6, 'Refait ailleurs.', 0.55);
  await expect(carte).toHaveCount(0);
  await expect(avis).toHaveCount(0);
  await aller(page, ancienne);
  await expect(titres).toHaveText(['1. Pendant ce temps']);
  await expect(avis).toHaveText(REMPLACEE);
  await aller(page, 'nouvelle');
  await expect(filDe(page)).toHaveCount(0);
  await expect(carte).toHaveCount(0);

  // Tickets créés : ils ne sont plus annoncés ni cités, et leur remplacement ne donne pas d'avis.
  await envoyerLeMessage(page, 'Prépare le ticket.');
  await kabiri.attendreSession(7);
  await proposer(...demandes('Créé'));
  await expect(enTete).toHaveText('1 ticket proposé');
  await expect(avis).toHaveCount(0);
  await retoucher();
  const discussion = await idRecu(page);
  const { id } = JSON.parse(fichier(page)).proposition;
  const corps = { action: 'creer', discussion, proposition: id, demandes: demandes('Créé') };
  const creation = await poster(context, corps);
  expect(creation.ok()).toBe(true);
  await expect(ligneEtat(page)).toHaveText(SUITE);
  await repondre(7, 'Fait.', 0.6);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  await envoyerLeMessage(page, 'La suite.');
  await kabiri.attendreSession(8);
  await proposer(...demandes('Après'));
  await expect(titres).toHaveText(['1. Après']);
  await expect(avis).toHaveCount(0);
  await repondre(8, 'Voilà.', 0.7);

  // Les retouches d'une discussion ne passent ni à l'écran ni dans les tickets d'une autre.
  await retoucher();
  await aller(page, ancienne);
  await expect(titres).toHaveText(['1. Pendant ce temps']);
  await bouton(page, 'Créer le ticket').click();
  await expect(lignesDe(page)).toHaveText(['#2 Pendant ce temps']);
  expect(titresEcrits()).toEqual(['Créé', 'Pendant ce temps']);
  await aller(page, discussion);
  await expect(titres).toHaveText(['1. À moi']);
});

// Un tour de la discussion : l'agent propose ces tickets puis répond.
async function tour(context, discussion, rang, ...titres) {
  const envoi = await poster(context, { action: 'envoyer', discussion, texte: `Tour ${rang}` });
  expect(envoi.ok()).toBe(true);
  await kabiri.attendreSession(rang);
  await proposer(...demandes(...titres));
  await repondre(rang, 'Voici les tickets.', 0.1 * rang);
  return (await envoi.json()).id;
}

// La prochaine requête de cette page vers `motif`, par défaut une action sur la discussion, attend
// `lacher` ; `partie` quand elle est là.
async function retenir(page, motif = '**/api/discussion') {
  let lacher;
  let arriver;
  const libre = new Promise((resoudre) => {
    lacher = resoudre;
  });
  const partie = new Promise((resoudre) => {
    arriver = resoudre;
  });
  const suite = async (route) => {
    arriver();
    await libre;
    await route.continue();
  };
  await page.route(motif, suite, { times: 1 });
  return { partie, lacher };
}

const kanbanEcrit = () => {
  const fichier = join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json');
  return existsSync(fichier) ? JSON.parse(readFileSync(fichier, 'utf8')) : { tickets: [] };
};
const titresEcrits = () => kanbanEcrit().tickets.map((t) => t.titre ?? t.texte);
const lignesDe = (page) => propositionDe(page).locator('li > span');
const ouvrirDe = (page, id, titre) => bouton(page, `Ouvrir le ticket #${id} : ${titre}`);
const titreCree = (page, texte) => propositionDe(page).getByRole('heading', { level: 2, name: texte });
const AILLEURS = 'Créés depuis une autre page, sans les retouches faites ici.';
const SUPPRIME = 'Ce ticket a été supprimé.';

test('REQ070_AC6_REQ058_AC1_AC2_AC8_AC11_AC12_AC14_AC16 : créer les tickets depuis l’onglet (P-020)', async ({
  page,
  context,
}) => {
  livrer();
  kabiri.kanban(['soumettre', 'prêt'], 'Déjà là');
  const id = await tour(context, 'nouvelle', 1, 'Créer un lien', 'Ouvrir le lien', 'Retirer un lien');
  await page.goto(`${kabiri.adresse}/#/discussion`);
  await expect(champDe(page)).toBeVisible();
  const carte = propositionDe(page);
  const creation = bouton(page, 'Créer les 3 tickets');
  await expect(creation).toBeEnabled();

  // Retouches, puis demandes refusées : ouvertes, expliquées, rien n'est créé ni noté.
  await titresDe(page).nth(1).click();
  const titreDe = carte.getByRole('textbox', { name: 'Titre' });
  const texteDe = carte.getByRole('textbox', { name: 'Texte' });
  await titreDe.fill('');
  await texteDe.fill('Mon texte');
  await bouton(page, 'Monter : Retirer un lien').click();
  await titresDe(page).nth(2).click();
  await creation.click();
  const vide = titreDe.last();
  await expect(vide).toHaveAttribute('aria-invalid', 'true');
  await expect(vide).toBeFocused();
  await expect(vide).toHaveAccessibleDescription('Donne un titre à ce ticket.');
  await expect(carte.getByRole('alert').filter({ hasText: /./ })).toHaveText(['Donne un titre à ce ticket.']);
  await expect(texteDe.last()).toHaveValue('Mon texte');
  await expect(titresDe(page)).toHaveText(['1. Créer un lien', '2. Retirer un lien', '3. Sans titre']);
  expect(titresEcrits()).toEqual(['Déjà là']);
  expect(existsSync(join(kabiri.dossier, '.kabiri/discussions'))).toBe(false);
  await vide.fill('Ouvrir mon lien');

  // Kabiri arrêté : seule la création est inactive.
  await kabiri.couper();
  await expect(creation).toBeDisabled();
  await expect(vide).toBeEditable();
  await expect(vide).toHaveValue('Ouvrir mon lien');
  await expect(bouton(page, 'Monter : Ouvrir mon lien')).toBeEnabled();
  await expect(bouton(page, 'Retirer : Ouvrir mon lien')).toBeEnabled();
  await kabiri.relancer();
  await expect(creation).toBeEnabled();
  expect(titresEcrits()).toEqual(['Déjà là']);

  // Pendant la création, tout est désactivé. Le kanban reste celui d'avant : « Ouvrir » attend.
  await page.route('**/donnees/kanban.json', (route) => route.fulfill({ status: 500 }));
  const envoi = await retenir(page);
  await creation.click();
  await envoi.partie;
  const attente = bouton(page, 'Création…');
  await expect(attente).toHaveAttribute('aria-busy', 'true');
  const controles = carte.locator('button, input, textarea');
  expect(await controles.count()).toBeGreaterThan(10);
  for (const controle of await controles.all()) await expect(controle).toBeDisabled();
  envoi.lacher();

  const titre = titreCree(page, '3 tickets créés');
  await expect(titre).toBeFocused();
  // La liste des tickets créés est dans la zone qui défile, à la suite du fil.
  const aLaSuiteDuFil = async () => {
    const region = zoneDe(page).getByRole('region', { name: 'Proposition de tickets' });
    await expect(region.getByRole('heading', { level: 2, name: '3 tickets créés' })).toBeVisible();
    expect(await region.evaluate((e) => e.previousElementSibling?.getAttribute('aria-label'))).toBe(
      'Fil de la discussion',
    );
  };
  await aLaSuiteDuFil();
  const noms = ['#2 Créer un lien', '#3 Retirer un lien', '#4 Ouvrir mon lien'];
  await expect(lignesDe(page)).toHaveText(noms);
  await expect(carte.getByText(AILLEURS)).toHaveCount(0);
  await expect(carte.getByText(SUPPRIME)).toHaveCount(0);
  const premier = ouvrirDe(page, 2, 'Créer un lien');
  await expect(premier).toBeDisabled();
  expect(titresEcrits()).toEqual(['Déjà là', 'Créer un lien', 'Retirer un lien', 'Ouvrir mon lien']);
  const { tickets } = kanbanEcrit();
  expect(tickets.map((t) => t.statut)).toEqual(['prêt', 'prêt', 'prêt', 'prêt']);
  expect(tickets[3].texte).toMatch(/^Mon texte\n\nNote de la discussion : /);

  // Le kanban relu : « Ouvrir » s'active, le focus reste au titre.
  await page.unroute('**/donnees/kanban.json');
  kabiri.relire();
  await expect(premier).toBeEnabled();
  await expect(premier).toHaveText('Ouvrir');
  await expect(titre).toBeFocused();

  // Le ticket s'ouvre sans quitter l'onglet ; la liste redessinée derrière, le focus revient.
  await premier.click();
  const panneau = page.getByRole('dialog', { name: 'Ticket #2' });
  await expect(panneau).toBeVisible();
  expect(page.url()).toBe(`${kabiri.adresse}/#/discussion/${id}`);
  const suppression = await context.request.post(`${kabiri.adresse}/api/kanban`, {
    headers: { Origin: kabiri.adresse },
    data: { action: 'supprimer', id: 3 },
  });
  expect(suppression.ok()).toBe(true);
  await expect(lignesDe(page).nth(1)).toHaveText(`#3 Retirer un lien${SUPPRIME}`);
  await panneau.getByRole('button', { name: 'Fermer' }).click();
  await expect(premier).toBeFocused();

  // Après un rechargement ; kanban pas lu, aucun ticket n'est dit supprimé.
  await page.route('**/donnees/kanban.json', (route) => route.fulfill({ status: 500 }));
  await page.reload();
  await expect(titreCree(page, '3 tickets créés')).toBeVisible();
  await aLaSuiteDuFil();
  await expect(lignesDe(page)).toHaveText(noms);
  await expect(premier).toBeDisabled();
  await expect(carte.getByText(SUPPRIME)).toHaveCount(0);
  await page.unroute('**/donnees/kanban.json');
  kabiri.relire();
  await expect(premier).toBeEnabled();
  await expect(lignesDe(page).nth(1)).toHaveText(`#3 Retirer un lien${SUPPRIME}`);
  await expect(carte.getByRole('listitem').nth(1).getByRole('button')).toHaveCount(0);
  await expect(carte.locator('summary')).toHaveCount(0);

  // Le ticket dont « Ouvrir » a le focus est supprimé : le focus va au titre.
  await premier.focus();
  const autreSuppression = await context.request.post(`${kabiri.adresse}/api/kanban`, {
    headers: { Origin: kabiri.adresse },
    data: { action: 'supprimer', id: 2 },
  });
  expect(autreSuppression.ok()).toBe(true);
  await expect(premier).toHaveCount(0);
  await expect(titreCree(page, '3 tickets créés')).toBeFocused();
});

test('REQ058_AC4_AC5_AC7_AC8_AC13_AC15_REQ057_AC3 : créer depuis deux pages ouvertes', async ({
  page,
  context,
}) => {
  livrer();
  const autre = await context.newPage();
  const id = await tour(context, 'nouvelle', 1, 'Un', 'Deux');
  for (const p of [autre, page]) await p.goto(`${kabiri.adresse}/#/discussion/${id}`);
  await page.bringToFront();
  await expect(champDe(page)).toBeVisible();
  const carte = propositionDe(page);
  const titres = titresDe(page);
  const refus = carte.getByRole('alert').filter({ hasText: 'Aucun ticket créé' });
  const retoucher = async () => {
    await titres.first().click();
    await carte.getByRole('textbox', { name: 'Titre' }).first().fill('À moi');
  };

  await expect(titres).toHaveText(['1. Un', '2. Deux']);
  await retoucher();
  const creation = bouton(page, 'Créer les 2 tickets');

  // Remplacée pendant l'envoi : la page attend la réponse, puis le dit au-dessus de la nouvelle.
  let envoi = await retenir(page);
  await creation.click();
  await envoi.partie;
  await tour(context, id, 2, 'Neuf');
  await expect(titresDe(autre)).toHaveText(['1. Neuf']);
  await expect(titres).toHaveText(['1. À moi', '2. Deux']);
  envoi.lacher();
  await expect(titres).toHaveText(['1. Neuf']);
  const avis = carte.locator(':scope > .avis');
  await expect(avis).toHaveText([
    'Aucun ticket créé. Cette proposition a été remplacée. Relis la nouvelle avant de créer.',
    REMPLACEE,
  ]);
  await expect(avis.first()).toHaveAttribute('role', 'alert');
  await expect(avis.first().locator('b, strong')).toHaveText('Aucun ticket créé.');
  expect(titresEcrits()).toEqual([]);

  // Refusée quand la page en montre une autre : le refus reste avec sa discussion.
  envoi = await retenir(page);
  await bouton(page, 'Créer le ticket').click();
  await envoi.partie;
  await bouton(page, 'Nouvelle discussion').click();
  await expect(carte).toHaveCount(0);
  await tour(context, id, 3, 'Encore neuf');
  const refusee = page.waitForResponse('**/api/discussion');
  envoi.lacher();
  await refusee;
  const restee = page.getByRole('alert').filter({ hasText: 'Aucun ticket créé' });
  await expect(restee).toHaveCount(0);
  await aller(page, id);
  await expect(restee).toHaveText(
    'Aucun ticket créé. Cette proposition a été remplacée. Relis la nouvelle avant de créer.',
  );
  await expect(titres).toHaveText(['1. Encore neuf']);
  expect(titresEcrits()).toEqual([]);

  // L'autre page en commence une, avec sa proposition : la création porte sur celle affichée ici,
  // et la nouvelle ne change pas. Ni le refus ni l'avis ne passent dans la suivante.
  await bouton(autre, 'Nouvelle discussion').click();
  await expect(propositionDe(autre)).toHaveCount(0);
  const neuve = await tour(context, 'nouvelle', 4, 'A', 'B');
  // Sans le titre, qui arrive à part.
  const neuveEcrite = () => ({ ...JSON.parse(readFileSync(enMemoire(filDeId(neuve)), 'utf8')), titre: null });
  // La réponse s'écrit après la fin de la session.
  await expect.poll(() => neuveEcrite().messages[0].etat).toBe('repondu');
  const avantLaCreation = neuveEcrite();
  await bouton(page, 'Créer le ticket').click();
  await expect(titreCree(page, '1 ticket créé')).toBeVisible();
  expect(titresEcrits()).toEqual(['Encore neuf']);
  expect(neuveEcrite()).toEqual(avantLaCreation);
  await aller(page, neuve);
  await expect(titres).toHaveText(['1. A', '2. B']);
  await expect(carte.locator('.avis')).toHaveCount(0);
  await aller(autre, neuve);
  await expect(titresDe(autre)).toHaveText(['1. A', '2. B']);

  // La note ne s'écrit pas : la cause au-dessus du bouton, retouches gardées, puis réessai.
  await retoucher();
  rmSync(join(kabiri.dossier, '.kabiri/discussions'), { recursive: true, force: true });
  kabiri.ecrire('discussions', 'pas un dossier');
  const reessai = bouton(page, 'Créer les 2 tickets');
  await reessai.click();
  await expect(refus).toHaveText(/^Aucun ticket créé : .*note.*\. Réessaie\.$/);
  expect((await refus.boundingBox()).y).toBeLessThan((await reessai.boundingBox()).y);
  await expect(titres).toHaveText(['1. À moi', '2. B']);
  await expect(reessai).toBeEnabled();
  expect(titresEcrits()).toEqual(['Encore neuf']);
  rmSync(join(kabiri.dossier, '.kabiri/discussions'));

  // Deux clics sur la même proposition : créée une fois ; le second montre les tickets créés.
  envoi = await retenir(page);
  await bouton(page, 'Créer les 2 tickets').click();
  await envoi.partie;
  await autre.bringToFront();
  await bouton(autre, 'Créer les 2 tickets').click();
  await expect(titreCree(autre, '2 tickets créés')).toBeFocused();
  await expect(autre.getByText(AILLEURS)).toHaveCount(0);
  await page.bringToFront();
  await expect(titres).toHaveText(['1. À moi', '2. B']);
  envoi.lacher();
  await expect(titreCree(page, '2 tickets créés')).toBeFocused();
  await expect(lignesDe(page)).toHaveText(['#2 A', '#3 B']);
  await expect(carte.locator('.aide')).toHaveText(AILLEURS);
  expect(titresEcrits()).toEqual(['Encore neuf', 'A', 'B']);

  // Créés depuis une autre page sans clic ici : la précision, sans prendre le focus.
  await tour(context, neuve, 5, 'C');
  await expect(titres).toHaveText(['1. C']);
  await retoucher();
  await champDe(page).focus();
  await autre.bringToFront();
  await bouton(autre, 'Créer le ticket').click();
  await expect(titreCree(autre, '1 ticket créé')).toBeVisible();
  await page.bringToFront();
  await expect(titreCree(page, '1 ticket créé')).toBeVisible();
  await expect(carte.locator('.aide')).toHaveText(AILLEURS);
  await expect(champDe(page)).toBeFocused();
  expect(titresEcrits()).toEqual(['Encore neuf', 'A', 'B', 'C']);
  await page.reload();
  await expect(lignesDe(page)).toHaveText(['#4 C']);
  await expect(carte.locator('.aide')).toHaveCount(0);

  // La réponse se perd, les tickets créés : cette page les a créés, même si le réessai rend `deja`.
  await tour(context, neuve, 6, 'D');
  await expect(titres).toHaveText(['1. D']);
  await retoucher();
  // Sans lecture du fil, la proposition reste à l'écran pour le réessai.
  await page.route(/\/donnees\/discussion\.json/, (route) => route.fulfill({ status: 500 }));
  const perdre = async (route) => {
    await route.fetch();
    await route.abort();
  };
  await page.route('**/api/discussion', perdre, { times: 1 });
  await bouton(page, 'Créer le ticket').click();
  await expect(carte.getByRole('alert').filter({ hasText: 'Kabiri ne répond pas' })).toBeVisible();
  expect(titresEcrits()).toEqual(['Encore neuf', 'A', 'B', 'C', 'À moi']);
  await bouton(page, 'Créer le ticket').click();
  await expect(lignesDe(page)).toHaveText(['#5 À moi']);
  await expect(carte.locator('.aide')).toHaveCount(0);
});

test('REQ065_AC2_AC3_AC4_AC5_AC8_AC9_AC10_AC11_AC16_AC22_AC24_AC25_AC28_REQ053_AC24_AC27 : retrouver et continuer une ancienne discussion (P-022)', async ({
  page,
  context,
}) => {
  livrer();
  const [a, b, c] = ['a', 'b', 'c'].map((x) => x.repeat(64));
  const session = (x) => `00000000-0000-4000-8000-00000000000${x}`;
  const propose = (titre, tickets) => ({
    id: titre,
    message: 'm',
    note: '2026-12-01-note.md',
    besoin: 'Un besoin.',
    decisions: [],
    ecartees: [],
    sources: [],
    demandes: [{ titre, texte: 'But.' }],
    tickets,
  });
  const ecrire = (id, titre, jour, autres) =>
    kabiri.ecrire(filDeId(id), {
      titre,
      cout_anterieur: 0,
      messages: [echangeEcrit('m', `Question ${titre}`, `Réponse ${titre}`, `2026-12-${jour}T10:00:00Z`)],
      ...autres,
    });
  ecrire(a, 'Alpha', '20', {
    session: session('a'),
    cout_session: 0.1,
    proposition: propose('Demande alpha', [{ id: 1, titre: 'Ticket alpha' }]),
  });
  ecrire(b, 'Beta', '21', {
    session: session('b'),
    cout_session: 0.2,
    proposition: propose('Demande beta', null),
  });
  ecrire(c, 'Gamma', '22', { session: session('c'), cout_session: 0.3 });
  // De quoi faire défiler la liste : la dernière n'y est pas visible.
  for (let i = 1; i <= 9; i += 1) {
    ecrire(String(i).repeat(64), `Ancienne ${i}`, `0${10 - i}`, { session: null, cout_session: 0 });
  }
  await page.setViewportSize({ width: 1280, height: 500 });
  const champ = champDe(page);
  const liste = historiqueDe(page).getByRole('link');
  const courante = historiqueDe(page).locator('a[aria-current]');
  const nouvelle = bouton(page, 'Nouvelle discussion');
  const envoyer = bouton(page, 'Envoyer');
  const montreAlpha = async () => {
    await expect(titreDe(page)).toHaveText('Alpha');
    await expect(deMoi(page).locator('.texte')).toHaveText(['Question Alpha']);
    await expect(cout(page)).toHaveText('Coût estimé de la discussion : au moins 0,09 €');
    await expect(titreCree(page, '1 ticket créé')).toBeVisible();
    await expect(lignesDe(page)).toHaveText([/^#1 Ticket alpha/]);
  };
  const montreBeta = async () => {
    await expect(titreDe(page)).toHaveText('Beta');
    await expect(deMoi(page).locator('.texte')).toHaveText(['Question Beta']);
    await expect(cout(page)).toHaveText('Coût estimé de la discussion : au moins 0,18 €');
    await expect(titresDe(page)).toHaveText(['1. Demande beta']);
  };
  const ouvrir = async (titre) => {
    await ligneDe(page, titre).click();
    await expect(titreDe(page)).toHaveText(titre);
    await expect(titreDe(page)).toBeFocused();
    await expect(courante).toHaveCount(1);
    await expect(courante).toContainText(titre);
  };

  // La plus récemment active, qui donne son adresse à la page.
  await page.goto(`${kabiri.adresse}/#/discussion`);
  await expect(page).toHaveURL(new RegExp(`#/discussion/${c}$`));
  await expect(titreDe(page)).toHaveText('Gamma');
  await expect(courante).toHaveCount(1);
  await expect(courante).toContainText('Gamma');
  await page.evaluate(() => {
    window.sansRechargement = true;
  });

  // Un clic : fil, coût, proposition et tickets créés, sans recharger, le focus sur le titre.
  await ouvrir('Beta');
  await montreBeta();
  await ouvrir('Alpha');
  await montreAlpha();
  await expect(titresDe(page)).toHaveCount(0);
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
  // La discussion déjà ouverte reprend aussi le focus.
  await champ.focus();
  await ouvrir('Alpha');

  // Chaque discussion a son adresse : rechargement, retour et avant.
  await expect(page).toHaveURL(new RegExp(`#/discussion/${a}$`));
  await page.reload();
  await montreAlpha();
  await page.goBack();
  await montreBeta();
  await page.goForward();
  await montreAlpha();

  // Une lecture retenue : le titre de la liste et le chargement, puis, arrivée en retard, elle ne
  // prend pas la place d'une autre.
  await page.reload();
  await montreAlpha();
  const deBeta = (url) => url.pathname === '/donnees/discussion.json' && url.searchParams.get('id') === b;
  const lecture = await retenir(page, deBeta);
  await ligneDe(page, 'Beta').click();
  await expect(titreDe(page)).toHaveText('Beta');
  await expect(titreDe(page)).toBeFocused();
  await expect(page.locator('.discussion').getByText('Chargement de la discussion…')).toBeVisible();
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(filDe(page)).toHaveCount(0);
  await expect(propositionDe(page)).toHaveCount(0);
  await ligneDe(page, 'Gamma').click();
  const tardive = page.waitForResponse((r) => deBeta(new URL(r.url())));
  lecture.lacher();
  await tardive;
  kabiri.relire();
  await page.waitForResponse((r) => r.url().endsWith(`discussion.json?id=${c}`));
  await expect(titreDe(page)).toHaveText('Gamma');
  await expect(deMoi(page).locator('.texte')).toHaveText(['Question Gamma']);
  await expect(page.getByText('Chargement de la discussion…')).toHaveCount(0);

  // Un message en cours d'écriture reste avec sa discussion, fil vide compris.
  await champ.fill('Brouillon gamma');
  await ouvrir('Beta');
  await expect(champ).toHaveValue('');
  await champ.fill('Brouillon beta');
  await nouvelle.click();
  await expect(champ).toHaveValue('');
  await champ.fill('Brouillon vide');
  await ouvrir('Gamma');
  await expect(champ).toHaveValue('Brouillon gamma');
  await ouvrir('Beta');
  await expect(champ).toHaveValue('Brouillon beta');
  await nouvelle.click();
  await expect(champ).toHaveValue('Brouillon vide');

  // Continuer : écrire suffit, l'agent reprend sa session, et elle passe en tête.
  await expect(liste.nth(0)).toContainText('Gamma');
  await expect(liste.nth(1)).toContainText('Beta');
  await expect(liste.nth(2)).toContainText('Alpha');
  await ouvrir('Alpha');
  await envoyerLeMessage(page, 'Encore alpha');
  await kabiri.attendreSession(1);
  expect(argument(1, '--resume')).toBe(session('a'));
  await expect(liste.nth(0)).toContainText('Alpha');
  await expect(liste.nth(1)).toContainText('Gamma');
  await expect(liste.nth(2)).toContainText('Beta');

  // Les choix d'une question pas encore envoyés restent.
  const decision = demander(question('Durée', 'Combien de temps ?', 'Un mois'));
  const carte = groupe(page, 'Durée');
  await carte.getByRole('radio', { name: 'Un mois' }).check();
  await carte.getByRole('textbox').fill('Ma précision');
  await ouvrir('Beta');
  await expect(carte).toHaveCount(0);
  await expect(questionsDe(page)).toHaveCount(0);
  await ouvrir('Alpha');
  await expect(carte.getByRole('radio', { name: 'Un mois' })).toBeChecked();
  await expect(carte.getByRole('textbox')).toHaveValue('Ma précision');
  await bouton(page, 'Envoyer la réponse').click();
  await decision;
  await repondre(1, 'Fait.', 0.2);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");

  // Les dates sont à la seconde : une réponse de la même seconde est vieillie, pour l'ordre.
  const vieillir = async (id, reponse) => {
    const lu = () => JSON.parse(readFileSync(enMemoire(filDeId(id)), 'utf8'));
    await expect.poll(() => lu().messages.at(-1).reponse?.texte).toBe(reponse);
    kabiri.ecrire(filDeId(id), { ...lu(), activite: '2026-12-23T10:00:00Z' });
  };
  await vieillir(a, 'Fait.');

  // Au premier message d'un fil vide : la liste, l'adresse, et pas d'étape de plus au retour.
  await ouvrir('Gamma');
  await nouvelle.click();
  await expect(champ).toHaveValue('Brouillon vide');
  await envoyerLeMessage(page, 'Une idée neuve');
  const neuve = await idRecu(page);
  await expect(liste).toHaveCount(13);
  await expect(liste.nth(0)).toContainText('Une idée neuve');
  await expect(courante).toContainText('Une idée neuve');
  await expect(deMoi(page).locator('.texte')).toHaveText(['Une idée neuve']);
  await page.goBack();
  await expect(page).toHaveURL(new RegExp(`#/discussion/${c}$`));
  await repondre(2, 'Vu.', 0.1);
  await vieillir(neuve, 'Vu.');

  // La page passée ailleurs pendant l'envoi y reste : une autre discussion, puis un autre onglet.
  await nouvelle.click();
  await expect(filDe(page)).toHaveCount(0);
  let envoi = await retenir(page);
  await envoyerLeMessage(page, 'Pendant ce temps');
  await envoi.partie;
  await ouvrir('Beta');
  let recue = page.waitForResponse('**/api/discussion');
  envoi.lacher();
  await recue;
  await expect(liste.nth(0)).toContainText('Pendant ce temps');
  await expect(page).toHaveURL(new RegExp(`#/discussion/${b}$`));
  await montreBeta();
  await repondre(3, 'Vu.', 0.1);
  await nouvelle.click();
  await expect(filDe(page)).toHaveCount(0);
  envoi = await retenir(page);
  await envoyerLeMessage(page, 'Depuis le kanban');
  await envoi.partie;
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();
  recue = page.waitForResponse('**/api/discussion');
  envoi.lacher();
  await recue;
  await expect(page.getByRole('heading', { name: 'Développement' })).toBeVisible();
  await expect(page).toHaveURL(/#\/$/);
  await repondre(4, 'Vu.', 0.1);

  // Ouverte depuis une ligne hors de vue, la liste se place pour la montrer.
  await aller(page, neuve);
  await expect(titreDe(page)).toHaveText('Une idée neuve');
  // La liste à jour d'abord : une ligne arrivée après le clic décalerait la dernière, et une mise
  // à jour ne fait pas défiler la liste.
  await expect(liste).toHaveCount(15);
  await expect(liste.filter({ hasText: "L'agent répond" })).toHaveCount(0);
  const derniere = ligneDe(page, 'Ancienne 9');
  // Dans la liste : à 500 px de haut, la page défile, et le bas de la liste est sous la fenêtre.
  const dansLaListe = () =>
    derniere.evaluate((a) => {
      const [ligne, liste] = [a, a.closest('ul')].map((e) => e.getBoundingClientRect());
      return ligne.top >= liste.top - 1 && ligne.bottom <= liste.bottom + 1;
    });
  expect(await dansLaListe()).toBe(false);
  await derniere.dispatchEvent('click');
  await expect(titreDe(page)).toHaveText('Ancienne 9');
  await expect(titreDe(page)).toBeFocused();
  await expect.poll(dansLaListe).toBe(true);

  // Rouverte après un fil vide, la liste revenue en haut : elle se place de nouveau.
  await nouvelle.click();
  await expect(courante).toHaveCount(0);
  await historiqueDe(page)
    .getByRole('list')
    .evaluate((e) => {
      e.scrollTop = 0;
    });
  expect(await dansLaListe()).toBe(false);
  await page.goBack();
  await expect(titreDe(page)).toHaveText('Ancienne 9');
  await expect.poll(dansLaListe).toBe(true);

  // Une discussion arrêtée, à renvoyer, pendant qu'une réponse part dans une autre.
  const d = 'd'.repeat(64);
  ecrire(d, 'Delta', '01', {
    session: null,
    cout_session: 0.4,
    messages: [{ ...echangeEcrit('m', 'Question Delta', ''), etat: 'arrete', reponse: null }],
  });
  await ouvrir('Delta');
  const renvoyer = bouton(page, 'Renvoyer');
  const arreter = bouton(page, 'Arrêter la réponse');
  await expect(renvoyer).toBeEnabled();
  await expect(renvoyer).toHaveAccessibleDescription('Tu as arrêté la réponse.');
  await expect(ligneEtat(page)).toHaveText('');
  const boutonDAvant = await renvoyer.elementHandle();
  await deMoi(page).locator('.texte').evaluate((e) => getSelection().selectAllChildren(e));
  const delta = () => readFileSync(enMemoire(filDeId(d)), 'utf8');
  const deltaAvant = delta();
  const envoyerDansAlpha = async (texte) => {
    expect((await poster(context, { action: 'envoyer', discussion: a, texte })).ok()).toBe(true);
  };
  await envoyerDansAlpha('Pendant Delta');
  await kabiri.attendreSession(5);

  // Tout se lit, rien ne part, la page dit qui attend ; « Renvoyer » change sur place.
  const inactifs = async (phrase) => {
    await expect(ligneEtat(page)).toHaveText(phrase);
    await expect(envoyer).toHaveAttribute('disabled', '');
    await expect(envoyer).toHaveAccessibleDescription(phrase);
    await expect(arreter).toHaveCount(0);
    await expect(champ).toBeEditable();
  };
  const renvoiInactif = async (phrase) => {
    await inactifs(phrase);
    await expect(renvoyer).toHaveAttribute('disabled', '');
    await expect(renvoyer).toHaveAccessibleDescription(phrase);
  };
  await renvoiInactif(repondAilleurs('Alpha'));
  await expect(ligneEtat(page).getByRole('link', { name: 'Alpha', exact: true })).toBeVisible();
  await expect(deMoi(page).locator('.texte')).toHaveText(['Question Delta']);
  expect(await renvoyer.evaluate((actuel, avant) => actuel === avant, boutonDAvant)).toBe(true);
  expect(await page.evaluate(() => getSelection().toString())).toBe('Question Delta');
  await expect(nouvelle).toBeEnabled();
  // La liste le signale par un texte, sur cette seule ligne.
  await expect(ligneDe(page, 'Alpha')).toContainText("L'agent répond");
  await expect(liste.filter({ hasText: "L'agent répond" })).toHaveCount(1);
  await champ.fill('Brouillon delta');

  // Fil vide compris.
  await nouvelle.click();
  await expect(filDe(page)).toHaveCount(0);
  await inactifs(repondAilleurs('Alpha'));
  await ouvrir('Delta');
  await expect(champ).toHaveValue('Brouillon delta');

  // Une question ailleurs : l'autre phrase, et la liste la signale.
  const ailleurs = demander(question('Saison', 'Quelle saison ?', 'Été'));
  await renvoiInactif(demandeAilleurs('Alpha'));
  await expect(ligneDe(page, 'Alpha')).toContainText('Question pour toi');
  await expect(liste.filter({ hasText: 'Question pour toi' })).toHaveCount(1);
  await expect(groupe(page, 'Saison')).toHaveCount(0);

  // Le lien de la ligne ouvre comme la liste.
  await ligneEtat(page).getByRole('link', { name: 'Alpha', exact: true }).click();
  await expect(page).toHaveURL(new RegExp(`#/discussion/${a}$`));
  await expect(titreDe(page)).toHaveText('Alpha');
  await expect(titreDe(page)).toBeFocused();
  await expect(courante).toContainText('Alpha');
  await expect(courante).toBeInViewport({ ratio: 0.9 });
  await expect(arreter).toBeEnabled();
  await groupe(page, 'Saison').getByRole('radio', { name: 'Été' }).check();
  await bouton(page, 'Envoyer la réponse').click();
  await ailleurs;
  await ouvrir('Delta');
  await renvoiInactif(repondAilleurs('Alpha'));

  // La proposition, la réponse et le coût vont dans la discussion du message.
  await proposer(...demandes('Trier par saison'));
  await repondre(5, 'Voici pour alpha.', 0.5);
  await expect(ligneEtat(page)).toHaveText('');
  await expect(envoyer).toBeEnabled();
  await expect(envoyer).not.toHaveAttribute('aria-describedby', /./);
  await expect(renvoyer).toBeEnabled();
  await expect(renvoyer).toHaveAccessibleDescription('Tu as arrêté la réponse.');
  await expect(liste.filter({ hasText: /L'agent répond|Question pour toi/ })).toHaveCount(0);
  await expect(deMoi(page).locator('.texte')).toHaveText(['Question Delta']);
  await expect(agents(page)).toHaveCount(0);
  await expect(propositionDe(page)).toHaveCount(0);
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : au moins 0,36 €');
  expect(delta()).toBe(deltaAvant);
  await ouvrir('Alpha');
  await expect(agents(page).last().locator('.texte-md')).toHaveText('Voici pour alpha.');
  await expect(titresDe(page)).toHaveText(['1. Trier par saison']);
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : au moins 0,45 €');

  // Une réponse ailleurs remplace « L'agent a répondu. » ; à sa fin, la ligne se vide.
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu. Il propose 1 ticket, sous le fil.");
  expect((await poster(context, { action: 'envoyer', discussion: b, texte: 'Et beta ?' })).ok()).toBe(true);
  await expect(ligneEtat(page)).toHaveText(repondAilleurs('Beta'));
  expect((await poster(context, { action: 'arreter', discussion: b })).ok()).toBe(true);
  await expect(ligneEtat(page)).toHaveText('');

  // La page en retard sur Kabiri : le message est refusé, et dit où l'agent répond.
  await ouvrir('Delta');
  const ancienneListe = await (await context.request.get(`${kabiri.adresse}/donnees/discussions.json`)).text();
  await page.route('**/donnees/discussions.json', (route) =>
    route.fulfill({ contentType: 'application/json', body: ancienneListe }),
  );
  await envoyerDansAlpha('Encore pendant Delta');
  await expect(envoyer).toBeEnabled();
  await champ.fill('Trop tôt');
  await envoyer.click();
  await expect(page.getByRole('alert')).toHaveText(
    "Message non envoyé : l'agent répond dans « Alpha ». Attends la fin de sa réponse.",
  );
  await expect(champ).toHaveValue('Trop tôt');
  await expect(deMoi(page)).toHaveCount(1);
  expect(delta()).toBe(deltaAvant);
  await page.unroute('**/donnees/discussions.json');
  kabiri.relire();
  await renvoiInactif(repondAilleurs('Alpha'));
});

test('REQ070_AC1_AC2_AC4_AC6_AC8_AC10_AC12_AC13_REQ053_AC22_AC23_REQ055_AC11_REQ056_AC14 REQ064_AC9_AC10_AC13 REQ065_AC18_AC19 REQ053_AC29 REQ073_AC15 : un fil long, à 390, 768 et 1280 px', async ({ page }) => {
  livrer();
  const colonnes = Array.from({ length: 12 }, (_, i) => `Colonne ${i}`);
  const tableau = [colonnes, colonnes.map(() => '---'), colonnes.map((c) => `Valeur ${c}`)]
    .map((ligne) => `| ${ligne.join(' | ')} |`)
    .join('\n');
  const points = (nom) => Array.from({ length: 20 }, (_, i) => `- ${nom} ${i}`).join('\n');
  const large = [
    points('Avant'),
    `Voir https://exemple.fr/${'a'.repeat(300)} et ${'b'.repeat(200)}`,
    tableau,
    `\`\`\`\n${'commande --avec-une-option '.repeat(20)}\n\`\`\``,
    '[Premier lien](https://exemple.fr/1)',
    points('Entre'),
    '[Dernier lien](https://exemple.fr/2)',
  ].join('\n\n');
  // 80 caractères sans espace, avec une balise.
  const titre = `<b>${'Partagerunerecette'.repeat(5)}`.slice(0, 80);
  // 40 messages, les deux derniers longs.
  const courts = Array.from({ length: 18 }, (_, i) => echangeEcrit(`m${i}`, `Message ${i}`, 'Vu.'));
  kabiri.ecrire(FICHIER, {
    titre,
    session: '00000000-0000-4000-8000-000000000000',
    cout_anterieur: 0,
    cout_session: 0,
    messages: [
      ...courts,
      echangeEcrit('a', 'Un', points('Début')),
      echangeEcrit('b', 'Le dernier envoyé', large),
    ],
  });
  // De quoi faire défiler la liste, toutes plus anciennes ; la première répond, et la ligne
  // d'état porte alors son titre de 80 caractères sans espace.
  for (let i = 0; i < 16; i += 1) {
    const ancien = echangeEcrit('m', 'Avant', 'Vu.', `2026-11-${String(28 - i)}T10:00:00Z`);
    kabiri.ecrire(filDeId(i.toString(16).repeat(64)), {
      titre: i ? `Ancienne ${i}` : 'Trierlesrecettes'.repeat(5),
      session: null,
      cout_anterieur: 0,
      cout_session: 0,
      messages: [i ? ancien : { ...ancien, etat: 'en-cours', reponse: null }],
    });
  }
  const champ = champDe(page);
  const envoyer = bouton(page, 'Envoyer');
  const liens = historiqueDe(page).getByRole('link');
  const deplier = historiqueDe(page).getByRole('button', { name: 'Historique' });
  const lien = (nom) => page.getByRole('link', { name: nom });
  const zone = zoneDe(page);
  const saisie = page.locator('.collee');
  const bas = async (lieu) => {
    const { y, height } = await lieu.boundingBox();
    return y + height;
  };
  // Le lien qui a le focus est entier, dans la zone.
  const degage = async (nom) => {
    await expect(lien(nom)).toBeFocused();
    await expect(lien(nom)).toBeInViewport({ ratio: 1 });
    expect(await yDe(lien(nom))).toBeGreaterThanOrEqual(await yDe(zone));
    expect(await bas(lien(nom))).toBeLessThanOrEqual(await bas(zone));
  };
  // Le lien juste sous la zone, avant d'y aller au clavier.
  const cacher = (nom) =>
    lien(nom).evaluate((a) => {
      const conversation = a.closest('section[aria-label="Conversation"]');
      conversation.scrollTop +=
        a.getBoundingClientRect().bottom - conversation.getBoundingClientRect().bottom - a.offsetHeight;
    });
  // `tient` faux : à 390 px, ce titre et cette ligne d'état extrêmes font défiler la page
  // (AC-070-8) ; sa place est alors vérifiée plus bas, avec un titre sur deux lignes.
  const pageImmobile = async (quand, tient = page.viewportSize().width > 390) => {
    const [haut, deTrop] = await page.evaluate(() => [
      scrollY,
      document.documentElement.scrollHeight - innerHeight,
    ]);
    expect(haut, quand).toBe(0);
    if (tient) expect(deTrop, quand).toBe(0);
  };
  const listeMcp = page.getByText('MCP : aucun');
  const choisirLesMcp = page.getByRole('link', { name: 'Choisir les MCP' });
  const mcpVisibles = async (oui, quand) => {
    for (const element of [listeMcp, choisirLesMcp]) {
      await expect(element, quand).toBeVisible({ visible: oui });
    }
  };
  // Le titre, le coût, la zone et la saisie, à leur place.
  const places = async () => {
    const boites = [titreDe(page), cout(page), zone, saisie];
    return Promise.all(boites.map((lieu) => lieu.boundingBox()));
  };
  const deborde = (selecteur) =>
    page.locator(selecteur).evaluate((e) => e.scrollWidth - e.clientWidth);
  for (const [width, height] of [
    [1280, 720],
    [390, 844],
    [768, 1024],
  ]) {
    await page.setViewportSize({ width, height });
    await page.goto('about:blank');
    await page.goto(`${kabiri.adresse}/#/discussion`);
    // À l'ouverture, le fil est en bas : la fin du dernier message se voit.
    await enBas(page);
    await expect(filDe(page).locator('.echange')).toHaveCount(40);
    await expect(lien('Dernier lien')).toBeInViewport({ ratio: 1 });
    await pageImmobile(`${width} à l'ouverture`);
    // La zone, filet compris.
    expect((await zone.locator('..').boundingBox()).height).toBeGreaterThanOrEqual(width <= 640 ? 144 : 240);
    await expect(zone).toHaveJSProperty('tagName', 'SECTION');
    await expect(zone).toHaveAttribute('tabindex', '0');
    // Seul le fil défile : le titre, le coût et la saisie ne bougent pas, la page non plus.
    const initiales = await places();
    const debutDeListe = await historiqueDe(page).locator('ul').evaluate((e) => e.scrollTop);
    for (const haut of [0, 500, 100000]) {
      await defiler(page, haut);
      expect(await places()).toEqual(initiales);
      await expect(champ).toBeInViewport({ ratio: 1 });
      await expect(envoyer).toBeInViewport({ ratio: 1 });
    }
    await defiler(page, 500);
    const cadreZone = await zone.boundingBox();
    await page.mouse.move(cadreZone.x + cadreZone.width / 2, cadreZone.y + cadreZone.height / 2);
    await page.mouse.wheel(0, -5000);
    await expect.poll(() => positionDe(page)).toBe(0);
    // La molette arrivée au bout n'entraîne ni la page ni la liste.
    await page.mouse.wheel(0, -5000);
    await dessin(page);
    await pageImmobile(`${width} à la molette`);
    expect(await historiqueDe(page).locator('ul').evaluate((e) => e.scrollTop)).toBe(debutDeListe);
    await defiler(page, 100000);
    await enBas(page);
    expect(await deborde('html'), `${width}`).toBe(0);
    // Le titre est entier, comme du texte ; à 390 px, sur plusieurs lignes.
    await expect(titreDe(page)).toHaveText(titre);
    expect(await deborde('.discussion h2'), `${width}`).toBe(0);
    if (width === 390) {
      const place = await titreDe(page).evaluate((e) => {
        const { left, right, height } = e.getBoundingClientRect();
        return { left, right, lignes: height / Number.parseFloat(getComputedStyle(e).lineHeight) };
      });
      expect(place.left).toBeGreaterThanOrEqual(0);
      expect(place.right).toBeLessThanOrEqual(width);
      expect(place.lignes).toBeGreaterThan(1.5);
    }
    // Le tableau et le bloc de code défilent dans leur zone.
    expect(await deborde('.echange .texte-md pre')).toBeGreaterThan(0);
    if (width === 390) expect(await deborde('.echange .defile')).toBeGreaterThan(0);

    await lien('Premier lien').evaluate((a) => a.focus({ preventScroll: true }));
    await cacher('Dernier lien');
    await page.keyboard.press('Tab');
    await degage('Dernier lien');
    // L'ordre de Tab : « Nouvelle discussion », la zone, son contenu, « Aller en bas », le champ.
    await remonter(page);
    await bouton(page, 'Nouvelle discussion').focus();
    await page.keyboard.press('Tab');
    await expect(zone).toBeFocused();
    await page.keyboard.press('Tab');
    expect(await zone.evaluate((e) => e !== document.activeElement && e.contains(document.activeElement))).toBe(true);
    await remonter(page);
    await champ.evaluate((e) => e.focus({ preventScroll: true }));
    await page.keyboard.press('Shift+Tab');
    await expect(allerEnBas(page)).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    expect(await zone.evaluate((e) => e !== document.activeElement && e.contains(document.activeElement))).toBe(true);
    await defiler(page, 100000);
    await enBas(page);

    // L'onglet, sur la discussion déjà affichée : le fil est de nouveau placé en bas.
    await remonter(page);
    await expect(lien('Dernier lien')).not.toBeInViewport();
    await page.getByRole('link', { name: 'Discussion', exact: true }).click();
    await expect(page).toHaveURL(ADRESSE);
    await enBas(page);
    await expect(lien('Dernier lien')).toBeInViewport({ ratio: 1 });

    // La liste, au clavier seul : repliée sur un écran étroit, elle défile seule.
    await expect(ligneEtat(page)).toContainText('Trierlesrecettes'.repeat(5));
    const etroit = width <= 800;
    if (etroit) {
      await expect(liens.first()).toBeHidden();
      await expect(deplier).toHaveAttribute('aria-expanded', 'false');
      const repliee = await places();
      await deplier.focus();
      await page.keyboard.press('Enter');
      await expect(deplier).toHaveAttribute('aria-expanded', 'true');
      // Ouverte, elle est posée par-dessus : rien ne bouge, et elle s'arrête au-dessus de la saisie.
      expect(await places()).toEqual(repliee);
      expect(await bas(historiqueDe(page).getByRole('list'))).toBeLessThanOrEqual(await yDe(saisie));
    } else {
      await expect(deplier).toBeHidden();
    }
    // La molette fait défiler la liste jusqu'au bout, pas la page.
    const liste = historiqueDe(page).getByRole('list');
    const filAvant = await positionDe(page);
    const cadre = await liste.boundingBox();
    await page.mouse.move(cadre.x + cadre.width / 2, cadre.y + 20);
    await page.mouse.wheel(0, 5000);
    // À l'arrondi près : la hauteur de la liste n'est pas entière.
    await expect.poll(() => liste.evaluate((e) => e.scrollHeight - e.clientHeight - e.scrollTop)).toBeLessThanOrEqual(1);
    await pageImmobile(`${width} dans la liste`);
    expect(await positionDe(page)).toBe(filAvant);
    await liste.evaluate((e) => {
      e.scrollTop = 0;
    });
    if (etroit) await page.keyboard.press('Tab');
    else await liens.first().focus();
    await expect(liens.first()).toBeFocused();
    for (let i = 1; i < 17; i += 1) await page.keyboard.press('Tab');
    await expect(liens.last()).toBeFocused();
    await expect(liens.last()).toBeInViewport({ ratio: 0.9 });
    expect(await liste.evaluate((e) => e.scrollTop)).toBeGreaterThan(0);
    // Étroit, la liste s'arrête au-dessus de la saisie : la page n'a pas à avancer.
    if (etroit) expect(await bas(liens.last())).toBeLessThanOrEqual(await yDe(saisie));
    await pageImmobile(`${width} au clavier`);
    expect(await deborde('html'), `${width}`).toBe(0);
    await expect(champ).toBeInViewport({ ratio: 1 });
    await expect(envoyer).toBeInViewport({ ratio: 1 });
    await page.keyboard.press('Enter');
    await expect(titreDe(page)).toHaveText('Ancienne 15');
    await expect(titreDe(page)).toBeFocused();
    if (etroit) await expect(liens.first()).toBeHidden();
  }

  // Fenêtre trop basse : la zone garde sa hauteur, la page défile, la saisie suit sans la couvrir.
  await page.setViewportSize({ width: 1280, height: 500 });
  await page.goto(`${kabiri.adresse}/#/discussion/premiere`);
  await enBas(page);
  expect((await zone.locator('..').boundingBox()).height).toBeGreaterThanOrEqual(240);
  expect(await yDe(saisie)).toBeGreaterThanOrEqual(await bas(zone));
  await expect(bouton(page, 'Nouvelle discussion')).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBeGreaterThan(0);
  await envoyer.scrollIntoViewIfNeeded();
  await expect(champ).toBeInViewport({ ratio: 1 });
  await expect(envoyer).toBeInViewport({ ratio: 1 });

  // Plus personne ne répond ailleurs. Remonté, ce qui arrive ne déplace pas le 10e message.
  const autreDiscussion = filDeId('0'.repeat(64));
  const fini = JSON.parse(readFileSync(enMemoire(autreDiscussion), 'utf8'));
  fini.messages[0] = echangeEcrit('m', 'Avant', 'Vu.', fini.messages[0].date);
  kabiri.ecrire(autreDiscussion, fini);
  kabiri.relire();
  // Un titre sur deux lignes, réponse en cours plus bas : la page ne défile pas.
  const relu = JSON.parse(readFileSync(enMemoire(FICHIER), 'utf8'));
  kabiri.ecrire(FICHIER, { ...relu, titre: 'Partager une recette sans créer de compte' });
  kabiri.relire();
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(titreDe(page)).toHaveText('Partager une recette sans créer de compte');
  expect((await titreDe(page).boundingBox()).height).toBeGreaterThan(40);
  await expect(ligneEtat(page)).toHaveText('');
  await envoyerLeMessage(page, 'Prépare les tickets.');
  await kabiri.attendreSession(1);
  await enBas(page);
  await expect(bouton(page, 'Arrêter la réponse')).toBeEnabled();
  await expect(filDe(page).getByText(ATTENTE)).toBeVisible();
  // REQ073_AC15 : jusqu'à 640 px, la liste et son lien sont cachés pendant la réponse.
  await mcpVisibles(false, 'réponse en cours à 390 px');
  await page.setViewportSize({ width: 768, height: 844 });
  await mcpVisibles(true, 'réponse en cours à 768 px');
  await page.setViewportSize({ width: 390, height: 844 });
  await mcpVisibles(false, 'réponse en cours, de retour à 390 px');
  await pageImmobile('réponse en cours à 390 px', true);
  const enPlace = await places();
  await defiler(page, 0);
  expect(await places()).toEqual(enPlace);
  await expect(champ).toBeInViewport({ ratio: 1 });
  await expect(envoyer).toBeInViewport({ ratio: 1 });
  await pageImmobile('remonté à 390 px', true);
  await defiler(page, 100000);
  const dixieme = filDe(page).locator('.echange').nth(9);
  await dixieme.evaluate((e) => e.scrollIntoView({ block: 'start' }));
  await expect(allerEnBas(page)).toBeVisible();
  const lu = await yDe(dixieme);
  const dix = Array.from({ length: 10 }, (_, i) => `${i}`.padStart(80, 'T'));
  await proposer(...demandes(...dix));
  await expect(titresDe(page)).toHaveCount(10);
  await repondre(1, points('Ticket'), 0.1);
  await expect(filDe(page).locator('.echange')).toHaveCount(42);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu. Il propose 10 tickets, sous le fil.");
  await mcpVisibles(true, 'après la réponse, à 390 px');
  expect(Math.abs((await yDe(dixieme)) - lu)).toBeLessThanOrEqual(1);

  // La proposition est dans la zone, à la suite du fil ; un ticket ouvert, tout s'atteint.
  const carte = propositionDe(page);
  await expect(zone.locator('.proposition')).toHaveCount(1);
  await titresDe(page).nth(4).click();
  const commandes = carte.locator('summary, input, textarea, button:enabled').filter({ visible: true });
  const total = await commandes.count();
  // 864 px sur téléphone : à 844, un titre extrême passe sous « Aller en bas », accepté (AC-073-15, choix de l'humain du 2026-12-29).
  for (const [width, height] of [
    [390, 864],
    [1280, 720],
  ]) {
    await page.setViewportSize({ width, height });
    // Les mesures qui suivent ne sont pas reprises : la taille est d'abord prise en compte.
    await dessin(page);
    await commandes.first().focus();
    for (let i = 0; i < total; i += 1) {
      if (i) await page.keyboard.press('Tab');
      // En une lecture : la commande a le focus, et sa place, celles de la zone et d'« Aller en bas ».
      const vu = await commandes.nth(i).evaluate((e) => {
        const conversation = e.closest('section[aria-label="Conversation"]');
        const boite = (n) => n.getBoundingClientRect().toJSON();
        const aller = conversation.parentElement.querySelector('.en-bas');
        return {
          focus: e === document.activeElement,
          commande: boite(e),
          zone: boite(conversation),
          aller: aller && boite(aller),
          fenetre: { top: 0, left: 0, bottom: innerHeight, right: innerWidth },
        };
      });
      const quand = `${width} px, commande ${i}`;
      expect(vu.focus, quand).toBe(true);
      // Entière, dans la zone et dans la fenêtre.
      expect(vu.commande.height, quand).toBeGreaterThan(0);
      for (const cadre of [vu.zone, vu.fenetre]) {
        expect(vu.commande.top, quand).toBeGreaterThanOrEqual(cadre.top);
        expect(vu.commande.left, quand).toBeGreaterThanOrEqual(cadre.left);
        expect(vu.commande.bottom, quand).toBeLessThanOrEqual(cadre.bottom);
        expect(vu.commande.right, quand).toBeLessThanOrEqual(cadre.right);
      }
      if (vu.aller) expect(seCouvrent(vu.commande, vu.aller), quand).toBe(false);
    }
  }
  for (const width of [390, 768, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    await expect(ouverts(page)).toHaveCount(1);
    expect(await deborde('html'), `${width}`).toBe(0);
  }

  // Quatre longues questions, le titre sur deux lignes : leur zone défile, la page non.
  await page.setViewportSize({ width: 390, height: 844 });
  await envoyerLeMessage(page, 'Encore des questions.');
  await kabiri.attendreSession(2);
  const longue = 'Une description longue, qui passe à la ligne. '.repeat(4);
  demander(
    ...['Un', 'Deux', 'Trois', 'Quatre'].map((header) => ({
      header,
      question: `Question ${header} ?`,
      options: ['Oui', 'Non'].map((label) => ({ label, description: longue })),
    })),
  );
  const questions = questionsDe(page);
  const envoi = questions.getByRole('button', { name: 'Envoyer les réponses' });
  await expect(envoi).toBeEnabled();
  expect((await titreDe(page).boundingBox()).height).toBeGreaterThan(40);
  // REQ073_AC15 : question ouverte, la liste et son lien restent cachés sur un écran étroit.
  for (const [width, height] of [
    [390, 844],
    [768, 1024],
    [1280, 720],
  ]) {
    await page.setViewportSize({ width, height });
    await dessin(page);
    const quand = `${width} px`;
    await mcpVisibles(width > 640, quand);
    await questions.evaluate((e) => {
      e.scrollTop = 0;
    });
    expect((await questions.boundingBox()).height, quand).toBeGreaterThanOrEqual(width <= 640 ? 128 : 240);
    expect((await zone.locator('..').boundingBox()).height, quand).toBeGreaterThanOrEqual(96);
    expect(await questions.evaluate((e) => e.scrollHeight - e.clientHeight), quand).toBeGreaterThan(0);
    await pageImmobile(`${quand}, quatre questions`, true);
    if (width <= 640) await envoi.scrollIntoViewIfNeeded();
    await expect(envoi, quand).toBeInViewport({ ratio: 1 });
    await pageImmobile(`${quand}, au bouton`, true);
  }
  // Sans réponse, à 390 px : la première option a le focus, visible en entier.
  await page.setViewportSize({ width: 390, height: 844 });
  await envoi.click();
  const premiere = questions.getByRole('group', { name: 'Un' }).getByRole('radio').first();
  await expect(premiere).toBeFocused();
  await expect(premiere).toBeInViewport({ ratio: 1 });
  expect(await yDe(premiere)).toBeGreaterThanOrEqual(await yDe(questions));
  await bouton(page, 'Arrêter la réponse').click();
  await expect(questions).toHaveCount(0);
  await mcpVisibles(true, 'après l’arrêt, à 390 px');
});

test('REQ070_AC14_REQ010_AC19_AC21_AC26_AC27_AC28_REQ053_AC8 : la discussion est annoncée hors de son onglet (P-021)', async ({
  page,
  context,
}) => {
  // La question d'un ticket sert de témoin.
  await kabiri.arreter();
  kabiri = await lancerTraitement(context, 'Exporter en PDF');
  livrer();
  await page.addInitScript(espionner);
  await page.addInitScript(ecouterSons);
  await page.goto(`${kabiri.adresse}/#/discussion`);
  const toasts = page.locator('.toast');
  const toast = (titre) => toasts.filter({ hasText: titre });
  const sons = () => page.evaluate(() => window.sons.length);
  const onglet = (nom) => page.getByRole('link', { name: nom, exact: true }).click();
  const QUESTION_POSEE = "L'agent te pose une question";
  const REPONSE = "L'agent t'a répondu";
  const PROPOSITION = "L'agent propose 3 tickets";

  // Question pendant l'écriture d'un nouveau ticket : un toast et un son, rien d'autre ne bouge.
  const long = `Partager une recette ? ${'Avec mes amis et mes voisins. '.repeat(12)}`.trim();
  await envoyerLeMessage(page, long);
  await kabiri.attendreSession(2);
  const id = await idRecu(page);
  const adresseDeLaDiscussion = new RegExp(`#/discussion/${id}$`);
  await onglet('Kanban');
  const titre = await page.title();
  await bouton(page, 'Nouveau ticket').click();
  const panneau = page.getByRole('dialog', { name: 'Nouveau ticket' });
  const saisie = panneau.getByRole('textbox').first();
  await saisie.fill('Un ticket en cours');
  expect(await sons()).toBe(0);
  const durée = question('Durée', 'Combien de temps ?', 'Un mois');
  const decision = demander(durée);
  await expect(toasts).toHaveCount(1);
  const demandee = toast(QUESTION_POSEE);
  await expect(demandee).toHaveRole('button');
  await expect(demandee).toHaveClass('toast attend');
  await expect(demandee.locator('.logo')).toBeVisible();
  await expect(demandee.locator('b')).toHaveText(QUESTION_POSEE);
  await expect(demandee.locator('.texte')).toHaveText('Durée : Combien de temps ?');
  expect(await sons()).toBe(1);
  await expect(saisie).toBeFocused();
  await expect(saisie).toHaveValue('Un ticket en cours');
  expect(new URL(page.url()).hash).toBe('#/');
  await expect(page.locator('.avis')).toHaveCount(0);
  await expect(page).toHaveTitle(titre);

  // Le clic ferme le panneau et ouvre l'onglet, sur la question.
  await demandee.click();
  await expect(panneau).toHaveCount(0);
  await expect(page).toHaveURL(adresseDeLaDiscussion);
  // Son formulaire est à l'écran, sans défiler dans le fil.
  await expect(questionsDe(page).getByText(durée.question)).toBeInViewport({ ratio: 1 });
  await expect(toasts).toHaveCount(0);

  // Elle n'attend plus : son toast se ferme.
  await groupe(page, 'Durée').getByRole('radio', { name: 'Un mois' }).check();
  await bouton(page, 'Envoyer la réponse').click();
  await decision;
  await onglet('Kanban');
  demander(question('Pays', 'Où ?', 'En France'));
  await expect(toast(QUESTION_POSEE)).toBeVisible();
  expect((await poster(context, { action: 'arreter', discussion: id })).ok()).toBe(true);
  await expect(toasts).toHaveCount(0);
  expect(await sons()).toBe(2);

  // Proposition et réponse, en une ou deux lectures : dans cet ordre, sans titre orange.
  await onglet('Discussion');
  await envoyerLeMessage(page, long);
  await kabiri.attendreSession(3);
  await onglet('Kanban');
  await proposer(...demandes('Créer un lien', 'Ouvrir le lien', 'Retirer un lien'));
  await repondre(3, 'Voici trois tickets.', 0.1);
  await expect(toasts.locator('b')).toHaveText([PROPOSITION, REPONSE]);
  // Un message long n'est annoncé que par son début.
  await expect(toasts.locator('.texte')).toHaveText([
    'Créer un lien · Ouvrir le lien · Retirer un lien',
    long.slice(0, 200),
  ]);
  for (const t of [toast(PROPOSITION), toast(REPONSE)]) await expect(t).toHaveClass('toast');
  // Le texte long est coupé à deux lignes, le titre entier.
  const coupe = (e) => e.scrollHeight > e.clientHeight || e.scrollWidth > e.clientWidth;
  const texte = toast(REPONSE).locator('.texte');
  expect(await texte.evaluate(coupe)).toBe(true);
  expect(
    await texte.evaluate((e) => e.clientHeight / Number.parseFloat(getComputedStyle(e).lineHeight)),
  ).toBeCloseTo(2, 0);
  expect(await toast(REPONSE).locator('b').evaluate(coupe)).toBe(false);
  expect([3, 4]).toContain(await sons());
  await expect(page).toHaveURL(/#\/$/);
  await toast(REPONSE).click();
  await expect(page).toHaveURL(adresseDeLaDiscussion);
  await toast(PROPOSITION).click();
  await expect(toasts).toHaveCount(0);

  // Sur l'onglet affiché et visible : rien.
  let avant = await sons();
  await envoyerLeMessage(page, 'Et sinon ?');
  await repondre(4, 'Rien de plus.', 0.2);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  await expect(toasts).toHaveCount(0);
  expect(await sons()).toBe(avant);

  // Même onglet, page masquée : annoncé.
  await page.evaluate(() => {
    window.cachee = true;
  });
  await envoyerLeMessage(page, 'Et les images ?');
  await repondre(5, 'Aussi.', 0.3);
  await expect(toasts.locator('b')).toHaveText([REPONSE]);
  expect(await sons()).toBe(avant + 1);
  await page.evaluate(() => {
    window.cachee = false;
  });
  // L'onglet déjà affiché : le clic ne le fait pas défiler.
  await defiler(page, 100);
  expect(await positionDe(page)).toBe(100);
  await toast(REPONSE).click();
  await expect(toasts).toHaveCount(0);
  expect(await positionDe(page)).toBe(100);

  // Même onglet, mais une autre discussion affichée : annoncé.
  avant = await sons();
  await envoyerLeMessage(page, 'Et les quantités ?');
  await kabiri.attendreSession(6);
  await bouton(page, 'Nouvelle discussion').click();
  await expect(filDe(page)).toHaveCount(0);
  await expect(toasts).toHaveCount(0);
  await repondre(6, 'Oui.', 0.4);
  await expect(toasts.locator('b')).toHaveText([REPONSE]);
  await expect(toasts.locator('.texte')).toHaveText(['Et les quantités ?']);
  expect(await sons()).toBe(avant + 1);
  await toast(REPONSE).click();
  await expect(toasts).toHaveCount(0);
  await expect(page).toHaveURL(adresseDeLaDiscussion);
  await expect(deMoi(page).last()).toContainText('Et les quantités ?');

  // Une réponse en erreur, depuis le Kanban : ni son ni toast.
  avant = await sons();
  await envoyerLeMessage(page, 'Encore ?');
  await kabiri.attendreSession(7);
  await onglet('Kanban');
  const erreurLue = page.waitForResponse(
    async (r) =>
      r.url().endsWith('/donnees/discussions.json') &&
      (await r.json()).discussions[0].dernier.etat === 'erreur',
  );
  await repondreErreur(7, "limite d'usage atteinte.");
  await erreurLue;
  // Une lecture plus récente est dessinée : celle de l'erreur a donc été traitée.
  kabiri.kanban(['soumettre', 'à-trier'], 'Témoin de lecture');
  await expect(page.getByText('Témoin de lecture')).toBeVisible();
  await expect(toasts).toHaveCount(0);
  expect(await sons()).toBe(avant);
  await onglet('Discussion');
  await expect(pastilleDe(deMoi(page).last())).toHaveText('Sans réponse');
  await expect(toasts).toHaveCount(0);
  expect(await sons()).toBe(avant);

  // La question d'un ticket, annoncée ici : la pile ne couvre pas la saisie collée.
  const interroger = async (texte) => {
    kabiri.demander('1', 'AskUserQuestion', { questions: [{ question: texte }] });
    await expect(toast(texte)).toBeVisible();
  };
  const recouvre = () => couvre(page.locator('.toasts'), page.locator('.collee'));
  const degagee = () => expect.poll(recouvre, { message: 'saisie couverte' }).toBe(false);
  expect(page.viewportSize()).toEqual({ width: 1280, height: 720 });
  await interroger('Quelle base ?');
  await degagee();
  // Fil long, défilé jusqu'au bout.
  await defiler(page, 100000);
  await degagee();
  // Fil vide : la saisie est toujours en bas, la pile passe au-dessus. Puis un message en cours.
  await cliquerSansConfirmation(page, bouton(page, 'Nouvelle discussion'));
  await expect(filDe(page)).toHaveCount(0);
  await degagee();
  await expect
    .poll(async () => (await page.locator('.toasts').boundingBox()).y)
    .toBeLessThan(await yDe(page.locator('.collee')));
  await envoyerLeMessage(page, 'Et maintenant ?');
  await expect(agents(page).getByText(ATTENTE)).toBeVisible();
  const neuve = await idRecu(page);
  await degagee();
  // Trois toasts n'y tiennent plus : la pile passe au-dessus, fil vide compris.
  await interroger('Quel port ?');
  await interroger('Quel nom ?');
  await expect(toasts).toHaveCount(3);
  await degagee();
  expect((await poster(context, { action: 'arreter', discussion: neuve })).ok()).toBe(true);
  await cliquerSansConfirmation(page, bouton(page, 'Nouvelle discussion'));
  await expect(filDe(page)).toHaveCount(0);
  await expect(toasts).toHaveCount(3);
  await degagee();
  // Remonté dans un fil long, à toutes les largeurs : ni « Aller en bas » ni la saisie couverts.
  await page.evaluate((hash) => {
    location.hash = hash;
  }, `#/discussion/${id}`);
  await expect(deMoi(page).last()).toContainText('Encore ?');
  // Placé en bas après son dessin : remonter avant serait annulé.
  await enBas(page);
  for (const width of [390, 768, 1280]) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 720 });
    // La taille prise en compte d'abord : un fil qui suivait est remis en bas.
    await dessin(page);
    await remonter(page);
    await expect(toasts).toHaveCount(3);
    await degagee();
    await expect
      .poll(() => couvre(page.locator('.toasts'), allerEnBas(page)), { message: `${width}` })
      .toBe(false);
  }
});

test('REQ072_AC1_AC5_AC8 REQ107_AC9 la part du contexte utilisée est écrite à côté du coût, sans annonce', async ({
  page,
}) => {
  livrer();
  const autre = 'a'.repeat(64);
  const ecrire = (id, contexte) =>
    kabiri.ecrire(filDeId(id), {
      titre: id === autre ? 'Ancienne' : 'Mesurée',
      session: null,
      cout_anterieur: 0,
      cout_session: 0.42,
      ...contexte,
      messages: [echangeEcrit('m', 'Une idée', 'Vu.')],
    });
  ecrire('premiere', { contexte: 34.2 });
  ecrire(autre, {});
  const mesures = page.locator('.discussion .outils p');
  const seul = 'Coût estimé de la discussion : au moins 0,38 €';
  const mcp = ' · MCP : aucun · Choisir les MCP';
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`${kabiri.adresse}/#/discussion/premiere`);
  await expect(mesures).toHaveText(`${seul} · Contexte utilisé : 34 %${mcp}`);
  await expect(mesures).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  // Du texte, avec le seul lien des MCP : rien n'est annoncé.
  await expect(mesures.locator('a, button, [tabindex]')).toHaveText(['Choisir les MCP']);
  const annonce = page.locator('[role="status"], [role="alert"], [aria-live]');
  await expect(annonce.filter({ hasText: 'Contexte utilisé' })).toHaveCount(0);

  // Une nouvelle mesure, plus basse : le focus reste dans la saisie.
  await champDe(page).fill('La suite');
  ecrire('premiere', { contexte: 0.3 });
  await expect(mesures).toHaveText(`${seul} · Contexte utilisé : moins de 1 %${mcp}`);
  await expect(champDe(page)).toBeFocused();
  await expect(champDe(page)).toHaveValue('La suite');

  // Sans mesure, dans un fil d'avant ou un fil vide : rien.
  await aller(page, autre);
  await expect(titreDe(page)).toHaveText('Ancienne');
  await expect(mesures).toHaveText(`${seul}${mcp}`);
  await aller(page, 'nouvelle');
  await expect(mesures).toHaveText(`Coût estimé de la discussion : 0,00 €${mcp}`);

  // Commencée avant les tokens : une nouvelle réponse comptée n'en donne pas le total.
  await aller(page, 'premiere');
  await champDe(page).fill('Encore');
  await bouton(page, 'Envoyer').click();
  await repondre(1, 'Oui.', 0.5, 460_000);
  await expect(mesures).toContainText('au moins 0,45 €');
  await expect(mesures).not.toContainText('tokens');
  // Une sélection du montant reste tant qu'il ne change pas.
  await cout(page).evaluate((e) => {
    const montant = e.lastChild;
    getSelection().setBaseAndExtent(montant, 3, montant, montant.length);
  });
  // Le contexte change dans le même dessin : une fois affiché, le coût a été redessiné.
  kabiri.ecrire(FICHIER, { ...JSON.parse(fichier(page)), contexte: 12 });
  await expect(mesures).toContainText('Contexte utilisé : 12 %');
  expect(await page.evaluate(() => getSelection().toString())).toMatch(/au moins 0,45\s€/);
});

test('REQ107_AC12_AC16 REQ053_AC22 : à 390 px, le coût et ses tokens tiennent, dans les deux thèmes', async ({
  page,
}) => {
  livrer();
  const courts = Array.from({ length: 39 }, (_, i) => echangeEcrit(`m${i}`, `Message ${i}`, 'Vu.'));
  kabiri.ecrire(FICHIER, {
    titre: 'Partager une recette sans créer de compte',
    session: null,
    cout_anterieur: 0,
    cout_session: 0.42,
    tokens: { anterieurs: 0, session: 460_000 },
    messages: [...courts, echangeEcrit('z', 'La fin', '[Un lien](https://exemple.fr/1)')],
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(`${kabiri.adresse}/#/discussion/premiere`);
  const fixes = [titreDe(page), cout(page), champDe(page), bouton(page, 'Envoyer')];
  const places = () => Promise.all(fixes.map((lieu) => lieu.boundingBox()));
  const debute = 'Coût estimé : au moins 0,38 € · 460 k tokens';
  for (const theme of ['Passer au thème clair', 'Passer au thème sombre']) {
    // « de la discussion » est masqué : ce qu'on lit commence par le coût et ses tokens.
    await expect(cout(page)).toHaveText(debute, { useInnerText: true });
    await expect(filDe(page).getByRole('link', { name: 'Un lien' })).toBeVisible();
    for (const lieu of fixes) await expect(lieu).toBeInViewport({ ratio: 1 });
    expect(await debordement(page)).toBe(0);
    const avant = await places();
    await defiler(page, 0);
    expect(await positionDe(page)).toBe(0);
    expect(await places()).toEqual(avant);
    expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBe(0);
    // Le lien atteint au clavier est entier, dans la zone du fil.
    await zoneDe(page).focus();
    await page.keyboard.press('Tab');
    const lien = filDe(page).getByRole('link', { name: 'Un lien' });
    await expect(lien).toBeFocused();
    await expect(lien).toBeInViewport({ ratio: 1 });
    const [zone, boite] = await Promise.all([zoneDe(page).boundingBox(), lien.boundingBox()]);
    expect(boite.y).toBeGreaterThanOrEqual(zone.y);
    expect(boite.y + boite.height).toBeLessThanOrEqual(zone.y + zone.height);
    await page.getByRole('button', { name: theme }).click();
  }
});

test('REQ073_AC5_AC7_AC11_AC12_AC14_REQ054_AC10 : les MCP de la discussion, du choix à leur état après une réponse', async ({
  page,
}) => {
  livrer();
  const liste = (...noms) =>
    kabiri.ecrire('faux-mcp/liste', noms.map((name) => ({ name, status: 'connected' })));
  const noms = ['playwright', 'notion', 'figma', 'claude.ai Notion'];
  liste(...noms);
  const mesures = page.locator('.discussion .outils p');
  const lien = page.getByRole('link', { name: 'Choisir les MCP' });
  const avecMcp = (cout, mcp) => `Coût estimé de la discussion : ${cout} · MCP : ${mcp} · Choisir les MCP`;
  const SANS_COUT = '0,00 €';
  const UN = 'au moins 0,09 €';
  const tous = 'claude.ai Notion, figma, notion, playwright';
  // Les MCP, hors celui de Kabiri, que la session de ce rang peut appeler.
  const autorises = (rang) =>
    argument(rang, '--allowedTools')
      .split(',')
      .filter((outil) => outil.startsWith('mcp__') && !outil.startsWith('mcp__kabiri__'));
  // La session finit, après avoir dit au début l'état de ses MCP.
  const finirAvec = async (rang, etats) => {
    await kabiri.attendreSession(rang);
    const serveurs = Object.entries(etats).map(([name, status]) => ({ name, status }));
    appendFileSync(
      kabiri.session(rang, 'flux'),
      `${JSON.stringify({ type: 'system', subtype: 'init', mcp_servers: serveurs })}\n`,
    );
    // Le coût annoncé est celui de la session entière, reprise comprise.
    await repondre(rang, `Réponse ${rang}.`, rang / 10);
    await expect(agents(page).last()).toContainText(`Réponse ${rang}.`);
  };

  // Fil vide : aucun MCP, et l'aide dit ce qu'un MCP coché change.
  await page.goto(`${kabiri.adresse}/#/discussion`);
  await expect(mesures).toHaveText(avecMcp(SANS_COUT, 'aucun'));
  await expect(page.locator('.discussion')).toContainText(
    'Il ne modifie rien, sauf avec un MCP que tu as coché dans « Configuration ».',
  );
  await expect(lien).toHaveAttribute('href', '#/configuration');

  // Choisir dans « Configuration », puis revenir : la liste est à jour, sans recharger.
  await page.evaluate(() => {
    window.sansRecharger = true;
  });
  await lien.click();
  await expect(page).toHaveURL(/#\/configuration$/);
  const enregistres = () =>
    existsSync(enMemoire('mcp.json'))
      ? JSON.parse(readFileSync(enMemoire('mcp.json'), 'utf8')).discussion.length
      : 0;
  for (const [i, nom] of noms.entries()) {
    await page.getByRole('checkbox', { name: `Rendre ${nom} utilisable en discussion` }).check();
    await expect.poll(enregistres).toBe(i + 1);
  }
  await page.getByRole('link', { name: 'Discussion', exact: true }).click();
  await expect(mesures).toHaveText(avecMcp(SANS_COUT, tous));
  expect(await page.evaluate(() => window.sansRecharger)).toBe(true);

  // Dans une discussion nouvelle, le choix vaut dès le premier message ; « figma » n'est plus dans
  // Claude Code.
  liste('playwright', 'notion', 'claude.ai Notion');
  await envoyerLeMessage(page, 'Regarde Notion.');
  await kabiri.attendreSession(1);
  const premiers = ['mcp__claude_ai_Notion__*', 'mcp__figma__*', 'mcp__notion__*', 'mcp__playwright__*'];
  expect(autorises(1)).toEqual(premiers);
  // Décoché pendant la réponse : elle garde ses MCP.
  const choix = JSON.parse(readFileSync(enMemoire('mcp.json'), 'utf8'));
  kabiri.ecrire('mcp.json', { ...choix, discussion: ['claude.ai Notion', 'figma', 'notion'] });
  await expect(mesures).toContainText('MCP : claude.ai Notion, figma, notion · ');
  expect(autorises(1)).toEqual(premiers);
  kabiri.ecrire('mcp.json', choix);
  await finirAvec(1, { notion: 'failed', 'claude.ai Notion': 'needs-auth', playwright: 'connected' });
  const etats = 'claude.ai Notion (à connecter), figma (introuvable), notion (en échec), playwright';
  await expect(mesures).toHaveText(avecMcp(UN, etats));
  await page.reload();
  await expect(mesures).toHaveText(avecMcp(UN, etats));

  // La liste n'est dans aucune zone annoncée ; son lien précède « Nouvelle discussion ».
  const annonce = page.locator('[role="status"], [role="alert"], [aria-live]');
  await expect(annonce.filter({ hasText: 'MCP :' })).toHaveCount(0);
  await lien.focus();
  await page.keyboard.press('Tab');
  await expect(bouton(page, 'Nouvelle discussion')).toBeFocused();

  // Dans la discussion commencée, le choix vaut au message suivant ; l'état reste jusqu'à sa
  // réponse.
  kabiri.ecrire('mcp.json', { ...choix, discussion: ['notion', 'playwright'] });
  await expect(mesures).toHaveText(avecMcp(UN, 'notion (en échec), playwright'));
  await envoyerLeMessage(page, 'Encore.');
  await kabiri.attendreSession(2);
  expect(autorises(2)).toEqual(['mcp__notion__*', 'mcp__playwright__*']);
  await finirAvec(2, { notion: 'connected', playwright: 'connected' });
  await expect(mesures).toHaveText(avecMcp('au moins 0,18 €', 'notion, playwright'));

  // Fichier illisible : la page le dit, la discussion répond sans aucun MCP coché.
  const bon = readFileSync(enMemoire('mcp.json'), 'utf8');
  await page.evaluate(() => {
    window.sansRecharger = true;
  });
  kabiri.ecrire('mcp.json', 'abîmé');
  const illisible = 'aucun, le fichier .kabiri/mcp.json est illisible';
  await expect(mesures).toHaveText(avecMcp('au moins 0,18 €', illisible));
  await envoyerLeMessage(page, 'Et maintenant ?');
  await kabiri.attendreSession(3);
  expect(autorises(3)).toEqual([]);
  await finirAvec(3, {});
  // Réparé : la mention part sans recharger.
  kabiri.ecrire('mcp.json', bon);
  await expect(mesures).toHaveText(avecMcp('au moins 0,27 €', 'notion, playwright'));
  expect(await page.evaluate(() => window.sansRecharger)).toBe(true);
});
