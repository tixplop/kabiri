// V-016 — Discussion : écrire, lire, questions, arrêt, reprise et recommencer ; sans produit et fil
// illisible (P-018, P-019) ; fil long sur trois largeurs.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { annonces, bouton, ecouterSons, espionner, lancerKabiri, lancerTraitement } from './aides.js';

const FICHIER = 'factory/suivis/discussion.json';
const VIDE = "Écris ton message avant de l'envoyer.";
const TROP_LONG = 'Message trop long : 4 000 caractères au plus.';
const ATTENTE = "L'agent prépare sa réponse…";
const SUITE = 'Tu pourras envoyer la suite après sa réponse.';
const QUESTION = "L'agent te pose une question. Réponds-lui dans le fil, ou arrête la réponse.";
const SANS_REPONSE = 'Pas de réponse. Le détail est dans le fil.';

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri({ titre: true });
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
});
test.afterEach(() => kabiri?.arreter());

// Un produit livré : un plan et un tag.
function livrer() {
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  const git = (...args) =>
    execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd: kabiri.dossier });
  git('init', '--quiet');
  git('commit', '--quiet', '--allow-empty', '-m', 'v');
  git('tag', 'v0.1.0');
}

const champDe = (page) => page.getByRole('textbox', { name: 'Ton message' });
const filDe = (page) => page.getByRole('list', { name: 'Fil de la discussion' });
const deMoi = (page) => filDe(page).locator('.echange.toi');
const titreDe = (page) => page.locator('.discussion h2');
const cout = (page) => page.getByText(/^Coût estimé de la discussion/);
const ligneEtat = (page) => page.locator('.collee [role="status"]');
const poster = (context, corps) =>
  context.request.post(`${kabiri.adresse}/api/discussion`, {
    headers: { Origin: kabiri.adresse },
    data: corps,
  });
const enMemoire = (nom) => join(kabiri.dossier, '.kabiri', nom);
const REPERE = 'factory/suivis/discussion-ouverte';
// Le fil ouvert, celui que le repère désigne.
const fichier = () => {
  const ouvert = existsSync(enMemoire(REPERE))
    ? `factory/suivis/discussions/${readFileSync(enMemoire(REPERE), 'utf8')}.json`
    : FICHIER;
  return readFileSync(enMemoire(ouvert), 'utf8');
};
// L'identifiant du repère ; `null` pour la première discussion.
const repere = () => (existsSync(enMemoire(REPERE)) ? readFileSync(enMemoire(REPERE), 'utf8') : null);
// La page suit le repère : lui rendre un identifiant montre de nouveau cette discussion, sans
// recharger.
function montrer(id) {
  if (id) writeFileSync(enMemoire(REPERE), id);
  else rmSync(enMemoire(REPERE));
  kabiri.relire();
}

// La réponse du faux claude à la session de ce rang.
async function repondre(rang, result, total_cost_usd) {
  await kabiri.attendreSession(rang);
  kabiri.finir(rang, JSON.stringify({ is_error: false, result, total_cost_usd }));
}
async function repondreErreur(rang, result) {
  await kabiri.attendreSession(rang);
  kabiri.finir(rang, JSON.stringify({ is_error: true, result }));
}
const argument = (rang, nom) => {
  const appel = readFileSync(kabiri.session(rang, 'arguments'), 'utf8').split('\0');
  return appel[appel.indexOf(nom) + 1];
};

// Le dernier message de l'humain est en haut de la fenêtre, ou aussi haut que la page le permet.
const enHaut = (page) =>
  expect
    .poll(
      async () => {
        const { y } = await deMoi(page).last().boundingBox();
        const auBout = await page.evaluate(() => scrollY + innerHeight >= document.body.scrollHeight - 1);
        return y >= -2 && (y <= 2 || (auBout && y < 120));
      },
      { message: 'défilement' },
    )
    .toBe(true);

const agents = (page) => filDe(page).locator('.echange.agent');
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

