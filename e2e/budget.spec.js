// C-020 — le budget restant de Claude Code, sous l'en-tête de chaque onglet (REQ-026).
import { expect, test } from '@playwright/test';
import { bouton, lancerKabiri } from './aides.js';

let kabiri;
test.beforeAll(async () => {
  kabiri = await lancerKabiri();
});
test.afterAll(() => kabiri?.arreter());
test.beforeEach(({ context }) => kabiri.connecter(context));

const INDISPONIBLE = 'Budget Claude indisponible';
const LECTURE = 'Budget Claude : lecture en cours…';
const lu = (...limites) => ({
  etat: 'lu',
  limites: limites.map(([nom, reste]) => ({ nom, reste })),
});
const TROIS = [
  ['Session', 95],
  ['Semaine, tous les modèles', 62],
  ['Semaine, Fable', 88],
];
const TEXTES = TROIS.map(([nom, reste]) => `${nom} ${reste}\u00a0%`);

const budget = (page) => page.locator('main > .haut + .budget');
const limites = (page) =>
  page.getByRole('list', { name: 'Budget Claude restant' }).getByRole('listitem');

// Sert à la page le budget que `montrer` lui donne ensuite, sans la recharger.
async function simuler(page, premier) {
  let valeur = premier;
  await page.route('**/donnees/budget.json', (route) => route.fulfill({ json: valeur }));
  await page.clock.install();
  await page.goto(`${kabiri.adresse}/#/`);
  return async (suivante) => {
    valeur = suivante;
    // La page relit chaque seconde.
    await page.clock.runFor(1000);
  };
}

test("REQ026_AC1_AC2_AC7_AC8 : les limites lues par Kabiri, sous l'en-tête des six onglets", async ({
  page,
}) => {
  await page.goto(kabiri.adresse);
  const vues = page.getByRole('navigation', { name: 'Vues' });
  for (const nom of [
    'Atelier',
    'Kanban',
    'Revues',
    'Statistiques',
    'Versions',
    'Commande en cours',
  ]) {
    await vues.getByRole('link', { name: nom }).click();
    await expect(vues.getByRole('link', { name: nom })).toHaveAttribute('aria-current', 'page');
    await expect(budget(page).locator('> span'), nom).toHaveText('Budget Claude restant');
    await expect(limites(page), nom).toHaveText(TEXTES, { useInnerText: true });
    // Avant les avis et « Nouveau ticket » : entre l'en-tête et tout le contenu de la vue.
    await expect(page.locator('main > .haut + .budget + .contenu'), nom).toHaveCount(1);
    await expect(page.locator('.budget'), nom).toHaveCount(1);
  }
  await vues.getByRole('link', { name: 'Kanban' }).click();
  const ligne = await budget(page).boundingBox();
  const nouveau = await bouton(page, 'Nouveau ticket').boundingBox();
  expect(ligne.y + ligne.height).toBeLessThanOrEqual(nouveau.y);
  // Le détail d'une demande le montre aussi.
  await page.goto(`${kabiri.adresse}/#/d/0`);
  await expect(limites(page)).toHaveText(TEXTES, { useInnerText: true });
});

test('REQ026_AC2_AC3_AC5_AC8_AC9 : lecture, limites données, indisponible, sans recharger', async ({
  page,
}) => {
  const montrer = await simuler(page, { etat: 'lecture', limites: [] });
  const seul = async (texte) => {
    await expect(budget(page)).toHaveText(texte);
    await expect(budget(page).locator('> span')).toHaveCount(1);
    await expect(page.getByRole('list', { name: 'Budget Claude restant' })).toHaveCount(0);
    await expect(budget(page)).not.toContainText('%');
  };
  await seul(LECTURE);
  await page.evaluate(() => {
    window.sansRechargement = true;
  });

  // Un autre modèle, au nom affiché comme du texte ; la session, absente, n'est pas montrée.
  const inconnu = 'Semaine, <img src=x>';
  await montrer(
    lu(['Semaine, tous les modèles', 0], ['Semaine, Opus', 100], [inconnu, 7]),
  );
  await expect(limites(page)).toHaveText(
    ['Semaine, tous les modèles 0\u00a0%', 'Semaine, Opus 100\u00a0%', `${inconnu} 7\u00a0%`],
    { useInnerText: true },
  );
  await expect(budget(page).locator('img')).toHaveCount(0);

  await montrer({ etat: 'indisponible', limites: [] });
  await seul(INDISPONIBLE);

  await montrer(lu(...TROIS));
  await expect(limites(page)).toHaveText(TEXTES, { useInnerText: true });
  await expect(budget(page)).not.toContainText(INDISPONIBLE);
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});

test('REQ026_AC10 : ni focus, ni annonce, et sa mise à jour ne déplace ni saisie ni défilement', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 300 });
  const montrer = await simuler(page, lu(...TROIS));
  await expect(limites(page)).toHaveCount(3);
  await expect(budget(page).locator('a, button, input, [tabindex]')).toHaveCount(0);
  expect(
    await budget(page).evaluate(
      (e) =>
        e.closest('[aria-live], [role=status], [role=alert]') ??
        e.querySelector('[aria-live], [role=status], [role=alert]'),
    ),
  ).toBeNull();
  // Le tour complet des éléments qui prennent le focus ne passe pas par le budget.
  const vus = new Set();
  for (let i = 0; i < 20; i++) {
    await page.keyboard.press('Tab');
    vus.add(
      await page.evaluate(() => Boolean(document.activeElement.closest('.budget'))),
    );
  }
  expect([...vus]).toEqual([false]);

  const change = async (session) => {
    await montrer(lu(['Session', session], ...TROIS.slice(1)));
    await expect(limites(page).first()).toHaveText(`Session ${session}\u00a0%`, {
      useInnerText: true,
    });
  };
  await bouton(page, 'Nouveau ticket').click();
  const saisie = page.getByRole('dialog').getByRole('textbox').first();
  await saisie.fill('Exporter en PDF');
  await change(50);
  await expect(saisie).toBeFocused();
  await expect(saisie).toHaveValue('Exporter en PDF');

  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.evaluate(() => scrollTo(0, 150));
  const place = () => page.evaluate(() => scrollY);
  const avant = await place();
  expect(avant).toBeGreaterThan(0);
  await change(40);
  expect(await place()).toBe(avant);
});

test('REQ026_AC11 : à 390 px, les trois limites en entier, sans défilement horizontal', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await simuler(page, lu(...TROIS));
  await expect(limites(page)).toHaveText(TEXTES, { useInnerText: true });
  for (const limite of await limites(page).all()) {
    await expect(limite).toBeInViewport({ ratio: 1 });
  }
  const largeurs = await page.evaluate(() => [
    document.documentElement.scrollWidth,
    document.documentElement.clientWidth,
  ]);
  expect(largeurs[0]).toBe(largeurs[1]);
});
