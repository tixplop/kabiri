// V-005 — répondre aux questions et aux autorisations des sessions.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { expect, test } from '@playwright/test';
import { boutonsDe, lancerKabiri } from './aides.js';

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
const TITRE = 'Importer une recette depuis un lien';
const MAQUETTE = '.kabiri/factory/maquettes/atelier/recettes/accueil.png';
// Un PNG d'un pixel.
const PNG =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
const STACK = {
  header: 'Stack',
  question: `Quelle bibliothèque pour lire les pages ? Voir ${MAQUETTE} et maquettes/absente.png.`,
  options: [
    { label: 'Lire les données (Recommandé)', description: 'Marche sur la plupart des sites.' },
    { label: 'Ouvrir un navigateur', description: 'Plus lent.', preview: 'npm i chromium' },
  ],
};
const COMMANDE = {
  command: 'curl -L https://exemple.fr/gratin-de-courgettes -o tests/pages/gratin.html',
  description: 'Télécharger une page de test',
};
const FORMATS = {
  header: 'Formats',
  question: 'Quels formats exporter ?',
  multiSelect: true,
  options: [{ label: 'PDF' }, { label: 'Texte' }, { label: 'Image' }],
};
const PLUS_DE_REPONSE = "Cette question n'attend plus de réponse.";

let kabiri;
test.afterEach(() => kabiri?.arreter());

// Le projet « recettes » avec sa maquette, et le ticket #7 dans « Prêt », suivi de `autres`.
async function preparer(reglages, ...autres) {
  kabiri = await lancerKabiri(reglages);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  const image = join(kabiri.dossier, MAQUETTE);
  mkdirSync(dirname(image), { recursive: true });
  writeFileSync(image, Buffer.from(PNG, 'base64'));
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/kanban.json', {
    $schema:
      'https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/kanban.schema.json',
    format: 1,
    suivant: 7,
    questions: [],
    tickets: [],
  });
  for (const titre of [TITRE, ...autres]) kabiri.kanban(['soumettre', 'prêt'], titre);
}

const questions = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'))
    .questions;
const sansDefilement = (cible) =>
  expect.poll(() => cible.evaluate((e) => e.scrollWidth - e.clientWidth)).toBe(0);

const repondreA8 = (page) =>
  page
    .getByRole('status')
    .filter({ hasText: '#8 te pose une question.' })
    .getByRole('button', { name: 'Répondre' });