test('REQ053_AC1_AC2_AC10_AC13_AC14_AC15_AC18_AC20 REQ065_AC11 REQ055_AC9 REQ056_AC15 REQ064_AC7_AC12 : écrire, lire la réponse, relancer, recommencer (P-018)', async ({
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
  await expect(titreDe(page)).toHaveText('Nouvelle discussion');
  await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
  await expect(page.getByText(/^Écris une idée/)).toHaveText(
    "Écris une idée, même vague. L'agent lit le projet, cherche sur le net et te conseille. Il ne modifie rien. Quand l'idée est mûre, demande-lui des tickets\u00a0: tu les relis avant de les créer.",
    { useInnerText: true },
  );
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : 0,00 $');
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
  await expect(filDe(page).getByText(ATTENTE)).toBeVisible();
  await expect(envoyer).toBeDisabled();
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(envoyer).toHaveAccessibleDescription('Tu pourras envoyer la suite après sa réponse.');
  await expect(nouvelle).toHaveAttribute('disabled', '');
  await expect(nouvelle).toHaveAccessibleDescription('Attends la fin de la réponse, ou arrête-la.');
  await expect(arreter).toBeEnabled();
  await expect(champ).toBeEditable();
  const second = await poster(context, { action: 'envoyer', texte: 'Et aussi ?' });
  expect(second.status()).toBe(400);
  expect((await second.json()).erreur).toBe(refus);
  expect(JSON.parse(fichier()).messages).toHaveLength(1);

  const noeud = await deMoi(page).elementHandle();

  // La réponse, d'un bloc et mise en forme ; assez longue pour dépasser la fenêtre.
  const sources = Array.from({ length: 40 }, (_, i) => `- Source ${i}`).join('\n');
  await repondre(1, `Je conseille **un lien secret**.\n\n${sources}`, 0.42);
  const reponse = filDe(page).locator('.echange.agent .texte-md');
  await expect(reponse.locator('b')).toHaveText('un lien secret');
  await expect(reponse.getByRole('listitem')).toHaveCount(40);
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : au moins 0,42 $');
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  await expect(page.getByText(ATTENTE)).toHaveCount(0);
  await expect(envoyer).toBeEnabled();
  await expect(nouvelle).toBeEnabled();
  await expect(arreter).toHaveCount(0);
  await expect(page).toHaveTitle(titre);
  // Le message n'est pas refait : une sélection de son texte reste.
  expect(await deMoi(page).evaluate((actuel, avant) => actuel === avant, noeud)).toBe(true);

  // Relance : la même session, et le message envoyé vient en haut de la fenêtre.
  await champ.fill('Combien de temps doit-il marcher ?');
  await envoyer.click();
  await expect(deMoi(page)).toHaveCount(2);
  await expect(ligneEtat(page)).toHaveText('Tu pourras envoyer la suite après sa réponse.');
  await enHaut(page);
  await champ.fill('La suite');
  // La saisie est gardée en changeant d'onglet ; au retour, le dernier message est en haut.
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();
  await expect(champ).toHaveCount(0);
  await page.getByRole('link', { name: 'Discussion', exact: true }).click();
  await expect(champ).toHaveValue('La suite');
  await enHaut(page);
  await repondre(2, 'Trente jours.', 0.5);
  await expect(reponse.last()).toHaveText('Trente jours.');
  expect(argument(2, '--resume')).toBe(argument(1, '--session-id'));
  await expect(champ).toHaveValue('La suite');
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");

  // Une réponse d'avant l'ouverture de la page n'est pas annoncée ; une adresse ouverte
  // directement montre le dernier message.
  await page.reload();
  await expect(deMoi(page)).toHaveCount(2);
  await enHaut(page);
  await expect(ligneEtat(page)).toHaveText('');

  await champ.fill('Gardé');
  // Un échec : le message de Kabiri tel quel, en alerte, le fil reste.
  const echec = "La discussion n'a pas changé. L'agent répond encore. Réessaie.";
  await page.route('**/api/discussion', (route) => route.fulfill({ status: 400, json: { erreur: echec } }));
  await cliquerSansConfirmation(page, nouvelle);
  await expect(page.getByRole('alert')).toHaveText(echec);
  await expect(page.getByRole('alert').locator('b')).toHaveText("La discussion n'a pas changé.");
  await expect(deMoi(page)).toHaveCount(2);
  await page.unroute('**/api/discussion');

  // Un clic suffit : fil vide, coût à zéro, le focus dans le champ, le texte resté avec l'ancienne.
  const ancienne = repere();
  await cliquerSansConfirmation(page, nouvelle);
  await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
  await expect(filDe(page)).toHaveCount(0);
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : 0,00 $');
  await expect(nouvelle).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(champ).toBeFocused();
  await expect(champ).toHaveValue('');
  const neuve = repere();
  await champ.fill('Autre idée');
  montrer(ancienne);
  await expect(deMoi(page)).toHaveCount(2);
  await expect(champ).toHaveValue('Gardé');
  montrer(neuve);
  await expect(filDe(page)).toHaveCount(0);
  await expect(champ).toHaveValue('Autre idée');

  // Un refus qui arrive quand la page en montre une autre : il est pour la discussion du départ.
  montrer(ancienne);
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
  montrer(neuve);
  await expect(filDe(page)).toHaveCount(0);
  await expect(envoyer).toBeEnabled();
  const reponseRefusee = page.waitForResponse('**/api/discussion');
  lacher();
  await reponseRefusee;
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(champ).toHaveValue('Autre idée');
  montrer(ancienne);
  await expect(page.getByRole('alert')).toHaveText(refus);
  await expect(champ).toHaveValue('Gardé');
  await page.unroute('**/api/discussion');
  montrer(neuve);
  await expect(filDe(page)).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(0);
  // Avec une session neuve.
  await envoyer.click();
  await kabiri.attendreSession(3);
  expect(argument(3, '--session-id')).not.toBe(argument(1, '--session-id'));
});

test('REQ064_AC4_AC5_AC9_AC13_AC14 : le début du message, puis le titre reçu', async ({ page, context }) => {
  livrer();
  writeFileSync(join(kabiri.titre, 'attendre'), '');
  await page.setViewportSize({ width: 1280, height: 400 });
  await page.goto(`${kabiri.adresse}/#/discussion`);
  const autre = await context.newPage();
  await autre.goto(`${kabiri.adresse}/#/discussion`);
  await expect(titreDe(autre)).toHaveText('Nouvelle discussion');

  // En attendant le titre : le début du premier message, sur une ligne, la balise en texte.
  await envoyerLeMessage(page, 'Partager <b>une  recette</b>\n\navec   mes amis, sans créer de compte ?');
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
});

test('REQ053_AC11_AC20_AC21 REQ055_AC8_AC12_AC21 REQ064_AC12 : sans produit livré, puis repartir d’un fil illisible (P-019)', async ({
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
  const refuse = await poster(context, { action: 'envoyer', texte: 'Une idée' });
  expect(refuse.status()).toBe(400);
  expect((await refuse.json()).erreur).toBe(
    "Message non envoyé : il n'y a pas encore de produit livré. Commence par l'atelier.",
  );
  await bouton(page, "Ouvrir l'Atelier").click();
  await expect(page).toHaveURL(/#\/atelier$/);

  livrer();
  // Le fil d'avant, puis celui d'une autre discussion, au nom le plus long.
  const id = 'a'.repeat(64);
  const fils = [FICHIER, `factory/suivis/discussions/${id}.json`];
  const avis = page.getByRole('alert').filter({ hasText: 'illisible' });
  const nouvelle = avis.getByRole('button', { name: 'Nouvelle discussion' });
  const envoyer = bouton(page, 'Envoyer');
  for (const fil of fils) {
    kabiri.ecrire(fil, '{ abîmé');
    if (fil !== FICHIER) kabiri.ecrire(REPERE, id);
    await page.goto(`${kabiri.adresse}/#/discussion`);
    await page.reload();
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
    expect((await poster(context, { action: 'envoyer', texte: 'Une idée' })).status()).toBe(400);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 720 });
      await expect(nouvelle).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth), `${width} px`).toBe(width);
    }

    await cliquerSansConfirmation(page, nouvelle);
    await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
    await expect(avis).toHaveCount(0);
    await expect(cout(page)).toHaveText('Coût estimé de la discussion : 0,00 $');
    await expect(envoyer).toBeEnabled();
    await expect(champDe(page)).toBeFocused();
    // Le fichier illisible reste tel quel.
    expect(readFileSync(enMemoire(fil), 'utf8')).toBe('{ abîmé');
  }
});

