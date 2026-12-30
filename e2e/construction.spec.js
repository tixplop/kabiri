// V-003, V-005 et V-006 — construire depuis la page, et reprendre une construction interrompue.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, lancerKabiri } from './aides.js';

const AUCUNE =
  "Aucune commande pour l'instant. Elle apparaîtra ici dès qu'un atelier, une construction ou un ticket démarre.";
const REUSSIE = '{"is_error": false, "result": "fini"}';
const SPEC = `# Carnet de recettes
Atelier: terminé

## Fonctionnalités
### Ajouter une recette
`;
const STACK = {
  header: 'Base de données',
  question: 'Quelle base de données pour les recettes ?',
  options: [{ label: 'SQLite (Recommandé)' }, { label: 'PostgreSQL' }],
};

let kabiri;
test.afterEach(() => kabiri?.arreter());

const avis = (page, debut) => page.locator('.avis').filter({ hasText: debut });
const git = (...args) =>
  execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', ...args], {
    cwd: kabiri.dossier,
  });
// `suivi.sh …` de la factory, comme la session le lance.
const suivi = (...args) =>
  execFileSync('bash', [join(import.meta.dirname, '../factory/plugin/scripts/suivi.sh'), ...args], {
    cwd: kabiri.dossier,
    env: {
      ...process.env,
      CLAUDE_CONFIG_DIR: join(kabiri.dossier, '.kabiri/claude'),
      KABIRI_PROGRAMME: join(import.meta.dirname, '../target/debug/kabiri'),
    },
  });

async function lancer(context) {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
}