test('REQ007_AC4_AC6_AC7_AC8_AC9 REQ011_AC3 : questions et autorisations sur ordinateur (P-002)', async ({
  page,
  context,
}) => {
  await preparer({ delai: 0 }, 'Copier la liste');
  await kabiri.connecter(context);
  await kabiri.attendreSession(1);
  await page.goto(`${kabiri.adresse}/#/`);
  const decision = kabiri.demander('7', 'AskUserQuestion', { questions: [STACK] });

  const attente = page.getByRole('status').filter({ hasText: '#7 te pose une question.' });
  const repondre = attente.getByRole('button', { name: 'Répondre' });
  await expect(attente).toContainText('Quelle bibliothèque pour lire les pages ?');
  await expect(page.locator('.ticket', { hasText: TITRE })).toContainText('Attend ta réponse');
  const nav = page.getByRole('navigation', { name: 'Vues' });
  await expect(nav.getByRole('link')).toHaveText(ONGLETS);
  for (const nom of [...ONGLETS].reverse()) {
    await nav.getByRole('link', { name: nom, exact: true }).click();
    await expect(nav.getByRole('link', { name: nom, exact: true })).toHaveAttribute('aria-current', 'page');
    await expect(repondre).toBeEnabled();
    await expect(page).toHaveTitle('⏸ recettes');
  }
  await nav.getByRole('link', { name: 'Kanban' }).click();
  // Un changement d'onglet ferme les panneaux : il est attendu avant d'en ouvrir un.
  await expect(page.getByRole('button', { name: 'Nouveau ticket' })).toBeVisible();

  // Au clavier : le focus reste dans le panneau, puis revient au bouton d'origine.
  const panneau = page.getByRole('dialog', { name: 'Question' });
  const fermer = panneau.getByRole('button', { name: 'Fermer' });
  const dedans = () =>
    page.evaluate(() => Boolean(document.activeElement.closest('dialog[open]')));
  // L'image absente est retenue : ses liens ont le focus quand son échec les retire.
  let manquer;
  const manquante = new Promise((resoudre) => {
    manquer = resoudre;
  });
  await page.route('**/absente.png*', async (route) => {
    await manquante;
    await route.continue();
  });
  await repondre.press('Enter');
  await expect(panneau).toContainText(`Ticket #7 · ${TITRE}`);
  await expect(panneau.getByRole('radio')).toHaveCount(2);
  await expect(panneau.getByRole('radio', { checked: true })).toHaveCount(0);
  const lienAbsent = panneau.locator('a[href*="absente.png"]').last();
  await lienAbsent.focus();
  await expect(lienAbsent).toBeFocused();
  manquer();
  await expect(panneau.getByText('Image introuvable : absente.png')).toBeFocused();
  // La tabulation reprend à la place du lien retiré.
  await page.keyboard.press('Tab');
  await expect(panneau.getByRole('radio').first()).toBeFocused();
  await fermer.focus();
  for (const touche of ['Tab', 'Shift+Tab']) {
    // Plus de pas qu'il n'y a d'éléments à atteindre.
    for (let i = 0; i < 9; i++) {
      await page.keyboard.press(touche);
      expect(await dedans(), `${touche} ${i}`).toBe(true);
    }
  }
  await page.keyboard.press('Escape');
  await expect(panneau).toHaveCount(0);
  await expect(repondre).toBeFocused();
  await page.keyboard.press('Enter');
  await fermer.press('Enter');
  await expect(panneau).toHaveCount(0);
  await expect(repondre).toBeFocused();
  await repondre.click();

  // La maquette s'affiche et s'ouvre en grand, sans pouvoir agir sur Kabiri.
  const image = panneau.getByRole('img', { name: 'Maquette accueil.png' });
  await expect.poll(() => image.evaluate((i) => i.naturalWidth)).toBe(1);
  await expect(panneau.getByText('Image introuvable : absente.png')).toBeVisible();
  const grand = panneau.getByRole('link', { name: 'Ouvrir en grand' });
  await expect(grand).toHaveAttribute('rel', 'noopener');
  const [onglet] = await Promise.all([page.context().waitForEvent('page'), grand.click()]);
  await onglet.waitForLoadState();
  expect(onglet.url()).toBe(
    `${kabiri.adresse}/donnees/maquettes/atelier/recettes/accueil.png?ticket=7`,
  );
  expect((await page.request.get(onglet.url())).headers()['content-security-policy']).toContain(
    'sandbox',
  );
  await onglet.close();

  // Sans choix ni texte.
  const envoyer = panneau.getByRole('button', { name: 'Envoyer la réponse' });
  await envoyer.click();
  await expect(panneau.getByRole('alert').filter({ hasText: /./ })).toHaveText(
    'Choisis une réponse, ou écris la tienne : « Stack ».',
  );
  await expect(panneau).toBeVisible();
  expect(questions()).toHaveLength(1);

  // Une erreur d'envoi s'affiche, le panneau reste ; pendant l'envoi, rien d'autre ne part.
  await panneau.getByText('Ouvrir un navigateur').click();
  await panneau.getByRole('textbox').fill('avec un délai');
  let liberer;
  const retenue = new Promise((resoudre) => {
    liberer = resoudre;
  });
  await page.route('**/api/kanban', async (route) => {
    await retenue;
    await route.fulfill({ status: 500, json: { erreur: 'disque plein' } });
  });
  await envoyer.click();
  await expect(panneau.getByRole('button', { name: 'Envoi…' })).toBeDisabled();
  await expect(fermer).toBeDisabled();
  liberer();
  await expect(panneau.getByRole('alert').filter({ hasText: /./ })).toHaveText('disque plein');
  await expect(envoyer).toBeEnabled();
  await page.unroute('**/api/kanban');
  await envoyer.click();
  await expect(panneau).toHaveCount(0);
  await expect(attente).toHaveCount(0);
  await expect(page).toHaveTitle('recettes');
  expect((await decision).updatedInput.answers).toEqual({
    [STACK.question]: 'Ouvrir un navigateur. Précisions\u00a0: avec un délai',
  });

  // #7 finit, #8 démarre : il demande une autorisation, refusée avec sa raison.
  kabiri.kanban(['fait', '7']);
  kabiri.finir(1, '{"is_error": false, "result": "fini"}');
  await kabiri.attendreSession(2);
  const reglages = { dangerouslyDisableSandbox: true, run_in_background: true };
  const refus = kabiri.demander('8', 'Bash', { ...COMMANDE, ...reglages });
  const autorisation = page
    .getByRole('status')
    .filter({ hasText: '#8 demande une autorisation.' });
  await expect(autorisation).toContainText('Télécharger une page de test');
  await autorisation.getByRole('button', { name: 'Répondre' }).click();
  const commande = page.getByRole('dialog', { name: 'Autoriser cette commande ?' });
  await expect(commande).toContainText('Ticket #8 · Copier la liste');
  await expect(commande.locator('p', { hasText: COMMANDE.description })).toBeVisible();
  // La commande, puis les réglages qui changent ce qu'elle peut faire.
  await expect(commande.locator('pre')).toHaveText([
    COMMANDE.command,
    /"dangerouslyDisableSandbox": true,\s+"run_in_background": true/,
  ]);
  await expect(commande.getByRole('button', { name: 'Autoriser' })).toHaveClass('bouton fort');
  await commande.getByLabel('En cas de refus, pourquoi ?').fill('pas de réseau');
  await commande.getByRole('button', { name: 'Refuser' }).click();
  await expect(commande).toHaveCount(0);
  expect(await refus).toEqual({
    behavior: 'deny',
    message: "Refusé par l'humain : pas de réseau",
  });

  // Hors Bash, un champ `command` ne cache pas les autres.
  const ecriture = { command: 'creer', file_path: 'notes.txt' };
  const accord = kabiri.demander('8', 'Write', ecriture);
  await autorisation.getByRole('button', { name: 'Répondre' }).click();
  const outil = page.getByRole('dialog', { name: 'Autoriser Write ?' });
  await expect(outil.locator('pre')).toHaveText(JSON.stringify(ecriture, null, 2));
  await outil.getByRole('button', { name: 'Autoriser' }).click();
  await expect(outil).toHaveCount(0);
  expect((await accord).behavior).toBe('allow');

  // Depuis le panneau du ticket en cours, puis le focus revient à sa carte.
  kabiri.demander('8', 'AskUserQuestion', { questions: [STACK] });
  const carte = page.locator('.ticket', { hasText: 'Copier la liste' });
  await expect(carte).toContainText('Attend ta réponse');
  await carte.click();
  const duTicket = page.getByRole('button', {
    name: `Répondre : ${STACK.question.slice(0, 60)}`,
  });
  await duTicket.click();
  await expect(panneau).toContainText('Ticket #8 · Copier la liste');
  await fermer.click();
  await expect(carte).toBeFocused();

  // Traitée ailleurs alors que son panneau est ouvert.
  await repondreA8(page).click();
  await panneau.getByRole('textbox').fill('en cours de saisie');
  const [posee] = questions();
  const ailleurs = await page.request.post(`${kabiri.adresse}/api/kanban`, {
    headers: { Origin: kabiri.adresse },
    data: { action: 'repondre', question: posee.id, reponses: { [STACK.question]: 'oui' } },
  });
  expect(ailleurs.ok()).toBe(true);
  await expect(panneau.getByText(PLUS_DE_REPONSE)).toBeVisible();
  await expect(boutonsDe(panneau)).toHaveText(['Fermer']);
  await expect(panneau.getByRole('textbox')).toHaveCount(0);
  await expect(fermer).toBeFocused();
  await fermer.click();

  // Kabiri arrêté : plus rien ne s'envoie.
  kabiri.demander('8', 'AskUserQuestion', { questions: [STACK] });
  await expect(carte).toContainText('Attend ta réponse');
  await carte.click();
  await expect(duTicket).toBeEnabled();
  kabiri.demander('8', 'Bash', COMMANDE);
  await expect.poll(() => questions().length).toBe(2);
  await page.getByRole('dialog').getByRole('button', { name: 'Fermer' }).click();
  const surAvis = [repondreA8(page), autorisation.getByRole('button', { name: 'Répondre' })];
  await expect(surAvis[1]).toBeVisible();
  await carte.click();
  await duTicket.click();
  await expect(envoyer).toBeEnabled();
  await kabiri.couper();
  await expect(envoyer).toHaveAttribute('disabled', '');
  await fermer.click();
  for (const b of surAvis) await expect(b).toHaveAttribute('disabled', '');
  await carte.click();
  const duPanneau = page.getByRole('dialog').getByRole('button', { name: /^Répondre/ });
  await expect(duPanneau).toHaveCount(2);
  for (const b of await duPanneau.all()) await expect(b).toHaveAttribute('disabled', '');
});