test('REQ053_AC3_AC6_AC8_AC16_AC17_AC18 REQ010_AC1 : question, arrêt, renvoi et erreur (P-018)', async ({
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
  // Ni notification, ni toast, ni son, ni avis, ni titre changé.
  const rienNAnnonce = async () => {
    expect(await annonces(page)).toEqual([]);
    expect(await page.evaluate(() => window.sons)).toEqual([]);
    await expect(page.locator('.toast')).toHaveCount(0);
    await expect(page.locator('.avis')).toHaveCount(0);
    await expect(page).toHaveTitle(titre);
  };

  // La question, dans le fil, sans option cochée.
  await envoyerLeMessage(page, 'Combien de temps doit-il marcher ?');
  await kabiri.attendreSession(2);
  await expect(agents(page).getByText(ATTENTE)).toBeVisible();
  const durée = question('Durée du lien', 'À qui comptes-tu envoyer ces liens ?', 'À des proches', 'À tous');
  const decision = demander(durée);
  const carte = groupe(page, 'Durée du lien');
  await expect(carte.getByText(durée.question)).toBeVisible();
  for (const { label, description } of durée.options) {
    await expect(carte.getByRole('radio', { name: label })).not.toBeChecked();
    await expect(carte.getByText(description)).toBeVisible();
  }
  await expect(carte.getByRole('textbox', { name: 'Autre réponse ou précisions' })).toBeEditable();
  await expect(pastilleDe(agents(page))).toHaveText('Question');
  await expect(pastilleDe(agents(page))).toHaveClass('pastille-s majeure');
  await expect(ligneEtat(page)).toHaveText(QUESTION);
  await expect(page.getByText(ATTENTE)).toHaveCount(0);
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(envoyer).toHaveAccessibleDescription(QUESTION);
  await expect(arreter).toBeEnabled();
  await rienNAnnonce();
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'En cours' })).toBeVisible();
  await rienNAnnonce();
  await page.getByRole('link', { name: 'Discussion', exact: true }).click();

  // Sans réponse : l'erreur sous la question, rien ne part.
  envois.length = 0;
  const repondreIci = bouton(page, 'Envoyer la réponse');
  await repondreIci.click();
  await expect(carte.getByRole('alert')).toHaveText(
    'Choisis une réponse, ou écris la tienne : « Durée du lien ».',
  );
  expect(envois).toEqual([]);

  // Répondue : la réponse arrive à l'agent, qui continue ; la question et elle restent.
  await carte.getByRole('radio', { name: 'À des proches' }).check();
  await repondreIci.click();
  expect((await decision).updatedInput.answers).toEqual({ [durée.question]: 'À des proches' });
  const finie = agents(page).first();
  await expect(finie.locator('.repondu')).toHaveText([
    'Durée du lien',
    durée.question,
    'Ta réponse : À des proches',
  ]);
  await expect(page.getByRole('radio')).toHaveCount(0);
  await expect(repondreIci).toHaveCount(0);
  await expect(pastilleDe(finie)).toHaveClass('pastille-s');
  await expect(agents(page).last().getByText(ATTENTE)).toBeVisible();
  await expect(champ).toBeFocused();
  await expect(ligneEtat(page)).toHaveText(SUITE);
  await repondre(2, 'Trente jours.', 0.1);
  await expect(agents(page).last().locator('.texte-md')).toHaveText('Trente jours.');
  await expect(finie).toContainText('Ta réponse : À des proches');
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");

  // Arrêtée pendant une question à deux sujets.
  await envoyerLeMessage(page, 'Regarde les autres carnets.');
  await kabiri.attendreSession(3);
  demander(question('Carnets', 'Lesquels ?', 'Les libres'), question('Pays', 'Où ?', 'En France'));
  await expect(bouton(page, 'Envoyer les réponses')).toBeEnabled();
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
  await arreter.click();
  await expect(bouton(page, 'Arrêt en cours…')).toBeDisabled();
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
  await expect(bouton(page, 'Envoyer les réponses')).toHaveCount(0);
  await expect(arreter).toHaveCount(0);
  await expect(ligneEtat(page)).toHaveText(SANS_REPONSE);
  for (const pid of arretes) await expect.poll(() => vivant(pid), { message: `processus ${pid}` }).toBe(false);
  expect(autres.map(vivant)).toEqual([true, true]);

  // Renvoyé : le même message, qui revient en haut ; la saisie en cours reste.
  await champ.fill('En cours de saisie');
  await page.evaluate(() => scrollTo(0, 0));
  await renvoyer.click();
  await expect(agents(page).last().getByText(ATTENTE)).toBeVisible();
  await expect(renvoyer).toHaveCount(0);
  await expect(pastilleDe(moi)).toHaveCount(0);
  await expect(deMoi(page)).toHaveCount(2);
  await enHaut(page);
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
  await rienNAnnonce();

  // Témoin : la question d'un ticket, elle, est annoncée.
  kabiri.demander('1', 'AskUserQuestion', { questions: [{ question: 'Quelle base ?' }] });
  await expect
    .poll(() => annonces(page))
    .toEqual([['#1 te pose une question', 'Quelle base ?']]);
  expect(await page.evaluate(() => window.sons.length)).toBe(1);
});

