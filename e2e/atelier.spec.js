// V-003 — l'atelier mené depuis l'onglet Atelier.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, debordement, lancerKabiri, choisirTaux } from './aides.js';

const IDEE = 'un carnet de recettes pour retrouver vite ce que je cuisine';
const IDEE_VIDE = 'Écris ton idée en une phrase avant de commencer.';
const SUITE = 'Kabiri prépare la suite…';
const REUSSIE = '{"is_error": false, "result": "fini"}';
const MAQUETTE = '.kabiri/factory/maquettes/atelier/recettes/recherche.png';
// Un PNG d'un pixel.
const PNG =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
const ECRANS = {
  header: 'Parcours 1',
  question: 'Tu cherches quoi cuisiner. Ces écrans te conviennent-ils ?',
  options: [
    { label: 'Approuver (Recommandé)', preview: MAQUETTE },
    { label: 'Ajuster', description: 'Les maquettes seront refaites.' },
  ],
};
// Les écrans refaits, avec une autre question.
const DEUX = [
  ECRANS,
  { header: 'Photos', question: 'Une photo par recette ?', options: [{ label: 'Plus tard' }] },
];
const SPEC = (statut) => `# Carnet de recettes
Atelier: ${statut}
Slug: carnet

## Fonctionnalités
### Ajouter une recette
- Exemple : un titre → la recette paraît
- Exemple : sans titre → un message
### Chercher par ingrédient
- Exemple : « courgettes » → deux recettes

## Interface
Interface: web · Approuvée: 2026-12-24
### Parcours d'exemple
#### Parcours 1 — chercher
### Maquettes
#### Recherche — parcours 1
${MAQUETTE}
`;

let kabiri;
test.afterEach(() => kabiri?.arreter());

const lu = (chemin) => readFileSync(join(kabiri.dossier, '.kabiri', chemin), 'utf8');
const questions = () => JSON.parse(lu('factory/suivis/kanban.json')).questions;
// Deux lectures de l'atelier provoquées : la page s'est redessinée avec ce qui vient d'être écrit.
async function relue(page) {
  for (let i = 0; i < 2; i++) {
    const reponse = page.waitForResponse(/donnees\/atelier\.json/);
    kabiri.relire();
    await reponse;
  }
}

