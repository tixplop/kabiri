// La page : onglets, thème, arrêt de Kabiri et commande en cours (V-006).
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { expect, test } from '@playwright/test';
import { lancerKabiri } from './aides.js';

const ONGLETS = ['Atelier', 'Kanban', 'Revues', 'Statistiques', 'Versions', 'Commande en cours'];

let kabiri;
test.beforeEach(async () => {
  kabiri = await lancerKabiri();
});
test.afterEach(() => kabiri?.arreter());

// Écrit un fichier de la mémoire du projet, comme les scripts de la factory.
function ecrire(chemin, contenu) {
  const fichier = join(kabiri.dossier, '.kabiri', chemin);
  mkdirSync(dirname(fichier), { recursive: true });
  writeFileSync(fichier, typeof contenu === 'string' ? contenu : JSON.stringify(contenu));
}

async function ouvert(page, nom) {
  const nav = page.getByRole('navigation', { name: 'Vues' });
  await expect(nav.getByRole('link', { name: nom })).toHaveAttribute('aria-current', 'page');
  await expect(nav.locator('[aria-current]')).toHaveCount(1);
}

const cout = (usd) => ({
  appels: 4,
  entree: 1000,
  cache_ecriture: 2000,
  cache_lecture: 3000,
  sortie: 500,
  usd,
  sans_tarif: 0,
});
const debut = new Date(Date.now() - 12 * 60_000 - 5000).toISOString();
const SUIVI = {
  commande: 'build',
  arguments: 'des recettes',
  statut: 'en-attente',
  debut,
  mise_a_jour: new Date().toISOString(),
  fin: null,
  progression: 15,
  etape_courante: 'stack',
  activite: null,
  compteurs: { info: 1, alerte: 1, erreur: 0 },
  cout: cout(1.9),
  etapes: [
    {
      id: 'specifier',
      titre: 'Spécifier',
      statut: 'fait',
      detail: '11 exigences',
      total: null,
      faits: null,
      debut: '2026-01-01T10:00:00Z',
      fin: '2026-01-01T10:09:00Z',
      cout: cout(1.5),
    },
    {
      id: 'stack',
      titre: 'Validation de la stack',
      statut: 'en-cours',
      detail: '',
      total: null,
      faits: null,
      debut,
      fin: null,
    },
  ],
  taches: [
    {
      id: 'T-001',
      titre: 'Socle',
      statut: 'en-cours',
      phase: 'relecture',
      progression: 80,
      corrections: 1,
      relances: 0,
      detail: 'reviewer',
      debut,
      fin: null,
    },
    {
      id: 'T-002',
      titre: 'Liste',
      statut: 'à-faire',
      phase: null,
      progression: 0,
      corrections: 0,
      relances: 0,
      detail: '',
      debut: null,
      fin: null,
    },
  ],
  messages: [
    {
      date: debut,
      niveau: 'info',
      etape: 'specifier',
      source: 'orchestrateur',
      texte: 'Spec <b>écrite</b>',
    },
    {
      date: debut,
      niveau: 'alerte',
      etape: 'stack',
      source: 'suite',
      texte: 'Machine lente',
    },
  ],
};
const TESTS = {
  suites: [
    {
      date: debut,
      commit: 'abc',
      duree: 65,
      corrigee: 65,
      tests: 12,
      facteur: 1,
    },
  ],
  hausses: [{ nom: 'tests::lent', avant: 1000, apres: 2000, pct: 100, mesures: 3 }],
  lents: [{ nom: 'tests::long', duree: 4000 }],
};

test('REQ009_AC1_AC5_AC7_AC10 : six onglets, ouverture selon le produit, thème retenu', async ({
  page,
}) => {
  // Le thème sombre ne vient pas du réglage du système.
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto(kabiri.adresse);
  const nav = page.getByRole('navigation', { name: 'Vues' });
  await expect(nav.getByRole('link')).toHaveText(ONGLETS);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('recettes');
  await ouvert(page, 'Atelier');
  for (const nom of [...ONGLETS].reverse()) {
    await nav.getByRole('link', { name: nom }).click();
    await ouvert(page, nom);
  }

  const racine = page.locator('html');
  await expect(racine).toHaveCSS('color-scheme', 'dark');
  await page.getByRole('button', { name: 'Passer au thème clair' }).click();
  await expect(racine).toHaveCSS('color-scheme', 'light');
  await expect(page.getByRole('button', { name: 'Passer au thème sombre' })).toBeVisible();
  // Sans le module de la page : le thème retenu est posé avant le premier affichage.
  await page.route('**/app.js', (route) => route.abort());
  await page.reload();
  await expect(racine).toHaveCSS('color-scheme', 'light');
  await page.unroute('**/app.js');
  await page.reload();
  await page.getByRole('button', { name: 'Passer au thème sombre' }).click();
  await expect(racine).toHaveCSS('color-scheme', 'dark');
  await page.reload();
  await expect(page.getByRole('button', { name: 'Passer au thème clair' })).toBeVisible();
  await expect(racine).toHaveCSS('color-scheme', 'dark');

  ecrire('factory/plan.md', 'Produit: recettes\n');
  await page.goto(kabiri.adresse);
  await ouvert(page, 'Kanban');
});