test('REQ055_AC3_AC7_AC10_AC11_AC13 : deux pages, Kabiri coupé puis relancé', async ({ page, context }) => {
  livrer();
  const autre = await context.newPage();
  await autre.setViewportSize({ width: 900, height: 500 });
  for (const p of [page, autre]) await p.goto(`${kabiri.adresse}/#/discussion`);
  const saisie = champDe(autre);
  await saisie.fill('Saisie de la seconde page');
  await saisie.focus();
  const vite = { timeout: 2000 };
  const intacte = async () => {
    await expect(saisie).toHaveValue('Saisie de la seconde page');
    await expect(saisie).toBeFocused();
  };

  // Un changement du fil apparaît sur l'autre page, sans recharger.
  await autre.evaluate(() => {
    window.sansRechargement = true;
  });
  await envoyerLeMessage(page, 'Un');
  await expect(deMoi(autre)).toContainText('Un', vite);
  await intacte();
  await kabiri.attendreSession(1);
  const premiere = demander(question('Premier', 'Un premier choix ?', 'Oui'));
  await expect(groupe(autre, 'Premier')).toBeVisible(vite);
  demander(question('Second', 'Un second choix ?', 'Non'));
  const second = groupe(autre, 'Second');
  await expect(second).toBeVisible(vite);
  await second.getByRole('radio', { name: 'Non' }).check();
  await second.getByRole('textbox').fill('Ma précision');
  await saisie.focus();
  const place = () => autre.evaluate(() => scrollY);
  await autre.evaluate(() => scrollTo(0, 60));
  expect(await place()).toBe(60);
  await groupe(page, 'Premier').getByRole('radio', { name: 'Oui' }).check();
  await agents(page)
    .filter({ has: groupe(page, 'Premier') })
    .getByRole('button', { name: 'Envoyer la réponse' })
    .click();
  await premiere;
  await expect(agents(autre).first()).toContainText('Ta réponse : Oui', vite);
  await expect(second.getByRole('radio', { name: 'Non' })).toBeChecked();
  await expect(second.getByRole('textbox')).toHaveValue('Ma précision');
  expect(await place()).toBe(60);
  await intacte();

  // La réponse reçue : ni le défilement, ni la saisie, ni la sélection ne bougent.
  await deMoi(autre).locator('.texte').evaluate((e) => getSelection().selectAllChildren(e));
  await autre.evaluate(() => scrollTo(0, 60));
  await repondre(1, Array.from({ length: 30 }, (_, i) => `- Point ${i}`).join('\n'), 0.1);
  await expect(agents(autre).last().getByRole('listitem')).toHaveCount(30, vite);
  expect(await place()).toBe(60);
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
  expect(JSON.parse(fichier()).messages.map((m) => m.texte)).toEqual(['Un', 'Deux']);
  demander(question('Troisième', 'Encore un ?', 'Peut-être'));
  const carte = groupe(page, 'Troisième');
  await carte.getByRole('radio', { name: 'Peut-être' }).check();
  const repondreIci = bouton(page, 'Envoyer la réponse');
  await kabiri.couper();
  await expect(repondreIci).toBeDisabled();
  await attribut(envoyer, arreter, repondreIci, nouvelle);
  await expect(carte.getByRole('radio', { name: 'Peut-être' })).toBeDisabled();
  await expect(carte.getByRole('radio', { name: 'Peut-être' })).toBeChecked();
  await expect(carte.getByRole('textbox')).toBeDisabled();
  await expect(champ).toBeEditable();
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

test('REQ056_AC1_AC11_AC12_AC13_REQ053_AC18_AC20_REQ057_AC2_AC3_AC9_AC10_AC11 : proposition et retouches (P-020)', async ({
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
      e.nextElementSibling?.matches('.collee'),
    ]),
  ).toEqual(['Fil de la discussion', true]);
  const dernier = filDe(page).locator('.echange').last();
  await expect(dernier).toHaveCSS('min-height', '0px');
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
  // restent. En haut d'une page haute, le navigateur ne retient rien de lui-même.
  await page.setViewportSize({ width: 1280, height: 1600 });
  await envoyerLeMessage(page, 'Et les images ?');
  await kabiri.attendreSession(2);
  await expect(filDe(page).getByText(ATTENTE)).toBeVisible();
  await page.evaluate(() => scrollTo(0, 0));
  await texteDe.evaluate((e) => {
    e.focus({ preventScroll: true });
    e.setSelectionRange(2, 5);
  });
  expect(await place()).toBe(0);
  const avant = (await texteDe.boundingBox()).y;
  await repondre(2, Array.from({ length: 30 }, (_, i) => `- Point ${i}`).join('\n'), 0.2);
  await expect(filDe(page).locator('.texte-md li')).toHaveCount(30);
  expect(await place()).toBeGreaterThan(0);
  expect(Math.abs((await texteDe.boundingBox()).y - avant)).toBeLessThanOrEqual(1);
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
  const ancienne = repere();
  await cliquerSansConfirmation(page, nouvelle);
  await expect(carte).toHaveCount(0);
  await expect(avis).toHaveCount(0);
  await expect(champ).toBeFocused();
  await expect(champ).toHaveValue('');

  // Une autre discussion puis retour : les retouches et la saisie sont là.
  const neuve = repere();
  montrer(ancienne);
  await expect(titres).toHaveText(['1. À moi']);
  await expect(champ).toHaveValue('Gardé');

  // Remplacée pendant qu'on en montre une autre : l'avis attend le retour.
  expect((await poster(context, { action: 'envoyer', texte: 'Ailleurs.' })).ok()).toBe(true);
  await kabiri.attendreSession(6);
  await expect(deMoi(page).last()).toContainText('Ailleurs.');
  montrer(neuve);
  await expect(filDe(page)).toHaveCount(0);
  await proposer(...demandes('Pendant ce temps'));
  await repondre(6, 'Refait ailleurs.', 0.55);
  await expect(carte).toHaveCount(0);
  await expect(avis).toHaveCount(0);
  montrer(ancienne);
  await expect(titres).toHaveText(['1. Pendant ce temps']);
  await expect(avis).toHaveText(REMPLACEE);
  montrer(neuve);
  await expect(filDe(page)).toHaveCount(0);
  await expect(carte).toHaveCount(0);

  // Tickets créés : ils ne sont plus annoncés ni cités, et leur remplacement ne donne pas d'avis.
  await envoyerLeMessage(page, 'Prépare le ticket.');
  await kabiri.attendreSession(7);
  await proposer(...demandes('Créé'));
  await expect(enTete).toHaveText('1 ticket proposé');
  await expect(avis).toHaveCount(0);
  await retoucher();
  const { id } = JSON.parse(fichier()).proposition;
  const creation = await poster(context, { action: 'creer', proposition: id, demandes: demandes('Créé') });
  expect(creation.ok()).toBe(true);
  await expect(ligneEtat(page)).toHaveText(SUITE);
  await repondre(7, 'Fait.', 0.6);
  await expect(ligneEtat(page)).toHaveText("L'agent a répondu.");
  await envoyerLeMessage(page, 'La suite.');
  await kabiri.attendreSession(8);
  await proposer(...demandes('Après'));
  await expect(titres).toHaveText(['1. Après']);
  await expect(avis).toHaveCount(0);
});

