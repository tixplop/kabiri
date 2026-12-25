// REQ-010, REQ-033 — les toasts, les notifications du navigateur et le son.
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, lancerKabiri } from './aides.js';

const TITRE = 'Importer une recette depuis un lien';
const SUIVANT = 'Copier la liste de courses';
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
// Dans la page : remplace Web Audio et note chaque son, `[forme, fréquence, début, fin]` par note.
// `bloque` : le contexte ne démarre que sur `debloquer()` ; `absent` : pas de Web Audio.
function ecouter(reglage) {
  window.sons = [];
  window.fermes = 0;
  if (reglage === 'absent') {
    delete window.AudioContext;
    return;
  }
  window.AudioContext = class {
    currentTime = 0;
    destination = {};
    state = reglage === 'bloque' ? 'suspended' : 'running';
    constructor() {
      this.notes = [];
      window.sons.push(this.notes);
    }
    resume() {
      if (this.state === 'running') return Promise.resolve();
      return new Promise((resoudre) => {
        window.debloquer = () => {
          if (this.state === 'suspended') this.state = 'running';
          resoudre();
        };
      });
    }
    createOscillator() {
      const notes = this.notes;
      const note = { type: '', frequency: { value: 0 }, connect: (suite) => suite };
      let ligne;
      note.start = (debut) => {
        ligne = [note.type, note.frequency.value, debut];
        notes.push(ligne);
      };
      note.stop = (fin) => ligne.push(fin);
      return note;
    }
    createGain() {
      const gain = {
        setValueAtTime() {},
        linearRampToValueAtTime() {},
        exponentialRampToValueAtTime() {},
      };
      return { gain, connect: (suite) => suite };
    }
    close() {
      this.state = 'closed';
      window.fermes += 1;
      return Promise.resolve();
    }
  };
}

const SON = [
  ['sine', 659.25, 0, 0.18],
  ['sine', 880, 0.12, 0.4],
];
const sons = (page) => page.evaluate(() => window.sons);
const toasts = (page) => page.locator('.toasts .toast');
const unToast = (page, titre) => toasts(page).filter({ hasText: titre });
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
  await expect(unToast(page, '#1 demande une autorisation')).toBeVisible();
  expect(await annonces(page)).toEqual([]);

  await cacher(page);
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  const texte = 'Stack\u00a0: Quelle bibliothèque ?';
  await expect.poll(() => annonces(page)).toEqual([['#1 te pose une question', texte]]);
  const revues = page.getByRole('link', { name: 'Revues' });
  await revues.click();
  // Un changement d'onglet ferme les panneaux : il est attendu avant d'en ouvrir un.
  await expect(revues).toHaveAttribute('aria-current', 'page');
  await cliquerAnnonce(page, 0);
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau).toContainText(`Ticket #1 · ${TITRE}`);
  await expect(panneau).toContainText('Quelle bibliothèque ?');
  // Le clic sur la notification a aussi fermé le toast ; déjà ouverte, la question garde sa saisie.
  await expect(unToast(page, '#1 te pose une question')).toHaveCount(0);
  const reponse = panneau.getByRole('textbox', { name: 'Autre réponse ou précisions' });
  await reponse.fill('serde');
  await cliquerAnnonce(page, 0);
  await expect(reponse).toHaveValue('serde');

  // La question de l'atelier ferme le panneau, même l'onglet Atelier déjà affiché.
  await panneau.getByRole('button', { name: 'Fermer' }).click();
  const atelier = page.getByRole('link', { name: 'Atelier' });
  await atelier.click();
  await expect(atelier).toHaveAttribute('aria-current', 'page');
  await cliquerAnnonce(page, 0);
  await expect(panneau).toBeVisible();
  kabiri.demander('atelier', 'AskUserQuestion', QUESTION);
  await expect.poll(async () => (await annonces(page)).length).toBe(2);
  await cliquerAnnonce(page, 1);
  await expect(panneau).toHaveCount(0);
  await expect(page).toHaveURL(`${kabiri.adresse}/#/atelier`);

  // Une question qui n'attend plus : sa notification ramène au Kanban, sauf panneau ouvert.
  await cliquerAnnonce(page, 0);
  await reponse.fill('serde');
  await panneau.getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(panneau).toHaveCount(0);
  await revues.click();
  await expect(revues).toHaveAttribute('aria-current', 'page');
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  await expect.poll(async () => (await annonces(page)).length).toBe(3);
  await cliquerAnnonce(page, 2);
  await reponse.fill('tokio');
  await cliquerAnnonce(page, 0);
  await expect(reponse).toHaveValue('tokio');
  await expect(page).toHaveURL(`${kabiri.adresse}/#/revues`);
  await panneau.getByRole('button', { name: 'Fermer' }).click();
  await cliquerAnnonce(page, 0);
  await expect(page).toHaveURL(`${kabiri.adresse}/#/`);
});

