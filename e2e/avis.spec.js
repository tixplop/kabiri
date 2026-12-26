// Les avis du kanban (V-004) : pause et attentes des tickets.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, boutonsDe, lancerKabiri, lancerTraitement } from './aides.js';

let kabiri;
test.afterEach(() => kabiri?.arreter());

const colonne = (page, nom) => page.getByRole('region', { name: nom, exact: true });
const avis = (page, debut) => page.getByRole('status').filter({ hasText: debut });
// Le texte d'un avis, sans son bouton.
const texte = (element) => element.locator('span').first();
const PAUSE =
  "#1 n'a pas abouti : tests rouges sur l'impression. Il est revenu dans « À trier ». Rien ne démarre avant que tu mettes un ticket dans « Prêt » ou que tu continues.";

test('REQ014_AC5 : en pause, l’avis cite le ticket et sa cause, puis « Continuer » (P-002)', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri({ delai: 0 });
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.kanban(['soumettre', 'prêt'], 'Copier la liste');
  kabiri.kanban(['soumettre', 'prêt'], 'Trier les notes');
  await page.goto(kabiri.adresse);

  await kabiri.attendreSession(1);
  kabiri.kanban(['bloqué', '1', "tests rouges sur l'impression."]);
  kabiri.finir(1, '{"is_error": false, "result": "bloqué"}');

  const pause = avis(page, 'En pause.');
  await expect(texte(pause)).toHaveText(`En pause. ${PAUSE}`);
  const retour = colonne(page, 'À trier').locator('.ticket', { hasText: 'Copier la liste' });
  await expect(retour).toContainText("Non réalisé : tests rouges sur l'impression");
  await expect(colonne(page, 'Prêt')).toContainText('Trier les notes');
  expect(existsSync(kabiri.session(2, 'pid'))).toBe(false);

  await pause.getByRole('button', { name: 'Continuer' }).click();
  await expect(pause).toHaveCount(0);
  await kabiri.attendreSession(2);

  // Session coupée : le ticket reste « En cours », et l'avis le dit.
  kabiri.finir(2, '{"is_error": true, "result": "limite d’usage atteinte"}');
  await expect(texte(pause)).toHaveText(
    "En pause. La session de #2 s'est coupée : limite d’usage atteinte. Il sera repris en premier quand tu continueras.",
  );
  await expect(colonne(page, 'En cours')).toContainText('Trier les notes');

  // Un refus de « Continuer » s'affiche, et la pause reste.
  await page.route('**/api/kanban', (route) =>
    route.fulfill({ status: 400, json: { erreur: "le kanban n'est pas en pause" } }),
  );
  await pause.getByRole('button', { name: 'Continuer' }).click();
  await expect(page.getByRole('alert')).toHaveText("le kanban n'est pas en pause");
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeEnabled();
  // La pause levée autrement, l'alerte du refus s'en va avec elle.
  await page.route('**/donnees/traitement.json', (route) =>
    route.fulfill({ json: { pause: null, attente: null } }),
  );
  kabiri.relire();
  await expect(page.getByRole('alert')).toHaveCount(0);

  // Une livraison refusée a aussi sa raison.
  await page.route('**/donnees/traitement.json', (route) =>
    route.fulfill({ json: { pause: { ticket: 3, genre: 'refus', cause: '' }, attente: null } }),
  );
  kabiri.relire();
  await expect(texte(pause)).toHaveText(
    "En pause. #3 n'est pas livré, à ta demande. Il reste dans « Prêt ». Rien ne démarre avant que tu mettes un ticket dans « Prêt » ou que tu continues.",
  );
});

