// V-001 — connexion d'un appareil (parcours P-003, étape 1, et P-005).
import { expect, test } from '@playwright/test';
import { lancerKabiri, textePied, verifierLogo } from './aides.js';

const MOT_DE_PASSE = 'courgette farcie';
const faux = (essais) => `Mot de passe faux. Encore ${essais} avant 1 minute d'attente.`;

let kabiri;
test.beforeAll(async () => {
  kabiri = await lancerKabiri({ motDePasse: MOT_DE_PASSE });
});
test.afterAll(() => kabiri?.arreter());

test('REQ021_AC6_AC7 REQ023_AC1_AC4_AC5_AC7_AC10 REQ024_AC7 REQ026_AC6 REQ034_AC9 : mot de passe faux, puis juste, puis attente après 5 essais faux', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.clock.install();
  await page.goto(kabiri.adresse);
  const champ = page.getByLabel('Mot de passe');
  const bouton = page.getByRole('button', { name: 'Ouvrir la page' });
  const alerte = page.getByRole('alert');

  await expect(page.getByRole('heading', { name: 'recettes' })).toBeVisible();
  await expect(
    page.getByText('Saisis le mot de passe fixé sur ton poste. Cet appareil sera retenu.'),
  ).toBeVisible();
  await expect(page.getByText('Oublié ? Lance kabiri --mot-de-passe sur ton poste.')).toBeVisible();
  await expect(champ).toBeFocused();
  await expect(champ).toHaveAttribute('type', 'password');
  await expect(champ).toHaveAttribute('autocomplete', 'current-password');
  await expect(page.locator('footer')).toHaveCount(0);
  await expect(page.locator('.budget')).toHaveCount(0);
  await expect(page.getByRole('button', { name: "Ouvrir l'aide" })).toHaveCount(0);
  await expect(page.locator('body')).not.toContainText('Budget');
  await expect(page.locator('body')).not.toContainText(textePied().replace('Kabiri ', ''));

  const { logo } = await verifierLogo(page, 'recettes');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  // Tab ne s'arrête pas au logo : avant le champ, rien ne prend le focus.
  await page.keyboard.press('Shift+Tab');
  await expect(logo).not.toBeFocused();
  await expect(champ).not.toBeFocused();
  await page.keyboard.press('Tab');
  await expect(champ).toBeFocused();

  await champ.press('Enter');
  await expect(alerte).toHaveText('Écris le mot de passe.');

  // Envoi par Entrée : message, champ vidé, focus dans le champ.
  await champ.fill('mauvais mot');
  await champ.press('Enter');
  await expect(alerte).toHaveText(faux('4 essais'));
  await expect(champ).toHaveValue('');
  await expect(champ).toBeFocused();
  await expect(champ).toHaveAttribute('aria-invalid', 'true');

  await page.route('**/connexion', (route) => route.abort());
  await champ.fill(MOT_DE_PASSE);
  await bouton.click();
  await expect(alerte).toHaveText('Kabiri ne répond pas. Vérifie qu\'il tourne sur ton poste.');
  await expect(bouton).toBeEnabled();
  await page.unroute('**/connexion');

  await champ.press('Enter');
  await expect(page.getByRole('navigation', { name: 'Vues' })).toBeVisible();

  await page.context().clearCookies();
  await page.reload();
  for (const essais of ['4 essais', '3 essais', '2 essais', '1 essai']) {
    await champ.fill('mauvais mot');
    await champ.press('Enter');
    await expect(alerte).toHaveText(faux(essais));
  }
  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  await page.clock.pauseAt(Date.now() + 10_000);
  await champ.fill('mauvais mot');
  await champ.press('Enter');
  await expect(alerte).toHaveText("Trop d'essais. Réessaie dans 60 s.");
  await expect(champ).toBeDisabled();
  await expect(champ).toHaveValue('');
  await expect(bouton).toBeDisabled();
  await page.clock.runFor(1000);
  await expect(alerte).toHaveText("Trop d'essais. Réessaie dans 59 s.");
  // Le lecteur d'écran n'annonce pas chaque seconde du décompte.
  await expect(alerte).toHaveAttribute('aria-live', 'off');
  await page.clock.runFor(58_000);
  await expect(alerte).toHaveText("Trop d'essais. Réessaie dans 1 s.");
  await expect(bouton).toBeDisabled();
  await page.clock.runFor(1000);
  await expect(champ).toBeEnabled();
  await expect(bouton).toBeEnabled();
  await expect(champ).toBeFocused();
  await expect(alerte).toBeHidden();
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);

  // Page rouverte pendant l'attente du serveur : elle le dit tout de suite.
  await page.reload();
  await expect(alerte).toHaveText(/^Trop d'essais\. Réessaie dans \d+ s\.$/);
  await expect(champ).toBeDisabled();
  await expect(bouton).toBeDisabled();
});