test('REQ019_AC1_AC3 : « Construire », puis la question sur la stack (P-001)', async ({ page, context }) => {
  await lancer(context);
  // Un atelier qui vient d'être validé.
  kabiri.ecrire('factory/suivis/atelier.json', {
    idee: 'des recettes',
    debut: null,
    cout: 0.84,
    cause: '',
    validees: [],
    validee: join(kabiri.dossier, '.kabiri/specs/produit.md'),
  });
  kabiri.ecrire('specs/produit.md', SPEC);
  await page.goto(`${kabiri.adresse}/#/atelier`);
  await bouton(page, 'Construire').click();

  // La commande en cours : ses étapes, sa progression et son coût.
  await expect(page).toHaveURL(/#\/en-cours$/);
  await kabiri.attendreSession(1);
  expect(readFileSync(kabiri.session(1, 'entree'), 'utf8')).toBe('/factory:build');
  await expect(page.getByRole('heading', { name: 'Construction · recettes' })).toBeVisible();
  await expect(page.locator('.etapes li')).toContainText([
    'Spécifier et proposer la stack',
    'Validation de la stack',
    'Design UX/UI',
    'Plan des tâches',
    'Réalisation des tâches',
    'Suite complète',
    'Livraison',
  ]);
  const progression = page.getByRole('progressbar', {
    name: 'Progression de la commande',
  });
  await expect(progression).toHaveAttribute('aria-valuenow', '0');
  suivi('étape', 'specifier', 'fait');
  await expect(progression).toHaveAttribute('aria-valuenow', '15');
  const fichier = join(kabiri.dossier, '.kabiri/factory/suivis/suivi.json');
  const lu = JSON.parse(readFileSync(fichier, 'utf8'));
  const cout = { appels: 1, usd: 1.9, sans_tarif: 0, entree: 10, sortie: 10 };
  kabiri.ecrire('factory/suivis/suivi.json', {
    ...lu,
    cout: { ...cout, cache_ecriture: 0, cache_lecture: 0 },
  });
  await expect(page.locator('.global')).toContainText('environ 1,90 $');

  // Pendant la construction, l'atelier dit pourquoi ses boutons attendent.
  await page.getByRole('link', { name: 'Atelier' }).click();
  await expect(bouton(page, 'Construire')).toBeDisabled();
  await expect(bouton(page, 'Construire')).toHaveAccessibleDescription(
    'Une construction est en cours.',
  );
  await expect(bouton(page, "Reprendre l'atelier")).toBeDisabled();
  await expect(bouton(page, "Reprendre l'atelier")).toHaveAccessibleDescription(
    "Une construction est en cours. L'atelier pourra reprendre quand elle sera finie.",
  );

  // La question sur la stack, puis la réponse : la session la reçoit et continue.
  await page.getByRole('link', { name: 'Développement', exact: true }).click();
  const decision = kabiri.demander('construction', 'AskUserQuestion', {
    questions: [STACK],
  });
  const question = avis(page, 'La construction te pose une question.');
  await expect(question).toContainText(STACK.question);
  await question.getByRole('button', { name: 'Répondre' }).click();
  const panneau = page.getByRole('dialog');
  await expect(panneau).toContainText('Construction · recettes');
  await panneau.getByRole('radio', { name: /SQLite/ }).check();
  await panneau.getByRole('button', { name: 'Envoyer la réponse' }).click();
  expect((await decision).updatedInput.answers).toEqual({
    [STACK.question]: 'SQLite (Recommandé)',
  });
  await expect(panneau).toHaveCount(0);
  await expect(question).toHaveCount(0);
});

test('REQ019_AC7 : construction interrompue, l’avis et « Reprendre la construction »', async ({
  page,
  context,
}) => {
  await lancer(context);
  await page.goto(`${kabiri.adresse}/#/en-cours`);
  await expect(page.getByText(AUCUNE)).toBeVisible();
  await expect(page.locator('.avis')).toHaveCount(0);

  // Des spécifications déposées : « Construire » sans atelier.
  kabiri.ecrire('specs/recettes.md', SPEC);
  await page.goto(`${kabiri.adresse}/#/atelier`);
  const carte = page.locator('section', {
    has: page.getByRole('heading', { name: 'Spécifications trouvées' }),
  });
  await expect(carte.locator('li')).toHaveText(['recettes.md']);
  await expect(bouton(page, 'Construire')).toHaveClass(/fort/);
  await expect(bouton(page, "Commencer l'atelier")).not.toHaveClass(/fort/);
  await expect(page.getByText('Tu as déjà des spécifications ?')).toBeHidden();
  await bouton(page, 'Construire').click();
  await kabiri.attendreSession(1);
  kabiri.finir(1, '{"is_error": true, "result": "limite d\'usage atteinte."}');

  const texte = "Construction interrompue. La session s'est coupée : limite d'usage atteinte.";
  const interrompue = avis(page, 'Construction interrompue.');
  const reprendre = interrompue.getByRole('button', {
    name: 'Reprendre la construction',
  });
  await expect(interrompue.locator('span').first()).toHaveText(
    `${texte} Rien ne reprend sans toi.`,
  );
  await expect(reprendre).toBeEnabled();
  await page.getByRole('link', { name: 'Kanban' }).click();
  await expect(interrompue).toBeVisible();

  // Un refus s'affiche, et l'avis reste.
  await page.route('**/api/kanban', (route) =>
    route.fulfill({
      status: 400,
      json: { erreur: 'Une construction est en cours.' },
    }),
  );
  await reprendre.click();
  await expect(page.getByRole('alert')).toHaveText('Une construction est en cours.');
  await expect(reprendre).toBeEnabled();
  await page.unroute('**/api/kanban');

  await reprendre.click();
  await kabiri.attendreSession(2);
  await expect(interrompue).toHaveCount(0);
  await expect(page.getByRole('alert')).toHaveCount(0);

  // Livrée : la page permet de nouveau de commencer un atelier.
  git('commit', '--quiet', '--allow-empty', '-m', 'v0');
  git('tag', 'v0.1.0');
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.finir(2, REUSSIE);
  await page.getByRole('link', { name: 'Atelier' }).click();
  await expect(page.getByRole('heading', { name: 'Que veux-tu changer ?' })).toBeVisible();
  await expect(carte).toBeHidden();
  await expect(bouton(page, "Commencer l'atelier")).toBeEnabled();
  await expect(bouton(page, "Commencer l'atelier")).toHaveClass(/fort/);
  await expect(interrompue).toHaveCount(0);
});
