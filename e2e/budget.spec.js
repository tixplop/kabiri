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
  ['Semaine, Opus', 88],
];
const TEXTES = TROIS.map(([nom, reste]) => `${nom} ${reste}\u00a0%`);

const budget = (page) => page.locator('main > .haut + .budget');
const limites = (page) =>
  page.getByRole('list', { name: 'Budget Claude restant' }).getByRole('listitem');
const jauges = (page) => budget(page).locator('.jauge');

// Sert à la page le budget que `montrer` lui donne ensuite, sans la recharger.
async function simuler(page, premier) {
  let valeur = premier;
  await page.route('**/donnees/budget.json', (route) => route.fulfill({ json: valeur }));
  await page.goto(`${kabiri.adresse}/#/`);
  return (suivante) => {
    valeur = suivante;
    kabiri.relire();
  };
}

test("REQ026_AC1_AC2_AC7_AC8 : les limites lues par Kabiri, sous l'en-tête des dix onglets", async ({
  page,
}) => {
  await page.goto(kabiri.adresse);
  const vues = page.getByRole('navigation', { name: 'Vues' });
  for (const nom of [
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
  ]) {
    await vues.getByRole('link', { name: nom, exact: true }).click();
    await expect(vues.getByRole('link', { name: nom, exact: true })).toHaveAttribute('aria-current', 'page');
    await expect(budget(page).locator('> span'), nom).toHaveText('Budget Claude restant');
    await expect(limites(page), nom).toHaveText(TEXTES, { useInnerText: true });
    await expect(jauges(page), nom).toHaveCount(TEXTES.length);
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
    await expect(jauges(page)).toHaveCount(0);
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
  await expect(jauges(page)).toHaveCount(3);
  for (const element of [...(await limites(page).all()), ...(await jauges(page).all())]) {
    await expect(element).toBeInViewport({ ratio: 1 });
  }
  const largeurs = await page.evaluate(() => [
    document.documentElement.scrollWidth,
    document.documentElement.clientWidth,
  ]);
  expect(largeurs[0]).toBe(largeurs[1]);
});

test('REQ026_AC13_AC14_AC15_AC16 : une jauge par limite, rouge sous 20 %, dans les deux thèmes', async ({
  page,
}) => {
  const NOMS = ['Session', 'Semaine, tous les modèles', 'Semaine, Opus', 'Semaine, Sonnet'];
  const quatre = (restes) => lu(...NOMS.map((nom, i) => [nom, restes[i]]));
  const montrer = await simuler(page, quatre([100, 20, 19, 0]));
  // La couleur d'un token, telle que le navigateur la calcule dans le thème affiché.
  const token = (nom) =>
    page.evaluate((nom) => {
      const temoin = document.body.appendChild(document.createElement('i'));
      temoin.style.color = `var(${nom})`;
      const { color } = getComputedStyle(temoin);
      temoin.remove();
      return color;
    }, nom);
  const verifier = async (restes) => {
    await expect(limites(page)).toHaveText(
      NOMS.map((nom, i) => `${nom} ${restes[i]}\u00a0%`),
      { useInnerText: true },
    );
    await expect(jauges(page)).toHaveCount(restes.length);
    const [accent, neutre, erreur, doux, texte] = await Promise.all(
      ['--accent', '--neutre', '--erreur', '--doux', '--texte'].map(token),
    );
    for (const [i, reste] of restes.entries()) {
      const limite = limites(page).nth(i);
      const jauge = limite.locator('.jauge');
      const rempli = jauge.locator('i');
      const nom = limite.locator('span:not(.jauge)');
      const cas = `${NOMS[i]} à ${reste} %`;
      await expect(jauge, cas).toHaveAttribute('aria-hidden', 'true');
      await expect(jauge, cas).toHaveText('');
      await expect(jauge, cas).not.toHaveAttribute('role');
      const part = await rempli.evaluate(
        (e) => e.getBoundingClientRect().width / e.parentElement.clientWidth,
      );
      expect(part, cas).toBeCloseTo(reste / 100, 3);
      await expect(rempli, cas).toHaveCSS('background-color', reste < 20 ? erreur : accent);
      await expect(jauge, cas).toHaveCSS('border-color', reste < 20 ? erreur : neutre);
      // Le contour reste visible, même vide.
      await expect(jauge, cas).toHaveCSS('border-width', '1px');
      await expect(jauge, cas).toHaveCSS('border-style', 'solid');
      const [trait, ecrit] = [await jauge.boundingBox(), await nom.boundingBox()];
      expect([trait.width, trait.height], cas).toEqual([80, 8]);
      expect(trait.x + trait.width, cas).toBeLessThanOrEqual(ecrit.x);
      expect(trait.y, cas).toBeGreaterThanOrEqual(ecrit.y);
      expect(trait.y + trait.height, cas).toBeLessThanOrEqual(ecrit.y + ecrit.height);
      await expect(nom, cas).toHaveCSS('color', doux);
      await expect(nom.locator('b'), cas).toHaveCSS('color', texte);
    }
    return erreur;
  };
  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  const sombre = await verifier([100, 20, 19, 0]);
  await bouton(page, 'Passer au thème clair').click();
  expect(await verifier([100, 20, 19, 0])).not.toBe(sombre);

  // Chaque jauge suit sa limite : l'une passe sous le seuil, l'autre le repasse.
  await montrer(quatre([100, 19, 20, 0]));
  await verifier([100, 19, 20, 0]);
  await bouton(page, 'Passer au thème sombre').click();
  await verifier([100, 19, 20, 0]);
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});