test('REQ010_AC3 REQ033_AC4 : notifications ou son refusés ou absents, tout reste sur la page', async ({
  context,
}) => {
  await preparer(context);
  const erreurs = [];
  const pages = [];
  for (const [reglage, audio] of [
    ['refusees', 'bloque'],
    ['absentes', 'absent'],
  ]) {
    const page = await context.newPage();
    page.on('pageerror', (e) => erreurs.push(`${reglage} : ${e.message}`));
    page.on('console', (m) => m.type() === 'error' && erreurs.push(`${reglage} : ${m.text()}`));
    await page.addInitScript(espionner, reglage);
    await page.addInitScript(ecouter, audio);
    await page.goto(kabiri.adresse);
    await theme(page).click();
    await cacher(page);
    pages.push(page);
  }
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  for (const page of pages) {
    await expect(unToast(page, '#1 te pose une question')).toBeVisible();
    await avis(page, '#1 te pose une question.').getByRole('button', { name: 'Répondre' }).click();
    const panneau = page.getByRole('dialog', { name: 'Question' });
    await expect(panneau).toContainText('Quelle bibliothèque ?');
    await panneau.getByRole('button', { name: 'Fermer' }).click();
  }
  kabiri.kanban(['bloqué', '1', 'tests rouges']);
  kabiri.finir(1, '{"is_error": false, "result": "bloqué"}');
  for (const page of pages) {
    await expect(avis(page, 'En pause.')).toContainText("#1 n'a pas abouti");
    // La question n'attend plus : son toast part, même page masquée, décompte arrêté.
    await expect(unToast(page, '#1 te pose une question')).toHaveCount(0);
    expect(await demandes(page)).toBe(0);
    expect(await annonces(page)).toEqual([]);
  }
  // Le son bloqué est abandonné : débloqué après coup, rien n'est joué.
  const [bloquee] = pages;
  await expect.poll(() => bloquee.evaluate(() => window.fermes)).toBe(2);
  await bloquee.evaluate(() => window.debloquer());
  expect((await sons(bloquee)).flat()).toEqual([]);
  expect(erreurs).toEqual([]);
});