test('REQ020_AC1_AC9_AC10_AC12 : sans mot de passe, l\'adresse du terminal ouvre le projet et le navigateur est retenu', async ({
  page,
}) => {
  const libre = await lancerKabiri();
  try {
    libre.ecrire('factory/plan.md', 'Produit: recettes\n');
    await page.setViewportSize({ width: 390, height: 844 });
    const demandes = [];
    page.on('request', (demande) => demandes.push(new URL(demande.url()).pathname));
    const kanban = page.getByRole('button', { name: 'Nouveau ticket' });
    const pageDAide = async () => {
      // Le titre d'abord : la page peut encore se recharger, et le Kanban a le même logo et le même <h1>.
      await expect(page).toHaveTitle('Connexion · recettes');
      await verifierLogo(page, 'recettes');
      await expect(
        page.getByText(
          "Pour ouvrir ce projet, utilise l'adresse affichée dans le terminal. Copie-la jusqu'au bout. Ce navigateur sera ensuite retenu.",
        ),
      ).toBeVisible();
      await expect(
        page.getByText(
          "Adresse introuvable ? Lance kabiri dans le dossier du projet : elle s'affichera de nouveau.",
        ),
      ).toBeVisible();
      await expect(page.locator('input, button, a')).toHaveCount(0);
      await expect(page.locator('.connexion .doux')).toHaveCSS('margin-bottom', '0px');
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    };

    await page.goto(libre.adresse);
    await pageDAide();
    await page.waitForLoadState('networkidle');
    // Le logo posé, la page ne demande rien du projet.
    expect(demandes.filter((chemin) => chemin === '/connexion' || chemin.startsWith('/donnees/'))).toEqual(
      [],
    );
    await page.goto(`${libre.adresse}/?jeton=faux`);
    await pageDAide();

    await page.goto(libre.adresseComplete);
    await expect(kanban).toBeVisible();
    expect(new URL(page.url()).search).toBe('');
    expect(page.url()).not.toContain('jeton');
    await page.goto(libre.adresse);
    await expect(kanban).toBeVisible();

    // L'onglet reste ouvert : sa lecture suivante est refusée.
    await page.context().clearCookies();
    libre.relire();
    await pageDAide();
  } finally {
    await libre.arreter();
  }
});

test('REQ032_AC4 : mot de passe changé, la page ouverte revient à la page de connexion', async ({
  page,
}) => {
  const libre = await lancerKabiri({ motDePasse: MOT_DE_PASSE });
  try {
    await page.goto(libre.adresse);
    const champ = page.getByLabel('Mot de passe');
    await champ.fill(MOT_DE_PASSE);
    await champ.press('Enter');
    const vues = page.getByRole('navigation', { name: 'Vues' });
    await expect(vues).toBeVisible();

    await libre.changerMotDePasse('poireau vinaigrette');
    await expect(
      page.getByText('Saisis le mot de passe fixé sur ton poste. Cet appareil sera retenu.'),
    ).toBeVisible();
    await expect(champ).toBeVisible();
    await expect(vues).toHaveCount(0);
    // Ni données ni flux pour l'appareil qui n'est plus connecté.
    for (const chemin of ['changements', 'projet.json']) {
      const reponse = await page.request.get(`${libre.adresse}/donnees/${chemin}`);
      expect(reponse.status(), chemin).toBe(401);
    }
  } finally {
    await libre.arreter();
  }
});
