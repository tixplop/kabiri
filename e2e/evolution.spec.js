// V-003 — la spec d'évolution validée et son ticket.
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, lancerKabiri } from './aides.js';

const SPEC = `# Partager une recette
Atelier: terminé
Slug: partage

## Fonctionnalités
### Envoyer une recette par un lien
- Exemple : un lien → la recette paraît
`;
const NOTE = 'Le ticket sera ajouté à la fin de « Prêt » et traité comme les autres.';

let kabiri;
test.afterEach(() => kabiri?.arreter());

test('REQ018_AC3 : « Créer le ticket », puis « Voir le ticket » et un nouvel atelier', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('specs/evolution-partage.md', SPEC);
  kabiri.ecrire('factory/suivis/atelier.json', {
    idee: 'partager une recette',
    debut: null,
    cout: 2.1,
    cause: '',
    validees: [],
    validee: join(kabiri.dossier, '.kabiri/specs/evolution-partage.md'),
  });
  await page.goto(`${kabiri.adresse}/#/atelier`);

  // La carte de l'évolution validée, et dessous l'atelier suivant.
  await expect(page.getByRole('heading', { name: 'Partager une recette' })).toBeVisible();
  await expect(page.getByText('Spec validée', { exact: true })).toBeVisible();
  await expect(page.getByText('1 fonctionnalité et 1 exemple.', { exact: true })).toBeVisible();
  await expect(page.locator('ul.simple li')).toHaveText(['Envoyer une recette par un lien']);
  await expect(page.getByText(NOTE)).toBeVisible();
  const creer = bouton(page, 'Créer le ticket');
  await expect(creer).toHaveClass(/fort/);
  await expect(bouton(page, 'Lire la spec')).toBeEnabled();
  await expect(bouton(page, "Reprendre l'atelier")).toBeEnabled();
  await expect(bouton(page, 'Construire')).toHaveCount(0);
  const suite = page.getByRole('heading', { name: 'Que veux-tu changer ?' });
  await expect(suite).toBeVisible();
  await expect(
    page.getByText("Une phrase suffit. L'atelier prépare une évolution dans sa propre spec."),
  ).toBeVisible();
  const commencer = bouton(page, "Commencer l'atelier");
  await expect(commencer).toBeEnabled();
  await expect(commencer).not.toHaveClass(/fort/);

  await creer.click();
  const cree = page.getByText('Ticket #1 créé', { exact: true });
  const voir = bouton(page, 'Voir le ticket');
  await expect(cree).toBeVisible();
  await expect(voir).toBeVisible();
  await expect(creer).toHaveCount(0);
  await expect(bouton(page, "Reprendre l'atelier")).toHaveCount(0);
  await expect(page.getByText(NOTE)).toHaveCount(0);

  await page.reload();
  await expect(cree).toBeVisible();
  await expect(creer).toHaveCount(0);
  await voir.click();
  const panneau = page.getByRole('dialog', { name: 'Ticket #1' });
  await expect(panneau.getByRole('textbox', { name: 'Demande' })).toHaveValue(
    /\.kabiri\/specs\/evolution-partage\.md/,
  );
  await page.keyboard.press('Escape');

  // L'atelier suivant se commence dessous.
  await page.getByRole('textbox', { name: 'Ton idée' }).fill('des photos');
  await commencer.click();
  await kabiri.attendreSession(1);
  expect(readFileSync(kabiri.session(1, 'entree'), 'utf8')).toBe('/factory:ideate des photos');
  await expect(bouton(page, "Arrêter l'atelier")).toBeEnabled();
  await expect(suite).toHaveCount(0);
  await expect(cree).toHaveCount(0);
});
