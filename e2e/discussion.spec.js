// V-016 — Discussion : écrire, lire et recommencer ; sans produit et fil illisible (P-018, P-019).
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, lancerKabiri } from './aides.js';

const FICHIER = 'factory/suivis/discussion.json';
const VIDE = "Écris ton message avant de l'envoyer.";
const TROP_LONG = 'Message trop long : 4 000 caractères au plus.';
const ATTENTE = "L'agent prépare sa réponse…";

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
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
const cout = (page) => page.getByText(/^Coût estimé de la discussion/);
const ligneEtat = (page) => page.locator('.collee [role="status"]');
const poster = (context, corps) =>
  context.request.post(`${kabiri.adresse}/api/discussion`, {
    headers: { Origin: kabiri.adresse },
    data: corps,
  });
const fichier = () => readFileSync(join(kabiri.dossier, '.kabiri', FICHIER), 'utf8');

// La réponse du faux claude à la session de ce rang.
async function repondre(rang, result, total_cost_usd) {
  await kabiri.attendreSession(rang);
  kabiri.finir(rang, JSON.stringify({ is_error: false, result, total_cost_usd }));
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

// La question posée par `confirm()`, et la réponse qu'on lui donne.
async function confirmer(page, element, accepter) {
  const demande = page.waitForEvent('dialog');
  const clic = element.click();
  const dialogue = await demande;
  const message = dialogue.message();
  await (accepter ? dialogue.accept() : dialogue.dismiss());
  await clic;
  return message;
}

test('REQ053_AC1_AC2_AC10_AC13_AC14_AC15_AC18_AC20 REQ055_AC9 : écrire, lire la réponse, relancer, recommencer (P-018)', async ({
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
  await expect(page.getByRole('heading', { name: 'Discussion', exact: true })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
  await expect(
    page.getByText(
      "Écris une idée, même vague. L'agent lit le projet, cherche sur le net et te conseille. Il ne modifie rien.",
    ),
  ).toBeVisible();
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

  // Sans confirmation, rien ne change.
  await champ.fill('Gardé');
  const demande = 'Commencer une nouvelle discussion\u00a0? Le fil actuel sera effacé pour de bon.';
  expect(await confirmer(page, nouvelle, false)).toBe(demande);
  await expect(deMoi(page)).toHaveCount(2);
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : au moins 0,50 $');

  // Un échec : le message de Kabiri tel quel, en alerte, le fil reste.
  const echec = "La discussion n'a pas changé. L'agent répond encore. Réessaie.";
  await page.route('**/api/discussion', (route) => route.fulfill({ status: 400, json: { erreur: echec } }));
  await confirmer(page, nouvelle, true);
  await expect(page.getByRole('alert')).toHaveText(echec);
  await expect(page.getByRole('alert').locator('b')).toHaveText("La discussion n'a pas changé.");
  await expect(deMoi(page)).toHaveCount(2);
  await page.unroute('**/api/discussion');

  // Acceptée : fil vide, coût à zéro, le focus dans le champ, le texte gardé.
  await confirmer(page, nouvelle, true);
  await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
  await expect(filDe(page)).toHaveCount(0);
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : 0,00 $');
  await expect(nouvelle).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(champ).toBeFocused();
  await expect(champ).toHaveValue('Gardé');
  // Avec une session neuve.
  await envoyer.click();
  await kabiri.attendreSession(3);
  expect(argument(3, '--session-id')).not.toBe(argument(1, '--session-id'));
});

test('REQ053_AC11_AC21 REQ055_AC8_AC12 : sans produit livré, puis repartir d’un fil illisible (P-019)', async ({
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
  kabiri.ecrire(FICHIER, '{ abîmé');
  await page.goto(`${kabiri.adresse}/#/discussion`);
  const avis = page.getByRole('alert').filter({ hasText: 'illisible' });
  const nouvelle = avis.getByRole('button', { name: 'Nouvelle discussion' });
  await expect(avis.locator('span')).toHaveText(
    'Le fil de la discussion est illisible. Kabiri ne touche pas au fichier .kabiri/factory/suivis/discussion.json. Répare-le, ou commence une nouvelle discussion : elle le remplacera.',
  );
  await expect(bouton(page, 'Nouvelle discussion')).toHaveCount(1);
  const envoyer = bouton(page, 'Envoyer');
  await expect(envoyer).toHaveAttribute('disabled', '');
  await expect(envoyer).toHaveAccessibleDescription('Le fil est illisible : aucun message ne peut partir.');
  await expect(cout(page)).toBeHidden();
  await expect(filDe(page)).toHaveCount(0);
  expect((await poster(context, { action: 'envoyer', texte: 'Une idée' })).status()).toBe(400);

  const demande = 'Commencer une nouvelle discussion\u00a0? Le fichier illisible sera remplacé pour de bon.';
  expect(await confirmer(page, nouvelle, false)).toBe(demande);
  await expect(avis).toBeVisible();
  expect(fichier()).toBe('{ abîmé');

  await confirmer(page, nouvelle, true);
  await expect(page.getByRole('heading', { name: 'De quoi veux-tu discuter ?' })).toBeVisible();
  await expect(avis).toHaveCount(0);
  await expect(cout(page)).toHaveText('Coût estimé de la discussion : 0,00 $');
  await expect(envoyer).toBeEnabled();
  await expect(champDe(page)).toBeFocused();
  expect(JSON.parse(fichier()).messages).toEqual([]);
});

test('REQ053 : « Renvoyer » sur le seul dernier message, qui revient en haut de la fenêtre', async ({ page }) => {
  livrer();
  const message = (id, texte, etat, autres) => ({
    id,
    date: '2026-12-01T10:00:00Z',
    texte,
    etat,
    cause: null,
    questions: [],
    reponse: null,
    ...autres,
  });
  const longue = Array.from({ length: 40 }, (_, i) => `- Source ${i}`).join('\n');
  kabiri.ecrire(FICHIER, {
    session: '00000000-0000-4000-8000-000000000000',
    cout_anterieur: 0,
    cout_session: 0,
    messages: [
      message('a', 'Un', 'repondu', { reponse: { date: '2026-12-01T10:01:00Z', texte: longue } }),
      message('b', 'Deux', 'arrete'),
      message('c', 'Trois', 'interrompu'),
      message('d', 'Quatre', 'erreur', { cause: 'limite atteinte.' }),
    ],
  });
  await page.goto(`${kabiri.adresse}/#/discussion`);
  await expect(deMoi(page)).toHaveCount(4);
  await enHaut(page);
  for (const [rang, pastille, phrase] of [
    [1, 'Arrêté', 'Tu as arrêté la réponse.'],
    [2, 'Interrompu', "Kabiri s'est arrêté pendant la réponse."],
    [3, 'Sans réponse', 'Claude Code a rendu une erreur : limite atteinte.'],
  ]) {
    await expect(deMoi(page).nth(rang).locator('.pastille-s')).toHaveText(pastille);
    await expect(deMoi(page).nth(rang).locator('.suite p')).toHaveText(phrase);
  }
  const renvoyer = bouton(page, 'Renvoyer');
  await expect(renvoyer).toHaveCount(1);
  await expect(deMoi(page).last().getByRole('button', { name: 'Renvoyer' })).toBeVisible();

  await champDe(page).fill('En cours de saisie');
  await page.evaluate(() => scrollTo(0, 0));
  await renvoyer.click();
  await expect(filDe(page).getByText(ATTENTE)).toBeVisible();
  await expect(renvoyer).toHaveCount(0);
  await enHaut(page);
  await expect(champDe(page)).toHaveValue('En cours de saisie');
  await kabiri.attendreSession(1);
});