test('REQ016_AC2_AC4_AC5_AC6_AC7_AC8 REQ107_AC7_AC8 : de l’idée à la spec validée (P-001)', async ({ page, context }) => {
  kabiri = await lancerKabiri();
  choisirTaux(kabiri);
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  const image = join(kabiri.dossier, MAQUETTE);
  mkdirSync(dirname(image), { recursive: true });
  writeFileSync(image, Buffer.from(PNG, 'base64'));
  await page.goto(kabiri.adresse);
  await expect(page).toHaveURL(/#\/atelier$/);
  await expect(page.getByRole('heading', { name: 'Que veux-tu construire ?' })).toBeVisible();
  await expect(page.getByText('Tu as déjà des spécifications ?')).toContainText('.kabiri/specs/');

  // Idée vide : le message, et rien ne démarre.
  const idee = page.getByRole('textbox', { name: 'Ton idée' });
  await idee.fill('   ');
  await bouton(page, "Commencer l'atelier").click();
  await expect(page.getByRole('alert')).toHaveText(IDEE_VIDE);
  await expect(idee).toHaveAttribute('aria-invalid', 'true');
  await expect(idee).toHaveAccessibleDescription(IDEE_VIDE);
  await expect(idee).toBeFocused();
  await relue(page);
  await expect(page.getByRole('alert')).toHaveText(IDEE_VIDE);
  expect(existsSync(kabiri.session(1, 'pid'))).toBe(false);
  await expect(page.getByRole('heading', { name: 'Que veux-tu construire ?' })).toBeVisible();

  await idee.fill(IDEE);
  await bouton(page, "Commencer l'atelier").click();
  await kabiri.attendreSession(1);
  const attente = page.getByRole('status').filter({ hasText: SUITE });
  const arreter = bouton(page, "Arrêter l'atelier");
  const phases = page.getByRole('complementary', { name: 'Phases' });
  const courante = phases.locator('[aria-current="step"]');
  await expect(attente).toBeVisible();
  await expect(arreter).toBeEnabled();
  await expect(phases.getByRole('listitem')).toHaveCount(7);
  await expect(courante).toHaveText('1Problème');
  // Encore à zéro, le coût est seul.
  const coutAtelier = phases.locator('.note');
  const coutSeul = (cout) => `Coût estimé de l'atelier : ${cout} €`;
  await expect(coutAtelier).toHaveText(coutSeul('0,00'));
  // Ce que Kabiri compte vient des transcriptions (tests/atelier.rs) : ici, ce qu'il en rend.
  let compte = { cout: 0.9333, tokens: 920_000 };
  await page.route('**/donnees/atelier.json', async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...(await response.json()), ...compte } });
  });
  await relue(page);
  await expect(coutAtelier).toHaveText(`${coutSeul('0,84')} · 920 k tokens`);
  // Tokens inconnus : le même coût, seul.
  compte = { cout: 0.9333, tokens: null };
  await relue(page);
  await expect(coutAtelier).toHaveText(coutSeul('0,84'));
  await page.unrouteAll({ behavior: 'wait' });

  // La phase 5 et ses écrans, en images.
  kabiri.ecrire('specs/produit.md', SPEC('en cours · Phase: 5'));
  const decision = kabiri.demander('atelier', 'AskUserQuestion', {
    questions: [ECRANS],
  });
  const ecrans = page.getByRole('group', { name: 'Parcours 1' });
  await expect(ecrans).toBeVisible();
  await expect(ecrans).toContainText(ECRANS.question);
  await expect(courante).toHaveText('5Interface');
  await expect(page.getByRole('heading', { name: 'Interface' })).toBeVisible();
  await expect(attente).toHaveCount(0);
  const maquette = ecrans.getByRole('img', { name: 'Maquette recherche.png' });
  await expect.poll(() => maquette.evaluate((i) => i.naturalWidth)).toBe(1);
  await expect(ecrans.getByRole('link', { name: 'Ouvrir en grand' })).toHaveAttribute(
    'target',
    '_blank',
  );
  // Ni avis ni panneau : l'onglet montre la question en entier.
  await expect(page.getByText("L'atelier te pose une question.")).toHaveCount(0);

  // « Ajuster » sans commentaire : le message, et rien n'est envoyé.
  const envoyer = bouton(page, 'Envoyer la réponse');
  const commentaire = ecrans.getByRole('textbox', {
    name: 'Autre réponse ou précisions',
  });
  await ecrans.getByRole('radio', { name: /Ajuster/ }).check();
  await envoyer.click();
  await expect(ecrans.getByRole('alert')).toHaveText("Dis ce qu'il faut changer.");
  await expect(commentaire).toBeFocused();
  expect(questions()).toHaveLength(1);
  // Une mise à jour garde la saisie, le choix et le focus.
  await commentaire.fill('Des photos plus grandes');
  kabiri.ecrire('specs/produit.md', SPEC('en cours · Phase: 6'));
  await expect(courante).toHaveText('6Relecture');
  await relue(page);
  await expect(commentaire).toHaveValue('Des photos plus grandes');
  await expect(commentaire).toBeFocused();
  await expect(ecrans.getByRole('radio', { name: /Ajuster/ })).toBeChecked();
  await envoyer.click();
  expect((await decision).updatedInput.answers).toEqual({
    [ECRANS.question]: 'Ajuster. Précisions\u00a0: Des photos plus grandes',
  });

  // Entre deux questions.
  await expect(attente).toBeVisible();
  await expect(arreter).toBeEnabled();

  // Ailleurs, l'avis et « Répondre » mènent à l'onglet Atelier.
  const nav = page.getByRole('navigation', { name: 'Vues' });
  await nav.getByRole('link', { name: 'Kanban' }).click();
  const deux = kabiri.demander('atelier', 'AskUserQuestion', {
    questions: DEUX,
  });
  const avis = page.getByRole('status').filter({ hasText: "L'atelier te pose une question." });
  await expect(avis).toBeVisible();
  await avis.getByRole('button', { name: 'Répondre' }).click();
  await expect(page).toHaveURL(/#\/atelier$/);
  await expect(page.getByRole('group', { name: 'Photos' })).toBeVisible();
  await expect(avis).toHaveCount(0);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  for (const nom of ['Approuver (Recommandé)', 'Plus tard']) {
    await page.getByRole('radio', { name: nom }).check();
  }
  await bouton(page, 'Envoyer les réponses').click();
  expect(Object.values((await deux).updatedInput.answers)).toEqual([
    'Approuver (Recommandé)',
    'Plus tard',
  ]);

  // La session coupée, puis arrêtée : la page propose de reprendre.
  kabiri.finir(1, '{"is_error": true, "result": "limite d\'usage atteinte."}');
  await expect(page.getByRole('heading', { name: 'Atelier arrêté' })).toBeVisible();
  await expect(page.getByText("La session s'est coupée : limite d'usage atteinte.")).toBeVisible();
  await expect(page.getByText('Phase 6 : Relecture')).toBeVisible();
  await expect(page.getByText(IDEE)).toBeVisible();
  await bouton(page, "Reprendre l'atelier").click();
  await kabiri.attendreSession(2);
  await expect(attente).toBeVisible();

  // Validée : son résumé et ses trois actions.
  kabiri.ecrire('specs/produit.md', SPEC('terminé'));
  kabiri.finir(2, REUSSIE);
  const titre = page.getByRole('heading', { name: 'Spec validée' });
  await expect(titre).toBeVisible();
  await expect(page.getByText('Prête à construire')).toBeVisible();
  await expect(page.getByText('puis livrera la première version.')).toBeVisible();
  await expect(
    page.getByText(
      'Carnet de recettes : 2 fonctionnalités, 3 exemples, 1 parcours et 1 maquette approuvés.',
    ),
  ).toBeVisible();
  await expect(page.locator('ul.simple li')).toHaveText([
    'Ajouter une recette',
    'Chercher par ingrédient',
  ]);
  await expect(bouton(page, 'Construire')).toBeEnabled();
  await expect(bouton(page, 'Construire')).toHaveClass(/fort/);
  await expect(courante).toHaveCount(0);
  await expect(phases.getByRole('img', { name: 'fait' })).toHaveCount(7);

  const lire = bouton(page, 'Lire la spec');
  await lire.click();
  const panneau = page.getByRole('dialog', { name: 'Spec' });
  await expect(panneau.getByRole('heading', { name: 'Ajouter une recette' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(lire).toBeFocused();

  // Elle reste après un rechargement, et l'atelier se reprend.
  await page.reload();
  await bouton(page, "Reprendre l'atelier").click();
  await kabiri.attendreSession(3);
  expect(readFileSync(kabiri.session(3, 'entree'), 'utf8')).toBe('/factory:ideate');
  expect(lu('specs/produit.md')).toContain('Atelier: en cours · Phase: 7');
  await expect(courante).toHaveText('7Validation');
  // Kabiri arrêté : « Arrêter l'atelier » ne s'envoie plus.
  await expect(arreter).toBeEnabled();
  await kabiri.couper();
  await expect(arreter).toBeDisabled();
});

test('REQ014_AC34 : les cartes de l’Atelier disent la limite d’usage et son heure', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  await page.clock.setFixedTime(new Date(2026, 11, 30, 18, 10));
  await page.setViewportSize({ width: 390, height: 844 });
  const limite = (heure) => ({
    nom: 'Limite de 5 h atteinte',
    fin: new Date(2026, 11, 30, heure, 0).toISOString(),
  });
  let atelier = {
    etat: 'arrete',
    phases: ['Problème', 'Périmètre'],
    phase: 2,
    validee: false,
    cout: null,
    idee: IDEE,
    cause: 'Limite de 5 h atteinte',
    limite: limite(20),
    raison: null,
    specs: [],
  };
  await page.route('**/donnees/atelier.json', (route) => route.fulfill({ json: atelier }));
  await page.goto(`${kabiri.adresse}/#/atelier`);
  const carte = page.locator('section.carte').filter({ has: page.getByRole('heading', { level: 2 }) });
  const dite = (heure) => `Limite de 5 h atteinte, fin à ${heure}. Rien ne reprend sans toi.`;
  await expect(page.getByRole('heading', { name: 'Atelier arrêté' })).toBeVisible();
  await expect(carte.getByText(dite('20:00'), { exact: true })).toBeVisible();
  await expect(carte).not.toContainText("La session s'est coupée");
  expect(await debordement(page)).toBe(0);
  // La limite revient avec une autre heure : la carte suit.
  atelier = { ...atelier, limite: limite(21) };
  kabiri.relire();
  await expect(carte.getByText(dite('21:00'), { exact: true })).toBeVisible();

  const priseEnCharge = (heure) => ({
    ...atelier,
    etat: 'aucun',
    prise_en_charge: {
      etat: 'interrompue',
      commits: 3,
      fichiers_suivis: 12,
      version: null,
      fichiers: [],
      raison: null,
      cause: 'Limite de 5 h atteinte',
      limite: limite(heure),
    },
  });
  atelier = priseEnCharge(20);
  kabiri.relire();
  await expect(page.getByRole('heading', { name: 'Prise en charge interrompue' })).toBeVisible();
  await expect(carte.getByText(dite('20:00'), { exact: true })).toBeVisible();
  await expect(carte).not.toContainText("La session s'est coupée");
  expect(await debordement(page)).toBe(0);
  atelier = priseEnCharge(21);
  kabiri.relire();
  await expect(carte.getByText(dite('21:00'), { exact: true })).toBeVisible();
});

test('REQ104_AC23_AC26 : les cartes de l’Atelier disent la session bloquée et sa cause', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  await page.setViewportSize({ width: 390, height: 844 });
  const cause = `erreur de Claude (${'x'.repeat(200)}…), même après une relance`;
  let atelier = {
    etat: 'arrete',
    phases: ['Problème', 'Périmètre'],
    phase: 2,
    validee: false,
    cout: null,
    idee: IDEE,
    cause,
    raison: null,
    specs: [],
  };
  await page.route('**/donnees/atelier.json', (route) => route.fulfill({ json: atelier }));
  await page.goto(`${kabiri.adresse}/#/atelier`);
  const carte = page.locator('section.carte').filter({ has: page.getByRole('heading', { level: 2 }) });
  await expect(
    carte.getByText(`La session s'est coupée : ${cause}.`, { exact: true }),
  ).toBeVisible();
  // La même cause, devenue celle d'un blocage : la carte suit.
  atelier = { ...atelier, bloquee: true };
  kabiri.relire();
  const bloquee = `La session s'est bloquée : ${cause}.`;
  await expect(carte.getByText(bloquee, { exact: true })).toBeVisible();
  await expect(carte).not.toContainText("s'est coupée");
  await expect(carte.getByRole('button')).toHaveText(["Reprendre l'atelier"]);
  expect(await debordement(page)).toBe(0);

  atelier = {
    ...atelier,
    etat: 'aucun',
    bloquee: undefined,
    prise_en_charge: {
      etat: 'interrompue',
      commits: 3,
      fichiers_suivis: 12,
      version: null,
      fichiers: [],
      raison: null,
      cause: bloquee,
    },
  };
  kabiri.relire();
  await expect(page.getByRole('heading', { name: 'Prise en charge interrompue' })).toBeVisible();
  await expect(carte.getByText(bloquee, { exact: true })).toBeVisible();
  await expect(carte.getByRole('button')).toHaveText(['Reprendre la prise en charge']);
  expect(await debordement(page)).toBe(0);
});

