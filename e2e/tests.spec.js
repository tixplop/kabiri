// V-012 — la durée des tests : la dernière suite, les tests en hausse et les plus lents, et le
// ticket qui les allège (P-010).
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, contenuKanban, lancerKabiri } from './aides.js';

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
});
test.afterEach(() => kabiri?.arreter());

const tickets = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'))
    .tickets;
const ecrireDurees = (durees) =>
  kabiri.ecrire('factory/suivis/tests.js', `testsRecus(${JSON.stringify(durees)});\n`);

const suite = (jour, autres) => ({
  date: `2026-12-${jour}T10:00:00Z`,
  commit: 'a',
  duree: 65,
  corrigee: 65,
  facteur: 1,
  ...autres,
});
const LENT = 'tests::lent';
const LONG = 'tests::long ; bis';
const TROISIEME = 'tests::troisième';
const DUREES = {
  suites: [suite('01', { duree: 50, corrigee: 50, tests: 9 }), suite('02', { tests: 12 })],
  hausses: [{ nom: LENT, avant: 1000, apres: 2000, pct: 100, mesures: 3 }],
  // Un test en hausse n'est pas répété parmi les plus lents.
  lents: [
    { nom: LONG, duree: 4000 },
    { nom: LENT, duree: 2000 },
    { nom: TROISIEME, duree: 1500 },
  ],
};

const AUCUNE =
  "Aucune suite de tests mesurée pour l'instant. Les durées apparaîtront ici dès qu'une construction ou un ticket aura passé tous les tests.";
const INCONNUE =
  "Durée de chaque test inconnue : les commandes de test n'écrivent pas de rapport JUnit dans .test-data/junit/.";
const RIEN = 'Coche un ou plusieurs tests : ils iront dans un même ticket.';
const UN = '1 test choisi.';
const DEUX = '2 tests choisis, pour un seul ticket.';