// Un tour de la discussion : l'agent propose ces tickets puis répond.
async function tour(context, rang, ...titres) {
  expect((await poster(context, { action: 'envoyer', texte: `Tour ${rang}` })).ok()).toBe(true);
  await kabiri.attendreSession(rang);
  await proposer(...demandes(...titres));
  await repondre(rang, 'Voici les tickets.', 0.1 * rang);
}

// La prochaine action de cette page sur la discussion attend `lacher` ; `partie` quand elle est là.
async function retenir(page) {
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
  await page.route('**/api/discussion', suite, { times: 1 });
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

test('REQ058_AC1_AC2_AC8_AC11_AC12_AC14_AC16 : créer les tickets depuis l’onglet (P-020)', async ({
  page,
  context,
}) => {
  livrer();
  kabiri.kanban(['soumettre', 'prêt'], 'Déjà là');
  await page.goto(`${kabiri.adresse}/#/discussion`);
  await expect(champDe(page)).toBeVisible();
  await tour(context, 1, 'Créer un lien', 'Ouvrir le lien', 'Retirer un lien');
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
  expect(page.url()).toBe(`${kabiri.adresse}/#/discussion`);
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

test('REQ058_AC4_AC5_AC7_AC13_AC15_REQ057_AC3 : créer depuis deux pages ouvertes', async ({
  page,
  context,
}) => {
  livrer();
  const autre = await context.newPage();
  for (const p of [autre, page]) await p.goto(`${kabiri.adresse}/#/discussion`);
  await page.bringToFront();
  await expect(champDe(page)).toBeVisible();
  const carte = propositionDe(page);
  const titres = titresDe(page);
  const refus = carte.getByRole('alert').filter({ hasText: 'Aucun ticket créé' });
  const retoucher = async () => {
    await titres.first().click();
    await carte.getByRole('textbox', { name: 'Titre' }).first().fill('À moi');
  };

  await tour(context, 1, 'Un', 'Deux');
  await expect(titres).toHaveText(['1. Un', '2. Deux']);
  await retoucher();
  const creation = bouton(page, 'Créer les 2 tickets');

  // Remplacée pendant l'envoi : la page attend la réponse, puis le dit au-dessus de la nouvelle.
  let envoi = await retenir(page);
  await creation.click();
  await envoi.partie;
  await tour(context, 2, 'Neuf');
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

  // Effacée pendant l'envoi : l'avis prend sa place.
  envoi = await retenir(page);
  await bouton(page, 'Créer le ticket').click();
  await envoi.partie;
  const ancienne = repere();
  expect((await poster(context, { action: 'nouvelle' })).ok()).toBe(true);
  await expect(propositionDe(autre)).toHaveCount(0);
  await expect(carte).toHaveCount(0);
  const refusee = page.waitForResponse('**/api/discussion');
  envoi.lacher();
  await refusee;
  // Le refus reste avec sa discussion.
  const restee = page.getByRole('alert').filter({ hasText: 'Aucun ticket créé' });
  await expect(restee).toHaveCount(0);
  const neuve = repere();
  montrer(ancienne);
  await expect(restee).toHaveText(
    "Aucun ticket créé. Cette proposition est restée dans l'ancienne discussion.",
  );
  await expect(titres).toHaveText(['1. Neuf']);
  montrer(neuve);
  await expect(carte).toHaveCount(0);
  expect(titresEcrits()).toEqual([]);

  // Recommencé ailleurs pendant qu'on est sur un autre onglet : la suivante ne remplace rien.
  await tour(context, 3, 'Avant');
  await expect(titres).toHaveText(['1. Avant']);
  // Le refus de l'ancienne discussion ne passe pas dans la suivante.
  await expect(carte.locator('.avis')).toHaveCount(0);
  await retoucher();
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();
  const lue = (voulue) =>
    page.waitForResponse(
      async (r) => r.url().endsWith('/donnees/discussion.json') && voulue((await r.json()).proposition),
    );
  const effacee = lue((proposition) => !proposition);
  expect((await poster(context, { action: 'nouvelle' })).ok()).toBe(true);
  await effacee;
  const suivante = lue((proposition) => proposition?.demandes[0].titre === 'A');
  await tour(context, 4, 'A', 'B');
  await suivante;
  // Une seule lecture à la fois : à la suivante, celle qui a la proposition est prise.
  const apres = lue(() => true);
  kabiri.relire();
  await apres;
  await page.getByRole('link', { name: 'Discussion', exact: true }).click();
  await expect(titres).toHaveText(['1. A', '2. B']);
  await expect(carte.locator('.avis')).toHaveCount(0);

  // La note ne s'écrit pas : la cause au-dessus du bouton, retouches gardées, puis réessai.
  await retoucher();
  kabiri.ecrire('discussions', 'pas un dossier');
  const reessai = bouton(page, 'Créer les 2 tickets');
  await reessai.click();
  await expect(refus).toHaveText(/^Aucun ticket créé : .*note.*\. Réessaie\.$/);
  expect((await refus.boundingBox()).y).toBeLessThan((await reessai.boundingBox()).y);
  await expect(titres).toHaveText(['1. À moi', '2. B']);
  await expect(reessai).toBeEnabled();
  expect(titresEcrits()).toEqual([]);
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
  await expect(lignesDe(page)).toHaveText(['#1 A', '#2 B']);
  await expect(carte.locator('.aide')).toHaveText(AILLEURS);
  expect(titresEcrits()).toEqual(['A', 'B']);

  // Créés depuis une autre page sans clic ici : la précision, sans prendre le focus.
  await tour(context, 5, 'C');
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
  expect(titresEcrits()).toEqual(['A', 'B', 'C']);
  await page.reload();
  await expect(lignesDe(page)).toHaveText(['#3 C']);
  await expect(carte.locator('.aide')).toHaveCount(0);

  // La réponse se perd, les tickets créés : cette page les a créés, même si le réessai rend `deja`.
  await tour(context, 6, 'D');
  await expect(titres).toHaveText(['1. D']);
  await retoucher();
  // Sans lecture du fil, la proposition reste à l'écran pour le réessai.
  await page.route('**/donnees/discussion.json', (route) => route.fulfill({ status: 500 }));
  const perdre = async (route) => {
    await route.fetch();
    await route.abort();
  };
  await page.route('**/api/discussion', perdre, { times: 1 });
  await bouton(page, 'Créer le ticket').click();
  await expect(carte.getByRole('alert').filter({ hasText: 'Kabiri ne répond pas' })).toBeVisible();
  expect(titresEcrits()).toEqual(['A', 'B', 'C', 'À moi']);
  await bouton(page, 'Créer le ticket').click();
  await expect(lignesDe(page)).toHaveText(['#4 À moi']);
  await expect(carte.locator('.aide')).toHaveCount(0);
});

test('REQ053_AC22_AC23 REQ064_AC9_AC10_AC13 : un fil long, à 390, 768 et 1280 px', async ({ page }) => {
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
  const message = (id, texte, reponse) => ({
    id,
    date: '2026-12-01T10:00:00Z',
    texte,
    etat: 'repondu',
    cause: null,
    questions: [],
    reponse: { date: '2026-12-01T10:01:00Z', texte: reponse },
  });
  // 80 caractères sans espace, avec une balise.
  const titre = `<b>${'Partagerunerecette'.repeat(5)}`.slice(0, 80);
  kabiri.ecrire(FICHIER, {
    titre,
    session: '00000000-0000-4000-8000-000000000000',
    cout_anterieur: 0,
    cout_session: 0,
    messages: [message('a', 'Un', points('Début')), message('b', 'Le dernier envoyé', large)],
  });
  const champ = champDe(page);
  const envoyer = bouton(page, 'Envoyer');
  const lien = (nom) => page.getByRole('link', { name: nom });
  // Le lien qui a le focus est entier, au-dessus de la saisie.
  const degage = async (nom) => {
    await expect(lien(nom)).toBeFocused();
    await expect(lien(nom)).toBeInViewport({ ratio: 1 });
    const saisie = await page.locator('.collee').boundingBox();
    const { y, height } = await lien(nom).boundingBox();
    expect(y + height).toBeLessThanOrEqual(saisie.y);
  };
  // Le lien juste derrière la saisie, avant d'y aller au clavier.
  const cacher = (nom) =>
    lien(nom).evaluate((a) => scrollBy(0, a.getBoundingClientRect().bottom - innerHeight + 4));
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
    await expect(deMoi(page).last()).toBeInViewport({ ratio: 0.99 });
    for (const part of [0, 0.5, 1]) {
      await page.evaluate((p) => scrollTo(0, p * (document.body.scrollHeight - innerHeight)), part);
      await expect(champ).toBeInViewport({ ratio: 1 });
      await expect(envoyer).toBeInViewport({ ratio: 1 });
    }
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

    await lien('Premier lien').evaluate((a) => {
      scrollTo(0, 0);
      a.focus({ preventScroll: true });
    });
    await cacher('Dernier lien');
    await page.keyboard.press('Tab');
    await degage('Dernier lien');
    await champ.evaluate((e) => e.focus({ preventScroll: true }));
    await cacher('Dernier lien');
    await page.keyboard.press('Shift+Tab');
    await degage('Dernier lien');
  }
});

test('REQ010_AC19_AC21_AC26_AC27_AC28_REQ053_AC8 : la discussion est annoncée hors de son onglet (P-021)', async ({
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
  await expect(page).toHaveURL(/#\/discussion$/);
  await expect(groupe(page, 'Durée').getByText(durée.question)).toBeVisible();
  await expect(toasts).toHaveCount(0);

  // Elle n'attend plus : son toast se ferme.
  await groupe(page, 'Durée').getByRole('radio', { name: 'Un mois' }).check();
  await bouton(page, 'Envoyer la réponse').click();
  await decision;
  await onglet('Kanban');
  demander(question('Pays', 'Où ?', 'En France'));
  await expect(toast(QUESTION_POSEE)).toBeVisible();
  expect((await poster(context, { action: 'arreter' })).ok()).toBe(true);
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
  await expect(page).toHaveURL(/#\/discussion$/);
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
  await page.evaluate(() => scrollTo(0, 100));
  expect(await page.evaluate(() => scrollY)).toBe(100);
  await toast(REPONSE).click();
  await expect(toasts).toHaveCount(0);
  expect(await page.evaluate(() => scrollY)).toBe(100);

  // Même onglet, mais une autre discussion affichée : annoncé.
  avant = await sons();
  await envoyerLeMessage(page, 'Et les quantités ?');
  await kabiri.attendreSession(6);
  kabiri.ecrire(REPERE, 'a'.repeat(64));
  await expect(filDe(page)).toHaveCount(0);
  await expect(toasts).toHaveCount(0);
  await repondre(6, 'Oui.', 0.4);
  await expect(toasts.locator('b')).toHaveText([REPONSE]);
  await expect(toasts.locator('.texte')).toHaveText(['Et les quantités ?']);
  expect(await sons()).toBe(avant + 1);
  await toast(REPONSE).click();
  await expect(toasts).toHaveCount(0);
  rmSync(enMemoire(REPERE));
  await expect(deMoi(page).last()).toContainText('Et les quantités ?');

  // Une réponse en erreur, depuis le Kanban : ni son ni toast.
  avant = await sons();
  await envoyerLeMessage(page, 'Encore ?');
  await kabiri.attendreSession(7);
  await onglet('Kanban');
  const erreurLue = page.waitForResponse(
    async (r) =>
      r.url().endsWith('/donnees/discussion.json') && (await r.json()).messages.at(-1).etat === 'erreur',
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
  const recouvre = async () => {
    const pile = await page.locator('.toasts').boundingBox();
    const carte = await page.locator('.collee').boundingBox();
    return (
      pile.x < carte.x + carte.width &&
      carte.x < pile.x + pile.width &&
      pile.y < carte.y + carte.height &&
      carte.y < pile.y + pile.height
    );
  };
  const degagee = () => expect.poll(recouvre, { message: 'saisie couverte' }).toBe(false);
  expect(page.viewportSize()).toEqual({ width: 1280, height: 720 });
  await interroger('Quelle base ?');
  await degagee();
  // Fil long, défilé jusqu'au bout.
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight));
  await degagee();
  // Fil vide : un toast tient sous la carte, à sa place habituelle. Puis un message en cours.
  await cliquerSansConfirmation(page, bouton(page, 'Nouvelle discussion'));
  await expect(filDe(page)).toHaveCount(0);
  await degagee();
  await expect
    .poll(async () => {
      const { y, height } = await page.locator('.toasts').boundingBox();
      return y + height;
    })
    .toBe(720 - 16);
  await envoyerLeMessage(page, 'Et maintenant ?');
  await expect(agents(page).getByText(ATTENTE)).toBeVisible();
  await degagee();
  // Trois toasts n'y tiennent plus : la pile passe au-dessus, fil vide compris.
  await interroger('Quel port ?');
  await interroger('Quel nom ?');
  await expect(toasts).toHaveCount(3);
  await degagee();
  expect((await poster(context, { action: 'arreter' })).ok()).toBe(true);
  await cliquerSansConfirmation(page, bouton(page, 'Nouvelle discussion'));
  await expect(filDe(page)).toHaveCount(0);
  await expect(toasts).toHaveCount(3);
  await degagee();
});