test('REQ017_AC5 : ticket #7 en cours, l’atelier attend et l’idée reste modifiable', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri({ delai: 0 });
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/kanban.json', {
    $schema:
      'https://raw.githubusercontent.com/tixplop/simple-factory/master/schemas/kanban.schema.json',
    format: 1,
    suivant: 7,
    questions: [],
    tickets: [],
  });
  kabiri.kanban(['soumettre', 'prêt'], 'Importer une recette');
  await kabiri.attendreSession(1);
  await page.goto(`${kabiri.adresse}/#/atelier`);

  const commencer = bouton(page, "Commencer l'atelier");
  const raison =
    "L'atelier pourra commencer quand « Analyse » et « Développement » seront vides. Il y reste #7.";
  await expect(commencer).toBeDisabled();
  await expect(commencer).toHaveAccessibleDescription(raison);
  await expect(page.getByText(raison)).toBeVisible();
  // Le produit existe : la question porte sur ce qui change.
  await expect(page.getByRole('heading', { name: 'Que veux-tu changer ?' })).toBeVisible();
  await expect(page.getByText('Tu as déjà des spécifications ?')).toBeHidden();
  const idee = page.getByRole('textbox', { name: 'Ton idée' });
  await idee.fill(IDEE);
  await relue(page);
  await expect(idee).toHaveValue(IDEE);
  await expect(idee).toBeEditable();

  // Le ticket fini, le bouton redevient actif et la saisie est restée.
  kabiri.kanban(['fait', '7']);
  kabiri.finir(1, REUSSIE);
  await expect(commencer).toBeEnabled();
  await expect(commencer).toHaveAccessibleDescription('');
  await expect(idee).toHaveValue(IDEE);
});
