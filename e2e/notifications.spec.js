// REQ-010 — les notifications du navigateur.
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { lancerKabiri } from './aides.js';

const TITRE = 'Importer une recette depuis un lien';
const QUESTION = {
  questions: [{ header: 'Stack', question: 'Quelle bibliothèque ?', options: [] }],
};

let kabiri;
test.afterEach(() => kabiri?.arreter());

// #1 en cours dans le projet « recettes ».
async function preparer(context) {
  kabiri = await lancerKabiri({ delai: 0 });
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.kanban(['soumettre', 'prêt'], TITRE);
  await kabiri.attendreSession(1);
}

// Dans la page : note les notifications et les demandes d'accord, et laisse le test la mettre en
// arrière-plan, ce qu'un navigateur sans fenêtre ne fait pas. `reglage` : `refusees`, `absentes`.
function espionner(reglage) {
  window.annonces = [];
  window.cachee = false;
  Object.defineProperty(document, 'hidden', { get: () => window.cachee });
  if (reglage === 'absentes') {
    delete window.Notification;
    return;
  }
  window.Notification = class extends window.Notification {
    constructor(titre, options) {
      super(titre, options);
      window.annonces.push(this);
    }
    // Sans réponse de l'humain : l'accord reste à demander.
    static requestPermission() {
      sessionStorage.setItem('demandes', Number(sessionStorage.getItem('demandes')) + 1);
      return Promise.resolve('default');
    }
  };
  if (reglage === 'refusees') {
    Object.defineProperty(window.Notification, 'permission', { get: () => 'denied' });
  }
}

const demandes = (page) => page.evaluate(() => Number(sessionStorage.getItem('demandes')));
const annonces = (page) => page.evaluate(() => window.annonces.map((n) => [n.title, n.body]));
const cacher = (page) =>
  page.evaluate(() => {
    window.cachee = true;
  });
const cliquerAnnonce = (page, rang) =>
  page.evaluate((i) => window.annonces[i].dispatchEvent(new Event('click')), rang);
const avis = (page, debut) => page.getByRole('status').filter({ hasText: debut });
const theme = (page) => page.getByRole('button', { name: /thème/i });

test('REQ010_AC1_AC4 : accord au premier bouton, question annoncée, un clic l’ouvre', async ({
  page,
  context,
}) => {
  await preparer(context);
  await page.addInitScript(espionner);
  await page.goto(kabiri.adresse);
  await expect(theme(page)).toBeVisible();
  await page.getByRole('heading').first().click();
  expect(await demandes(page)).toBe(0);
  await theme(page).click();
  expect(await demandes(page)).toBe(1);
  await theme(page).click();
  await page.reload();
  await theme(page).click();
  expect(await demandes(page)).toBe(1);

  await context.grantPermissions(['notifications'], { origin: kabiri.adresse });
  // Page au premier plan : l'avis suffit.
  kabiri.demander('1', 'Bash', { command: 'ls' });
  await expect(avis(page, '#1 demande une autorisation.')).toBeVisible();
  expect(await annonces(page)).toEqual([]);

  await cacher(page);
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  await expect.poll(() => annonces(page)).toEqual([['#1 te pose une question', 'Stack']]);
  const revues = page.getByRole('link', { name: 'Revues' });
  await revues.click();
  // Un changement d'onglet ferme les panneaux : il est attendu avant d'en ouvrir un.
  await expect(revues).toHaveAttribute('aria-current', 'page');
  await cliquerAnnonce(page, 0);
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau).toContainText(`Ticket #1 · ${TITRE}`);
  await expect(panneau).toContainText('Quelle bibliothèque ?');
  await panneau.getByRole('button', { name: 'Fermer' }).click();

  // Une notification sans question ramène au Kanban.
  kabiri.kanban(['fait', '1']);
  await expect.poll(async () => (await annonces(page))[1]).toEqual(['#1 est fait', TITRE]);
  await cliquerAnnonce(page, 1);
  await expect(page).toHaveURL(`${kabiri.adresse}/#/`);
});

test('REQ010_AC3 : notifications refusées ou absentes, tout reste sur la page', async ({
  context,
}) => {
  await preparer(context);
  const erreurs = [];
  const pages = [];
  for (const reglage of ['refusees', 'absentes']) {
    const page = await context.newPage();
    page.on('pageerror', (e) => erreurs.push(`${reglage} : ${e.message}`));
    page.on('console', (m) => m.type() === 'error' && erreurs.push(`${reglage} : ${m.text()}`));
    await page.addInitScript(espionner, reglage);
    await page.goto(kabiri.adresse);
    await theme(page).click();
    await cacher(page);
    pages.push(page);
  }
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  for (const page of pages) {
    await avis(page, '#1 te pose une question.').getByRole('button', { name: 'Répondre' }).click();
    const panneau = page.getByRole('dialog', { name: 'Question' });
    await expect(panneau).toContainText('Quelle bibliothèque ?');
    await panneau.getByRole('button', { name: 'Fermer' }).click();
  }
  kabiri.kanban(['bloqué', '1', 'tests rouges']);
  kabiri.finir(1, '{"is_error": false, "result": "bloqué"}');
  for (const page of pages) {
    await expect(avis(page, 'En pause.')).toContainText("#1 n'a pas abouti");
    expect(await demandes(page)).toBe(0);
    expect(await annonces(page)).toEqual([]);
  }
  expect(erreurs).toEqual([]);
});
