// Les avis du kanban (V-004) : pause et attentes des tickets.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { lancerKabiri } from './aides.js';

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