test('REQ035_AC1_AC2_AC3_AC4_AC5_AC6_AC7_AC8_AC9_AC10_AC11_AC12 : les durées dans leur onglet, et les tests choisis en un ticket (P-010)', async ({
  page,
}) => {
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban());
  // Le projet a un modèle : la demande écrite depuis cet onglet n'en propose pas (REQ-049).
  const ranger = { nom: 'Ranger', titre: '', texte: 'Range.', parametres: [] };
  kabiri.ecrire('modeles.json', JSON.stringify({ modeles: [ranger] }));
  await page.goto(`${kabiri.adresse}/#/tests`);
  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  const nav = page.getByRole('navigation', { name: 'Vues' });
  const vue = page.locator('.contenu');
  const titre = page.getByRole('heading', { level: 2, name: 'Durée des tests' });
  const creer = bouton(vue, 'Créer le ticket');
  const aide = vue.getByRole('status').filter({ hasText: /choisi|Coche/ });
  const cases = vue.getByRole('checkbox');
  const laCase = (nom) => vue.getByRole('checkbox', { name: nom, exact: true });
  const sansTableauNiBouton = async () => {
    await expect(vue.getByRole('table')).toHaveCount(0);
    await expect(creer).toHaveCount(0);
    await expect(cases).toHaveCount(0);
  };

  // Aucune suite mesurée, aucune commande.
  await expect(titre).toBeVisible();
  await expect(nav.getByRole('link', { name: 'Durée des tests' })).toHaveAttribute(
    'aria-current',
    'page',
  );
  await expect(vue.locator('p')).toHaveText([AUCUNE]);
  await sansTableauNiBouton();

  // La durée de chaque test est inconnue.
  ecrireDurees({ suites: [suite('02')], hausses: [], lents: [] });
  await expect(vue.locator('p')).toHaveText([/^Dernière suite verte\s: 1 min · /, INCONNUE]);
  await sansTableauNiBouton();

  // Les durées arrivent, toujours sans commande.
  ecrireDurees(DUREES);
  await expect(vue.locator('.carte > p').first()).toHaveText(
    /^Dernière suite verte\s: 1 min · 12 tests · .+ · \+30\s% depuis le 01\/12\/2026 \(\+3 tests\)$/,
  );
  await expect(vue.locator('tbody tr')).toHaveText([
    'En hausse',
    `${LENT}1,0 s2,0 s+100 %`,
    'Les plus lents',
    `${LONG}4,0 s`,
    `${TROISIEME}1,5 s`,
  ]);
  await expect(cases).toHaveCount(3);
  for (const nom of [LENT, LONG, TROISIEME]) await expect(laCase(nom)).toHaveAccessibleName(nom);
  await expect(creer).toBeVisible();
  await expect(creer).toBeDisabled();
  await expect(aide).toHaveText(RIEN);
  await expect(creer).toHaveAccessibleDescription(RIEN);

  // Espace coche ; la zone annoncée reste la même, mise à jour sur place, le focus sur la case.
  await aide.evaluate((e) => {
    // Une propriété, pas un attribut : le bloc ne doit différer en rien d'un nouveau dessin.
    e.gardee = true;
  });
  await laCase(LENT).focus();
  await page.keyboard.press('Space');
  await expect(laCase(LENT)).toBeChecked();
  await expect(laCase(LENT)).toBeFocused();
  await expect(aide).toHaveText(UN);
  await expect(creer).toBeEnabled();
  await expect(creer).toHaveAccessibleDescription(UN);
  await laCase(LONG).focus();
  await page.keyboard.press('Space');
  await expect(aide).toHaveText(DEUX);
  await expect(laCase(LONG)).toBeFocused();
  // Un nouveau dessin ne remplace pas le bloc, identique à celui mis à jour sur place.
  await page.evaluate(() => dispatchEvent(new Event('resize')));
  expect(await aide.evaluate((e) => e.gardee)).toBe(true);

  // De nouvelles durées : le test disparu est oublié, l'autre reste coché, avec le focus.
  ecrireDurees({ ...DUREES, hausses: [], lents: [{ nom: LONG, duree: 5000 }, DUREES.lents[2]] });
  await expect(cases).toHaveCount(2);
  await expect(vue.locator('tbody tr').nth(1)).toHaveText("Aucun test n'a nettement ralenti.");
  await expect(laCase(LONG)).toBeChecked();
  await expect(laCase(LONG)).toBeFocused();
  await expect(aide).toHaveText(UN);
  ecrireDurees(DUREES);
  await expect(cases).toHaveCount(3);
  await expect(laCase(LENT)).not.toBeChecked();
  await expect(laCase(LONG)).toBeChecked();
  await laCase(LENT).check();

  // La commande finie ne montre plus les durées, et l'onglet les garde ainsi que les choix.
  kabiri.ecrire('factory/suivis/suivi.json', {
    commande: 'build',
    arguments: '',
    statut: 'terminé',
    debut: '2026-12-02T09:00:00Z',
    mise_a_jour: '2026-12-02T10:00:00Z',
    fin: '2026-12-02T10:00:00Z',
    progression: 100,
    compteurs: { info: 0, alerte: 0, erreur: 0 },
    etapes: [],
    messages: [],
  });
  await nav.getByRole('link', { name: 'Développement', exact: true }).click();
  await expect(page.locator('.pastille')).toHaveText('Terminé');
  await expect(titre).toHaveCount(0);
  await expect(vue).not.toContainText('Dernière suite verte');
  await expect(vue).not.toContainText(LONG);
  await expect(cases).toHaveCount(0);
  await nav.getByRole('link', { name: 'Durée des tests' }).click();
  await expect(cases).toHaveCount(3);
  await expect(laCase(LENT)).toBeChecked();
  await expect(laCase(LONG)).toBeChecked();

  // Le panneau : la demande écrite ; fermé, rien n'est créé et les cases restent cochées.
  const panneau = page.getByRole('dialog', { name: 'Nouveau ticket' });
  // Dans l'ordre où les tests ont été cochés.
  const demande = 'Alléger la suite : « tests::long , bis », « tests::lent »';
  const gardees = async () => {
    await expect(panneau).toHaveCount(0);
    await expect(laCase(LENT)).toBeChecked();
    await expect(laCase(LONG)).toBeChecked();
    await expect(aide).toHaveText(DEUX);
    expect(tickets()).toEqual([]);
  };
  await creer.click();
  await expect(panneau.getByLabel('Que veux-tu ?')).toHaveValue(demande);
  await expect(panneau.getByRole('combobox', { name: 'Modèle', exact: true })).toHaveCount(0);
  await expect(panneau.getByRole('radio', { name: /^À trier/ })).toBeChecked();
  expect(tickets()).toEqual([]);
  await bouton(panneau, 'Fermer').click();
  await gardees();
  // Un envoi refusé ne décoche rien.
  await page.route('**/api/kanban', (route) =>
    route.fulfill({ status: 409, json: { erreur: 'Refusé.' } }),
  );
  await creer.click();
  await bouton(panneau, 'Créer le ticket').click();
  await expect(panneau.getByRole('alert').filter({ hasText: 'Refusé.' })).toBeVisible();
  await bouton(panneau, 'Fermer').click();
  await gardees();
  await page.unroute('**/api/kanban');

  // Ticket créé : le panneau se ferme et les cases se décochent.
  await creer.click();
  await bouton(panneau, 'Créer le ticket').click();
  await expect(panneau).toHaveCount(0);
  expect(tickets()).toHaveLength(1);
  expect(tickets()[0]).toMatchObject({ type: 'demande', statut: 'à-trier', texte: demande });
  for (const nom of [LENT, LONG, TROISIEME]) await expect(laCase(nom)).not.toBeChecked();
  await expect(aide).toHaveText(RIEN);
  await expect(creer).toBeDisabled();

  // Kabiri arrêté : les durées restent, rien ne se crée.
  await laCase(LONG).check();
  await expect(creer).toBeEnabled();
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
  await kabiri.couper();
  await expect(page.getByRole('status').filter({ hasText: 'Kabiri est arrêté.' })).toBeVisible();
  await expect(creer).toBeDisabled();
  await expect(vue.locator('tbody tr')).toHaveCount(5);
  await expect(vue.locator('.carte > p').first()).toContainText('Dernière suite verte : 1 min');
});