test('REQ009 : la commande en cours montre le suivi du projet, et rien d’autre de la mémoire', async ({
  page,
}) => {
  await page.goto(`${kabiri.adresse}/#/en-cours`);
  await expect(
    page.getByText(
      "Aucune commande pour l'instant. Elle apparaîtra ici dès qu'un atelier, une construction ou un ticket démarre.",
    ),
  ).toBeVisible();

  ecrire('factory/suivis/suivi.json', SUIVI);
  ecrire('factory/suivis/tests.js', `testsRecus(${JSON.stringify(TESTS)});\n`);
  await expect(page.getByRole('heading', { name: 'Construction · recettes' })).toBeVisible();
  await expect(page.getByText('En attente de ta réponse')).toBeVisible();
  await expect(page.getByText('depuis 12 min · environ 1,90 $')).toBeVisible();
  await expect(
    page.getByRole('progressbar', { name: 'Progression de la commande' }),
  ).toHaveAttribute('aria-valuenow', '15');
  await expect(page.locator('.etapes [aria-current=step]')).toContainText('Validation de la stack');
  await expect(page.locator('.etapes li').first()).toContainText('9 min');
  await expect(page.getByRole('heading', { level: 2 })).toHaveText([
    'Étapes',
    'Informations',
    'Tâches',
    'Messages',
    'Durée des tests',
    'Coûts',
  ]);
  await expect(page.getByText('T-001 — Socle')).toBeVisible();
  await expect(page.getByText('Dernière suite verte : 1 min')).toBeVisible();
  await expect(page.getByRole('cell', { name: 'tests::lent' })).toBeVisible();
  await expect(page.getByRole('row', { name: /Total de la commande/ })).toContainText('1,90 $');

  // Un texte de session reste du texte ; le filtre garde le focus à travers les relectures.
  const messages = page.locator('.messages li');
  await expect(messages).toHaveText([/Machine lente/, /Spec <b>écrite<\/b>/]);
  const alertes = page.getByRole('button', { name: 'Alertes (1)' });
  await alertes.click();
  await expect(messages).toHaveText([/Machine lente/]);
  await expect(alertes).toHaveAttribute('aria-pressed', 'true');
  await expect(alertes).toBeFocused();

  for (const nom of ['acces', 'jeton', 'cle.pem', 'certificat.pem', 'port', '%2e%2e%2facces']) {
    const reponse = await page.request.get(`${kabiri.adresse}/donnees/${nom}`);
    expect(reponse.status(), nom).toBe(404);
  }
});

test('REQ011_AC1_AC2_AC3 : Kabiri arrêté puis relancé sur le même port', async ({ page }) => {
  const question = (id) => ({
    questions: [
      {
        id,
        ticket: 7,
        date: debut,
        outil: 'AskUserQuestion',
        entree: { questions: [{ question: 'Quelle base ?' }] },
      },
    ],
    tickets: [],
  });
  ecrire('factory/suivis/suivi.json', SUIVI);
  await page.goto(`${kabiri.adresse}/#/`);
  ecrire('factory/suivis/kanban.json', question('a'));
  const nouveau = page.getByRole('button', { name: 'Nouveau ticket' });
  const repondre = page.getByRole('button', { name: 'Répondre' });
  const arret = page.getByRole('status').filter({ hasText: 'Kabiri est arrêté.' });
  await expect(page.getByText('#7 te pose une question.')).toBeVisible();
  await expect(nouveau).toBeEnabled();
  await expect(repondre).toBeEnabled();
  await expect(page).toHaveTitle('⏸ recettes');
  await expect(arret).toHaveCount(0);
  await page.evaluate(() => {
    window.sansRechargement = true;
  });

  await kabiri.couper();
  await expect(arret).toHaveText(
    'Kabiri est arrêté. Dernier état connu, rien n’est modifiable. Relance kabiri dans le dossier du projet : la page repartira seule.',
  );
  await expect(page.getByText('Quelle base ?')).toBeVisible();
  await expect(nouveau).toHaveAttribute('disabled', '');
  await expect(repondre).toHaveAttribute('disabled', '');
  await page.getByRole('link', { name: 'Commande en cours' }).click();
  await ouvert(page, 'Commande en cours');
  await expect(page.getByRole('heading', { name: 'Construction · recettes' })).toBeVisible();
  await expect(arret).toBeVisible();
  await expect(repondre).toHaveAttribute('disabled', '');
  await page.getByRole('button', { name: 'Passer au thème clair' }).click();
  await expect(page.locator('html')).toHaveCSS('color-scheme', 'light');
  await page.getByRole('link', { name: 'Kanban' }).click();

  await kabiri.relancer();
  await expect(arret).toHaveCount(0);
  await expect(nouveau).toBeEnabled();
  // La page relit la mémoire : une question posée après la relance s'y ajoute.
  ecrire('factory/suivis/kanban.json', question('b'));
  await expect(repondre).toBeEnabled();
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});
