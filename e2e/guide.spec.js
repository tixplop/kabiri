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
  'En cours',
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
  [/Revues\./, /Statistiques\./, /Versions\./, /En cours\./, /Durée des tests\./],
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
    "Les cinq colonnes du kanban : À trier, Prêt, En cours, Fait et Livré, avec un ticket en cours et sa barre d'avancement",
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

test('REQ034_AC1_AC2_AC3_AC5_AC6_AC8_AC9_AC10_AC11_AC12_AC13_AC14_AC15_AC16_AC17_AC18_AC19_AC20_AC21_AC23_AC24 : le guide depuis les neuf onglets (P-007)', async ({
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
  // La partie 1 finit par les trois paragraphes sur un projet existant, le premier titré en gras.
  expect(parties[0].trimEnd().split('\n').slice(-EXISTANT.length)).toEqual(EXISTANT);
  await expect(panneau.locator('.texte-md > p > b').first()).toHaveText('Un projet qui a déjà du code.');
  // La partie 2 commence par les cinq paragraphes du choix, avant « Nouveau ticket » au kanban.
  const demander = parties[1].split('\n');
  expect(demander.slice(0, FACONS.length)).toEqual(FACONS);
  expect(demander[FACONS.length]).toMatch(/^Dans « Kanban », clique sur « Nouveau ticket »/);
  await expect(
    panneau.locator('.texte-md > h2:nth-of-type(2) ~ p:has(~ h2:nth-of-type(3)) > b'),
  ).toHaveText(['Discussion.', 'Atelier.', 'Nouveau ticket.']);
  // La partie 5 nomme chaque écran en gras, comme son onglet.
  await expect(panneau.locator('.texte-md > h2:nth-of-type(5) ~ p > b')).toHaveText([
    'Revues.',
    'Statistiques.',
    'Versions.',
    'En cours.',
    'Durée des tests.',
  ]);
  await expect(panneau).not.toContainText('Commande en cours.');
  await expect(panneau.locator('.texte-md > p').last()).toHaveText(
    'Durée des tests. Les tests qui ont ralenti et les plus lents. Coche ceux à améliorer, puis clique sur « Créer le ticket ».',
  );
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