test('REQ015_AC4 : les avis d’attente des tickets et leurs débuts', async ({ page, context }) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  const plan = (statut) =>
    kabiri.ecrire(
      'factory/plan.md',
      `Produit: recettes\n\n### T-001 — tri\nStatut: ${statut}\n`,
    );
  const suivi = (commande, statut) =>
    kabiri.ecrire('factory/suivis/suivi.json', {
      commande,
      statut,
      arguments: commande === 'improve' ? 'Trier par durée' : '',
      debut: '2026-01-02T10:00:00Z',
      progression: 0,
    });
  plan('à-faire');
  suivi('improve', 'échec');
  await page.goto(kabiri.adresse);

  // « Prêt » vide : l'évolution inachevée se dit quand même.
  const evolution = avis(page, 'Évolution inachevée.');
  await expect(texte(evolution)).toHaveText(
    "Évolution inachevée. « Trier par durée » n'est pas finie. Les tickets attendent.",
  );
  await expect(evolution.getByRole('button', { name: 'Terminer' })).toBeEnabled();

  // Les autres attentes ne se disent que si un ticket attend.
  plan('fait');
  suivi('ideate', 'en-cours');
  await expect(evolution).toHaveCount(0);
  await expect(colonne(page, 'En cours')).toContainText('Lancé sans ticket');
  await expect(avis(page, 'Atelier en cours.')).toHaveCount(0);
  kabiri.kanban(['soumettre', 'prêt'], 'Copier la liste');
  await expect(texte(avis(page, 'Atelier en cours.'))).toHaveText(
    'Atelier en cours. Les tickets de « Prêt » attendent sa fin ou son arrêt.',
  );
  suivi('build', 'en-cours');
  await expect(texte(avis(page, 'Construction en cours.'))).toHaveText(
    'Construction en cours. Les tickets de « Prêt » attendent sa fin.',
  );

  suivi('review', 'en-cours');
  const commande = avis(page, 'Commande en cours.');
  await expect(texte(commande)).toHaveText(
    /^Commande en cours\. «\sRevue\s» a été lancée hors du kanban, 2 janvier à \d{2}:00\. Les tickets de «\sPrêt\s» attendent sa fin\.$/,
  );
  await expect(commande.getByRole('button')).toHaveCount(0);

  suivi('review', 'terminé');
  execFileSync('git', ['init', '--quiet'], { cwd: kabiri.dossier });
  const ecrireFichiers = (combien) => {
    for (let i = 1; i <= combien; i++) kabiri.ecrire(`../f${String(i).padStart(2, '0')}.txt`, 'x');
  };
  const fichiers = avis(page, 'Fichiers non commités.');
  ecrireFichiers(5);
  await expect(fichiers.locator('li')).toHaveText([1, 2, 3, 4, 5].map((i) => `f0${i}.txt`));
  await expect(texte(fichiers)).toContainText(
    'Fichiers non commités. Commite-les : le prochain ticket démarrera seul.',
  );
  ecrireFichiers(6);
  await expect(fichiers.locator('li').last()).toHaveText('et 1 autre');
  ecrireFichiers(7);
  await expect(fichiers.locator('li')).toHaveText([
    ...[1, 2, 3, 4, 5].map((i) => `f0${i}.txt`),
    'et 2 autres',
  ]);
  await expect(fichiers.getByRole('button')).toHaveCount(0);

  // Commande encore ouverte : elle tourne peut-être dans un terminal.
  plan('à-faire');
  suivi('improve', 'en-cours');
  await expect(texte(evolution)).toHaveText(
    "Évolution inachevée. « Trier par durée » n'est pas finie. Les tickets attendent. Si elle tourne encore dans un terminal, attends sa fin.",
  );
  await expect(evolution.getByRole('button', { name: 'Terminer' })).toBeEnabled();
  suivi('improve', 'échec');
  await expect(texte(evolution)).toHaveText(
    "Évolution inachevée. « Trier par durée » n'est pas finie. Les tickets attendent.",
  );

  // « Terminer » lance la session, et l'avis s'en va.
  plan('à-faire');
  await evolution.getByRole('button', { name: 'Terminer' }).click();
  await expect(evolution).toHaveCount(0);
  await kabiri.attendreSession(1);
  expect(readFileSync(kabiri.session(1, 'entree'), 'utf8')).toBe('/factory:improve');

  // La question de cette session s'affiche, et sa réponse lui arrive.
  const decision = kabiri.demander('evolution', 'AskUserQuestion', {
    questions: [{ header: 'Tri', question: 'Trier dans quel ordre ?', options: [] }],
  });
  const question = avis(page, "L'évolution te pose une question.");
  await expect(texte(question)).toHaveText(
    "L'évolution te pose une question. Trier dans quel ordre ?",
  );
  await question.getByRole('button', { name: 'Répondre' }).click();
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau).toContainText('Évolution · recettes');
  await panneau.getByRole('textbox').fill('Les plus courtes en premier');
  await panneau.getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(panneau).toHaveCount(0);
  await expect(question).toHaveCount(0);
  expect((await decision).updatedInput.answers).toEqual({
    'Trier dans quel ordre ?': 'Les plus courtes en premier',
  });

  // Un ticket tout juste pris, sans sa commande, ne laisse pas paraître une seconde carte.
  suivi('improve', 'en-cours');
  await expect(colonne(page, 'En cours')).toContainText('Lancé sans ticket');
  const kanban = JSON.parse(
    readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'),
  );
  kanban.tickets[0].statut = 'en-cours';
  kabiri.ecrire('factory/suivis/kanban.json', kanban);
  await expect(colonne(page, 'En cours')).toContainText('Copier la liste');
  await expect(colonne(page, 'En cours').locator('.ticket')).toHaveCount(1);
});

const TITRE = 'Importer une recette depuis un lien';
const ARRETER = 'Arrêter et remettre à trier';
const CONFIRMATION =
  'Arrêter le ticket #1 ? Il ira dans «\u00a0À trier\u00a0» et ne reprendra pas là où il en était. Les commits et les fichiers déjà modifiés restent.';