test('REQ009_AC6 : connexion, avis, question et autorisation en 390 px (P-003)', async ({
  page,
}) => {
  const motDePasse = 'courgette farcie';
  await preparer({ motDePasse });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(kabiri.adresse);
  await sansDefilement(page.locator('html'));
  await page.getByLabel('Mot de passe').fill(motDePasse);
  await page.getByRole('button', { name: 'Ouvrir la page' }).click();
  await expect(page.getByRole('button', { name: 'Nouveau ticket' })).toBeVisible();

  const decision = kabiri.demander('7', 'AskUserQuestion', { questions: [STACK, FORMATS] });
  const attente = page.getByRole('status').filter({ hasText: '#7 te pose une question.' });
  await expect(attente).toBeInViewport();
  await sansDefilement(page.locator('html'));
  await attente.getByRole('button', { name: 'Répondre' }).click();
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau.getByRole('img', { name: 'Maquette accueil.png' })).toBeVisible();
  expect((await panneau.boundingBox()).width).toBe(390);
  await sansDefilement(panneau);
  await sansDefilement(page.locator('html'));
  // Une seule question remplie : l'erreur nomme l'autre, et rien ne part.
  const envoyer = panneau.getByRole('button', { name: 'Envoyer la réponse' });
  await panneau.getByText('Lire les données (Recommandé)').click();
  await envoyer.click();
  await expect(panneau.getByRole('alert').filter({ hasText: /./ })).toHaveText(
    'Choisis une réponse, ou écris la tienne : « Formats ».',
  );
  await expect(panneau).toBeVisible();
  expect(questions()).toHaveLength(1);
  await panneau.getByRole('checkbox', { name: 'PDF' }).check();
  await panneau.getByRole('checkbox', { name: 'Image' }).check();
  await envoyer.click();
  await expect(panneau).toHaveCount(0);
  await expect(attente).toHaveCount(0);
  expect((await decision).updatedInput.answers).toEqual({
    [STACK.question]: 'Lire les données (Recommandé)',
    [FORMATS.question]: 'PDF, Image',
  });

  // Une longue commande passe à la ligne.
  kabiri.demander('7', 'Bash', { command: `echo ${'x'.repeat(300)}` });
  await page.getByRole('button', { name: 'Répondre' }).click();
  const commande = page.getByRole('dialog', { name: 'Autoriser cette commande ?' });
  await expect(commande.getByRole('button', { name: 'Refuser' })).toBeInViewport();
  await sansDefilement(commande);
  await sansDefilement(commande.locator('pre'));
  await sansDefilement(page.locator('html'));
});
