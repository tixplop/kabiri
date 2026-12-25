// REQ-010, REQ-033 — les notifications du navigateur, les toasts sans accord et le son.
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

// Dans la page : note les notifications, leurs fermetures, les retours à la page et les demandes
// d'accord, et laisse le test la mettre en arrière-plan, ce qu'un navigateur sans fenêtre ne fait
// pas. `reglage` : `refusees`, `absentes`, `interdites` (Chrome Android, qui refuse d'en créer).
function espionner(reglage) {
  window.annonces = [];
  window.fermees = [];
  window.retours = 0;
  window.focus = () => {
    window.retours += 1;
  };
  window.cachee = false;
  Object.defineProperty(document, 'hidden', { get: () => window.cachee });
  if (reglage === 'absentes') {
    delete window.Notification;
    return;
  }
  window.Notification = class extends window.Notification {
    constructor(titre, options) {
      if (reglage === 'interdites') throw new TypeError('Illegal constructor');
      super(titre, options);
      window.annonces.push(this);
    }
    close() {
      window.fermees.push(this.title);
      super.close();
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
const fermees = (page) => page.evaluate(() => window.fermees);
const toast = (page, titre) => page.locator('.toast').filter({ hasText: titre });
// Le titre et le texte de chaque toast.
const toasts = (page) =>
  page
    .locator('.toast')
    .evaluateAll((liste) =>
      liste.map((t) => [t.querySelector('b').textContent, t.querySelector('.texte').textContent]),
    );
// Le titre d'une annonce, écrit seul dans la page : les avis le font suivre d'un point.
const titreEcrit = (page, titre) => page.getByText(titre, { exact: true });
const annonces = (page) => page.evaluate(() => window.annonces.map((n) => [n.title, n.body]));
const cacher = (page) =>
  page.evaluate(() => {
    window.cachee = true;
  });
const cliquerAnnonce = (page, rang) =>
  page.evaluate((i) => window.annonces[i].dispatchEvent(new Event('click')), rang);
const avis = (page, debut) => page.getByRole('status').filter({ hasText: debut });
const theme = (page) => page.getByRole('button', { name: /thème/i });

test('REQ010_AC1_AC4_AC17 : accord au premier bouton, question annoncée, un clic l’ouvre', async ({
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
  kabiri.demander('1', 'Bash', { command: 'ls' });
  await expect(avis(page, '#1 demande une autorisation.')).toBeVisible();
  await expect
    .poll(async () => (await annonces(page)).map(([titre]) => titre))
    .toEqual(['#1 demande une autorisation']);
  await page.evaluate(() => window.annonces.splice(0));

  const revues = page.getByRole('link', { name: 'Revues' });
  await revues.click();
  // Un changement d'onglet ferme les panneaux : il est attendu avant d'en ouvrir un.
  await expect(revues).toHaveAttribute('aria-current', 'page');
  // La notification arrive quel que soit l'onglet affiché.
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  const texte = 'Stack\u00a0: Quelle bibliothèque ?';
  await expect.poll(() => annonces(page)).toEqual([['#1 te pose une question', texte]]);
  await cliquerAnnonce(page, 0);
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau).toContainText(`Ticket #1 · ${TITRE}`);
  await expect(panneau).toContainText('Quelle bibliothèque ?');
  // Le clic a fermé la notification ; déjà ouverte, la question garde sa saisie.
  expect(await fermees(page)).toEqual(['#1 te pose une question']);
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

test('REQ010_AC3_AC18 REQ033_AC4 : notifications ou son refusés ou absents, tout reste sur la page', async ({
  context,
}) => {
  await preparer(context);
  await context.grantPermissions(['notifications'], { origin: kabiri.adresse });
  const erreurs = [];
  const pages = [];
  for (const [reglage, audio] of [
    ['refusees', 'bloque'],
    ['absentes', 'absent'],
    ['interdites'],
    // Accord donné, son bloqué : la notification part quand même.
    ['acceptees', 'bloque'],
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
  const [refusee, absente, interdite, acceptee] = pages;
  const sansAccord = [refusee, absente, interdite];
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  const question = ['#1 te pose une question', 'Stack\u00a0: Quelle bibliothèque ?'];
  await expect.poll(() => annonces(acceptee)).toEqual([question]);
  for (const page of sansAccord) await expect.poll(() => toasts(page)).toEqual([question]);
  for (const page of pages) {
    // Un onglet de derrière dessine au ralenti : chaque clic l'attendrait.
    await page.bringToFront();
    await avis(page, '#1 te pose une question.').getByRole('button', { name: 'Répondre' }).click();
    const panneau = page.getByRole('dialog', { name: 'Question' });
    await expect(panneau).toContainText('Quelle bibliothèque ?');
    await panneau.getByRole('button', { name: 'Fermer' }).click();
  }
  kabiri.kanban(['bloqué', '1', 'tests rouges']);
  kabiri.finir(1, '{"is_error": false, "result": "bloqué"}');
  for (const page of pages) {
    await expect(avis(page, 'En pause.')).toContainText("#1 n'a pas abouti");
    await expect(bouton(page, 'Continuer')).toBeVisible();
    expect(await demandes(page)).toBe(0);
  }
  await expect
    .poll(async () => (await annonces(acceptee)).map(([titre]) => titre))
    .toEqual(['#1 te pose une question', 'En pause']);
  const [, pause] = await annonces(acceptee);
  // Le toast de la question a pu partir avec sa session : celui de la pause est le dernier.
  for (const page of sansAccord) {
    await expect.poll(async () => (await toasts(page)).at(-1)).toEqual(pause);
    expect((await toasts(page)).filter(([titre]) => titre === 'En pause')).toEqual([pause]);
    expect(await annonces(page)).toEqual([]);
  }
  await expect(acceptee.locator('.toast')).toHaveCount(0);
  // Le son est demandé même sans notification.
  expect(await sons(interdite)).toEqual([SON, SON]);
  // Le son bloqué est abandonné : débloqué après coup, rien n'est joué.
  for (const page of [refusee, acceptee]) {
    await expect.poll(() => page.evaluate(() => window.fermes)).toBe(2);
    await page.evaluate(() => window.debloquer());
    expect(await sons(page)).toEqual([[], []]);
  }
  expect(erreurs).toEqual([]);
});

test('REQ010_AC1_AC5_AC7_AC10_AC12_AC16 REQ033_AC1_AC2_AC3_AC5 : être prévenu pendant que Kabiri travaille', async ({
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

  // Page au premier plan, une question pendant l'écriture d'un ticket : une notification et un
  // son, la saisie continue.
  await page.evaluate(() => scrollTo(0, 100));
  const nouveau = page.getByRole('dialog', { name: 'Nouveau ticket' });
  const demande = nouveau.getByRole('textbox', { name: 'Que veux-tu ?' });
  await bouton(page, 'Nouveau ticket').click();
  await demande.fill('Imprimer une recette');
  const defilement = () => page.evaluate(() => [scrollY, document.querySelector('dialog').scrollTop]);
  const avant = await defilement();
  const adresse = page.url();
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  const question = ['#1 te pose une question', 'Stack\u00a0: Quelle bibliothèque ?'];
  await expect.poll(() => annonces(page)).toEqual([question]);
  await expect(demande).toBeFocused();
  await expect(demande).toHaveValue('Imprimer une recette');
  expect(await defilement()).toEqual(avant);
  expect(page.url()).toBe(adresse);
  expect(await sons(page)).toEqual([SON]);
  await expect(titreEcrit(page, question[0])).toHaveCount(0);
  await expect(page.locator('.toast')).toHaveCount(0);

  // Créer le ticket ne s'annonce pas ; la question répondue, sa notification se ferme.
  await nouveau.getByRole('button', { name: 'Créer le ticket' }).click();
  await expect(nouveau).toHaveCount(0);
  await avis(page, '#1 te pose une question.').getByRole('button', { name: 'Répondre' }).click();
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau).toContainText(`Ticket #1 · ${TITRE}`);
  expect(await fermees(page)).toEqual([]);
  await panneau.getByRole('textbox', { name: 'Autre réponse ou précisions' }).fill('serde');
  await panneau.getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(panneau).toHaveCount(0);
  await expect.poll(() => fermees(page)).toEqual([question[0]]);

  // Un ticket mis dans « Prêt » ici : la nouvelle arrive avant la réponse, sans notification.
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
  expect(await annonces(page)).toEqual([question]);
  expect(await sons(page)).toEqual([SON]);

  // #1 finit et #2 démarre, lus ensemble : deux notifications, un seul son.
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
  await expect.poll(async () => (await annonces(page)).length).toBe(3);
  const titres = (await annonces(page)).map(([titre]) => titre);
  expect((await annonces(page)).slice(1).sort()).toEqual([
    ['#1 est fait', TITRE],
    ['#2 est en cours', SUIVANT],
  ]);
  expect(await sons(page)).toEqual([SON, SON]);
  await expect(titreEcrit(page, '#1 est fait')).toHaveCount(0);
  await expect(titreEcrit(page, '#2 est en cours')).toHaveCount(0);
  await expect(page.locator('.toast')).toHaveCount(0);
  await page.unroute('**/donnees/kanban.json');

  // Panneau ouvert : un clic sur la notification la ferme, ramène à la page et garde la saisie.
  await cliquerAnnonce(page, titres.indexOf('#1 est fait'));
  expect(await fermees(page)).toEqual([question[0], '#1 est fait']);
  expect(await page.evaluate(() => window.retours)).toBe(1);
  await expect(demande).toHaveValue('Exporter en PDF');
  // Sans panneau, la notification d'un ticket affiche le Kanban.
  await nouveau.getByRole('button', { name: 'Fermer' }).click();
  const revues = page.getByRole('link', { name: 'Revues' });
  await revues.click();
  await expect(revues).toHaveAttribute('aria-current', 'page');
  await cliquerAnnonce(page, titres.indexOf('#2 est en cours'));
  await expect(page).toHaveURL(`${kabiri.adresse}/#/`);

  // En arrière-plan, #2 n'aboutit pas : la pause part de la même façon, seule, avec un son.
  await bouton(page, 'Nouveau ticket').click();
  await demande.fill('Exporter en PDF');
  await cacher(page);
  kabiri.kanban(['bloqué', '2', 'tests rouges']);
  kabiri.finir(2, '{"is_error": false, "result": "bloqué"}');
  const texte = "#2 n'a pas abouti\u00a0: tests rouges";
  await expect.poll(async () => (await annonces(page)).slice(3)).toEqual([['En pause', texte]]);
  await expect(titreEcrit(page, 'En pause')).toHaveCount(0);
  await expect(page.locator('.toast')).toHaveCount(0);
  expect(await sons(page)).toEqual([SON, SON, SON]);
  const icone = await page.evaluate(() => window.annonces[3].icon);
  expect(icone).toBe(`${kabiri.adresse}/notification.png`);
  const image = await context.request.get(icone);
  expect(image.headers()['content-type']).toBe('image/png');
  expect(await image.body()).toEqual(readFileSync('page/notification.png'));

  // La notification d'une pause garde aussi le panneau, ou affiche le Kanban.
  await cliquerAnnonce(page, 3);
  expect((await fermees(page)).at(-1)).toBe('En pause');
  await expect(demande).toHaveValue('Exporter en PDF');
  await nouveau.getByRole('button', { name: 'Fermer' }).click();
  await revues.click();
  await expect(revues).toHaveAttribute('aria-current', 'page');
  await cliquerAnnonce(page, 3);
  await expect(page).toHaveURL(`${kabiri.adresse}/#/`);
  await expect(avis(page, 'En pause.')).toContainText('tests rouges');
  await expect(bouton(page, 'Continuer')).toBeVisible();
  expect(ailleurs).toEqual([]);

  // Ce qui est déjà là à l'ouverture ne s'annonce pas.
  await page.reload();
  await expect(avis(page, 'En pause.')).toBeVisible();
  expect(await annonces(page)).toEqual([]);
  expect(await sons(page)).toEqual([]);
});

test('REQ010_AC18_AC19_AC20_AC23 REQ033_AC1 : sans accord, chaque annonce est un toast dans la page', async ({
  page,
  context,
}) => {
  await preparer(context);
  kabiri.kanban(['soumettre', 'prêt'], SUIVANT);
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.addInitScript(espionner);
  await page.addInitScript(ecouter);
  await page.goto(kabiri.adresse);
  await expect(page.getByRole('region', { name: 'En cours', exact: true })).toContainText(TITRE);
  await page.evaluate(() => {
    window.sansRechargement = true;
  });

  // Une question pendant l'écriture d'un ticket : un toast et un son, rien d'autre ne bouge.
  const nouveau = page.getByRole('dialog', { name: 'Nouveau ticket' });
  const demande = nouveau.getByRole('textbox', { name: 'Que veux-tu ?' });
  await bouton(page, 'Nouveau ticket').click();
  await demande.fill('Imprimer une recette');
  const adresse = page.url();
  kabiri.demander('1', 'AskUserQuestion', QUESTION);
  const texte = 'Stack\u00a0: Quelle bibliothèque ?';
  await expect.poll(() => toasts(page)).toEqual([['#1 te pose une question', texte]]);
  await expect(demande).toBeFocused();
  await expect(demande).toHaveValue('Imprimer une recette');
  expect(page.url()).toBe(adresse);
  expect(await sons(page)).toEqual([SON]);
  // En bas à gauche, sans couvrir les onglets, l'avis ni le panneau.
  const encart = await toast(page, '#1 te pose').boundingBox();
  expect([encart.x, encart.y + encart.height]).toEqual([16, 720 - 16]);
  expect(encart.x + encart.width).toBeLessThanOrEqual((await nouveau.boundingBox()).x);
  for (const dessus of [page.locator('nav'), avis(page, '#1 te pose une question.')]) {
    const boite = await dessus.boundingBox();
    expect(boite.y + boite.height).toBeLessThanOrEqual(encart.y);
  }

  // Le clic sur le toast de la question l'ouvre à la place du panneau.
  await toast(page, '#1 te pose').click();
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau).toContainText(`Ticket #1 · ${TITRE}`);
  await expect(nouveau).toHaveCount(0);
  await expect(page.locator('.toast')).toHaveCount(0);
  await panneau.getByRole('textbox', { name: 'Autre réponse ou précisions' }).fill('serde');
  await panneau.getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(panneau).toHaveCount(0);

  // #1 finit et #2 démarre : deux toasts, un seul son.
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
  await expect
    .poll(async () => (await toasts(page)).sort())
    .toEqual([
      ['#1 est fait', TITRE],
      ['#2 est en cours', SUIVANT],
    ]);
  expect(await sons(page)).toEqual([SON, SON]);
  await page.unroute('**/donnees/kanban.json');

  // Panneau ouvert, le clic sur le toast d'un ticket garde le panneau et sa saisie.
  await toast(page, '#1 est fait').click();
  await expect(toast(page, '#1 est fait')).toHaveCount(0);
  await expect(demande).toHaveValue('Exporter en PDF');
  expect(page.url()).toBe(adresse);
  await nouveau.getByRole('button', { name: 'Fermer' }).click();

  // Dans un autre onglet aussi. Page masquée, un toast ne part pas seul : son départ vient de la
  // réponse.
  const revues = page.getByRole('link', { name: 'Revues' });
  await revues.click();
  await expect(revues).toHaveAttribute('aria-current', 'page');
  await cacher(page);
  kabiri.demander('2', 'AskUserQuestion', QUESTION);
  await expect(toast(page, '#2 te pose une question')).toBeVisible();
  // Sur un téléphone : en haut, sans défilement horizontal de la page.
  await page.setViewportSize({ width: 390, height: 800 });
  expect(await page.locator('.toasts').boundingBox()).toMatchObject({ x: 16, y: 16, width: 358 });
  const largeur = () => page.evaluate(() => document.documentElement.scrollWidth);
  await expect.poll(largeur).toBeLessThanOrEqual(390);
  await page.setViewportSize({ width: 1280, height: 720 });
  await avis(page, '#2 te pose une question.').getByRole('button', { name: 'Répondre' }).click();
  await panneau.getByRole('textbox', { name: 'Autre réponse ou précisions' }).fill('tokio');
  await expect(toast(page, '#2 te pose une question')).toBeVisible();
  await panneau.getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(toast(page, '#2 te pose une question')).toHaveCount(0);
  expect(await annonces(page)).toEqual([]);

  // L'accord donné sans recharger vaut dès l'annonce suivante.
  await context.grantPermissions(['notifications'], { origin: kabiri.adresse });
  kabiri.demander('2', 'AskUserQuestion', QUESTION);
  await expect.poll(() => annonces(page)).toEqual([['#2 te pose une question', texte]]);
  await expect(toast(page, '#2 te pose une question')).toHaveCount(0);
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});