test('REQ014_AC11_AC12_AC13_AC14_AC15_AC18 : arrêter un ticket en cours depuis son panneau (P-008)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, TITRE);
  kabiri.demander('1', 'AskUserQuestion', {
    questions: [{ header: 'Stack', question: 'Quelle bibliothèque ?', options: [] }],
  });
  await page.goto(kabiri.adresse);
  await expect(avis(page, '#1 te pose une question.')).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });

  const carte = colonne(page, 'En cours').locator('.ticket[data-id="1"]');
  await carte.click();
  const panneau = page.getByRole('dialog');
  const arreter = bouton(panneau, ARRETER);
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Répondre : Quelle bibliothèque ?',
    'Voir la commande en cours',
    ARRETER,
  ]);
  await expect(arreter).not.toHaveClass(/fort/);
  for (let i = 0; i < 3; i++) await page.keyboard.press('Tab');
  await expect(arreter).toBeFocused();
  await expect(arreter).toBeInViewport({ ratio: 1 });
  expect(await panneau.evaluate((e) => e.scrollWidth - e.clientWidth)).toBe(0);

  const envois = [];
  let relacher;
  const retenue = new Promise((resoudre) => {
    relacher = resoudre;
  });
  await page.route('**/api/kanban', async (route) => {
    envois.push(route.request().postDataJSON());
    await retenue;
    await route.continue();
  });
  const questions = [];
  const repondre = (accord) => async (dialogue) => {
    questions.push(dialogue.message());
    await (accord ? dialogue.accept() : dialogue.dismiss());
  };
  page.once('dialog', repondre(false));
  await arreter.click();
  expect(questions).toEqual([CONFIRMATION]);
  await expect(panneau).toBeVisible();
  await expect(arreter).toBeEnabled();
  expect(envois).toEqual([]);

  page.once('dialog', repondre(true));
  await arreter.click();
  const pendant = bouton(panneau, 'Arrêt en cours…');
  await expect(pendant).toHaveAttribute('aria-busy', 'true');
  for (const b of await boutonsDe(panneau).all()) await expect(b).toBeDisabled();
  relacher();

  await expect(panneau).toHaveCount(0);
  expect(envois).toEqual([{ action: 'arreter-le-ticket', id: 1 }]);
  const retour = colonne(page, 'À trier').locator('.ticket[data-id="1"]');
  await expect(retour).toBeFocused();
  await expect(retour).toContainText('Non réalisé : arrêté à ta demande');
  const pause = avis(page, 'En pause.');
  await expect(texte(pause)).toHaveText(
    'En pause. #1 est arrêté à ta demande. Il est revenu dans «\u00a0À trier\u00a0». Rien ne démarre avant que tu mettes un ticket dans «\u00a0Prêt\u00a0» ou que tu continues.',
  );
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeEnabled();
  await expect(page.locator('.toast')).toHaveCount(0);

  // Les trois autres types de ticket en cours ont le même dernier bouton.
  const fichier = join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json');
  const kanban = JSON.parse(readFileSync(fichier, 'utf8'));
  const autres = [
    { id: 2, type: 'revue', perimetre: 'tout' },
    { id: 3, type: 'audit', perimetre: 'tout' },
    { id: 4, type: 'livraison' },
  ];
  for (const autre of autres) {
    kanban.tickets.push({ ...kanban.tickets[0], texte: '', titre: null, ...autre, statut: 'en-cours' });
  }
  kabiri.ecrire('factory/suivis/kanban.json', { ...kanban, suivant: 5 });
  for (const { id } of autres) {
    await colonne(page, 'En cours').locator(`.ticket[data-id="${id}"]`).click();
    await expect(boutonsDe(panneau).last()).toHaveText(ARRETER);
    await bouton(panneau, 'Fermer').click();
  }
});

test('REQ014_AC16_AC17 : arrêt refusé si le ticket a fini ; bouton inactif quand Kabiri est arrêté (P-008)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, TITRE, 'Copier la liste');
  await page.goto(kabiri.adresse);
  const panneau = page.getByRole('dialog');
  const arreter = bouton(panneau, ARRETER);
  await colonne(page, 'En cours').locator('.ticket[data-id="1"]').click();

  page.once('dialog', async (dialogue) => {
    kabiri.kanban(['fait', '1']);
    await dialogue.accept();
  });
  await arreter.click();
  await expect(panneau.getByRole('alert')).toHaveText(
    "Le ticket #1 n'est plus en cours : rien n'a changé. Ferme ce panneau pour voir où il en est.",
  );
  await expect(arreter).toBeEnabled();
  await expect(bouton(panneau, 'Fermer')).toBeEnabled();
  await bouton(panneau, 'Fermer').click();

  // La session du suivant se coupe : le bouton est là aussi.
  kabiri.finir(1, '{"is_error": false, "result": "fait"}');
  await kabiri.attendreSession(2);
  kabiri.finir(2, '{"is_error": true, "result": "limite d’usage atteinte"}');
  await expect(avis(page, 'En pause.')).toContainText("s'est coupée");
  await colonne(page, 'En cours').locator('.ticket[data-id="2"]').click();
  await expect(panneau).toContainText('limite d’usage atteinte');
  await expect(arreter).toBeEnabled();

  await kabiri.couper();
  await expect(arreter).toBeDisabled();
  await expect(arreter).toBeVisible();
  await kabiri.relancer();
  await expect(arreter).toBeEnabled();
});