test('REQ010_AC1_AC5_AC7_AC8_AC12_AC13 REQ033_AC1_AC2_AC3_AC5 : être prévenu pendant que Kabiri travaille', async ({
  page,
  context,
}) => {
  await preparer(context);
  kabiri.kanban(['soumettre', 'prêt'], SUIVANT);
  await context.grantPermissions(['notifications'], { origin: kabiri.adresse });
  await page.setViewportSize({ width: 1280, height: 400 });
  await page.addInitScript(espionner);
  await page.addInitScript(ecouter);
  const ailleurs = [];
  page.on('request', (r) => r.url().startsWith(`${kabiri.adresse}/`) || ailleurs.push(r.url()));
  await page.goto(kabiri.adresse);
  await expect(page.getByRole('region', { name: 'En cours', exact: true })).toContainText(TITRE);

  // Une question pendant l'écriture d'un ticket : un son et un toast, la saisie continue.
  await page.evaluate(() => scrollTo(0, 100));
  const nouveau = page.getByRole('dialog', { name: 'Nouveau ticket' });
  const demande = nouveau.getByRole('textbox', { name: 'Que veux-tu ?' });
  await bouton(page, 'Nouveau ticket').click();
  await demande.fill('Imprimer une recette');
  const defilement = () => page.evaluate(() => [scrollY, document.querySelector('dialog').scrollTop]);
  const avant = await defilement();
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  const question = unToast(page, '#1 te pose une question');
  await expect(question).toContainText('Stack : Quelle bibliothèque ?');
  await expect(demande).toBeFocused();
  await expect(demande).toHaveValue('Imprimer une recette');
  expect(await defilement()).toEqual(avant);
  expect(await sons(page)).toEqual([SON]);
  expect(await annonces(page)).toEqual([]);

  // Créer le ticket ne s'annonce pas ; le toast ouvre ensuite la question.
  await nouveau.getByRole('button', { name: 'Créer le ticket' }).click();
  await expect(nouveau).toHaveCount(0);
  await question.click();
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau).toContainText(`Ticket #1 · ${TITRE}`);
  await expect(question).toHaveCount(0);
  await panneau.getByRole('textbox', { name: 'Autre réponse ou précisions' }).fill('serde');
  await panneau.getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(panneau).toHaveCount(0);

  // Un ticket mis dans « Prêt » ici : la nouvelle arrive avant la réponse, sans toast.
  let liberer;
  const retenue = new Promise((resoudre) => {
    liberer = resoudre;
  });
  await page.route('**/api/kanban', async (route) => {
    const reponse = await route.fetch();
    // « Mettre dans Prêt » enregistre d'abord : seul le déplacement est retenu.
    if (route.request().postDataJSON().action === 'deplacer') await retenue;
    await route.fulfill({ response: reponse });
  });
  const pret = page.getByRole('region', { name: 'Prêt', exact: true });
  await page.getByText('Imprimer une recette').click();
  await page.getByRole('dialog').getByRole('button', { name: 'Mettre dans Prêt' }).click();
  await expect(pret).toContainText('Imprimer une recette');
  liberer();
  await expect(page.locator('dialog')).toHaveCount(0);
  await page.unroute('**/api/kanban');
  await expect(toasts(page)).toHaveCount(0);
  expect(await sons(page)).toEqual([SON]);

  // #1 finit et #2 démarre, lus ensemble : deux toasts, un seul son.
  await bouton(page, 'Nouveau ticket').click();
  await demande.fill('Exporter en PDF');
  let ouvrir;
  const porte = new Promise((resoudre) => {
    ouvrir = resoudre;
  });
  await page.route('**/donnees/kanban.json', async (route) => {
    await porte;
    await route.continue();
  });
  kabiri.kanban(['fait', '1']);
  kabiri.finir(1, '{"is_error": false, "result": "fait"}');
  await kabiri.attendreSession(2);
  ouvrir();
  const fait = unToast(page, '#1 est fait');
  const enCours = unToast(page, '#2 est en cours');
  await expect(fait).toContainText(TITRE);
  await expect(enCours).toContainText(SUIVANT);
  await expect(toasts(page)).toHaveCount(2);
  expect(await sons(page)).toEqual([SON, SON]);
  await page.unroute('**/donnees/kanban.json');

  // Panneau ouvert : un clic entre les toasts le garde, un clic sur l'un d'eux aussi.
  const [haut, bas] = [await toasts(page).nth(0).boundingBox(), await toasts(page).nth(1).boundingBox()];
  await page.mouse.click(haut.x + 40, (haut.y + haut.height + bas.y) / 2);
  await expect(demande).toHaveValue('Exporter en PDF');
  await fait.click();
  await expect(fait).toHaveCount(0);
  await expect(demande).toHaveValue('Exporter en PDF');
  // Sans panneau, un toast de ticket affiche le Kanban.
  await nouveau.getByRole('button', { name: 'Fermer' }).click();
  const revues = page.getByRole('link', { name: 'Revues' });
  await revues.click();
  await expect(revues).toHaveAttribute('aria-current', 'page');
  await enCours.click();
  await expect(page).toHaveURL(`${kabiri.adresse}/#/`);
  await expect(toasts(page)).toHaveCount(0);

  // En arrière-plan, #2 n'aboutit pas : la pause seule, en toast et en notification, avec un son.
  await bouton(page, 'Nouveau ticket').click();
  await demande.fill('Exporter en PDF');
  await cacher(page);
  kabiri.kanban(['bloqué', '2', 'tests rouges']);
  kabiri.finir(2, '{"is_error": false, "result": "bloqué"}');
  const texte = "#2 n'a pas abouti\u00a0: tests rouges";
  await expect.poll(() => annonces(page)).toEqual([['En pause', texte]]);
  await expect(toasts(page)).toHaveCount(1);
  await expect(unToast(page, 'En pause')).toContainText(texte);
  expect(await sons(page)).toEqual([SON, SON, SON]);
  const icone = await page.evaluate(() => window.annonces[0].icon);
  expect(icone).toBe(`${kabiri.adresse}/notification.png`);
  const image = await context.request.get(icone);
  expect(image.headers()['content-type']).toBe('image/png');
  expect(await image.body()).toEqual(readFileSync('page/notification.png'));

  // La notification agit comme le toast, et le ferme.
  await cliquerAnnonce(page, 0);
  await expect(toasts(page)).toHaveCount(0);
  await expect(demande).toHaveValue('Exporter en PDF');
  await nouveau.getByRole('button', { name: 'Fermer' }).click();
  await revues.click();
  await expect(revues).toHaveAttribute('aria-current', 'page');
  await cliquerAnnonce(page, 0);
  await expect(page).toHaveURL(`${kabiri.adresse}/#/`);
  await expect(avis(page, 'En pause.')).toContainText('tests rouges');
  await expect(bouton(page, 'Continuer')).toBeVisible();
  expect(ailleurs).toEqual([]);

  // Ce qui est déjà là à l'ouverture ne s'annonce pas.
  await page.reload();
  await expect(avis(page, 'En pause.')).toBeVisible();
  await expect(toasts(page)).toHaveCount(0);
  expect(await sons(page)).toEqual([]);
});
