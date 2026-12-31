// La page : onglets, thème, arrêt de Kabiri et commande en cours (V-006).
import { expect, test } from '@playwright/test';
import { contenuKanban, lancerKabiri, verifierLogo, verifierPied, choisirTaux } from './aides.js';

const ONGLETS = [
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
];

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
  choisirTaux(kabiri);
  await kabiri.connecter(context);
});
test.afterEach(() => kabiri?.arreter());

const ecrire = (chemin, contenu) => kabiri.ecrire(chemin, contenu);

async function ouvert(page, nom) {
  const nav = page.getByRole('navigation', { name: 'Vues' });
  await expect(nav.getByRole('link', { name: nom, exact: true })).toHaveAttribute('aria-current', 'page');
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
      corrections: 2,
      relances: 1,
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

test('REQ009_AC1_AC5_AC7_AC10_AC19_AC20_AC21_AC27_AC29 REQ024_AC1_AC3_AC4_AC6 : dix onglets, ouverture selon le produit, thème retenu, version en pied', async ({
  page,
}) => {
  // Le thème sombre ne vient pas du réglage du système.
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto(kabiri.adresse);
  const nav = page.getByRole('navigation', { name: 'Vues' });
  await expect(nav.getByRole('link')).toHaveText(ONGLETS);
  await expect(nav.getByRole('link').nth(1)).toHaveAccessibleName('Discussion');
  await expect(nav.getByRole('link').nth(1)).toHaveAttribute('href', '#/discussion');
  await expect(nav.getByRole('link').nth(6)).toHaveAccessibleName('Analyse');
  await expect(nav.getByRole('link').nth(6)).toHaveAttribute('href', '#/analyse');
  await expect(nav.getByRole('link').nth(7)).toHaveAccessibleName('Développement');
  await expect(nav.getByRole('link').nth(7)).toHaveAttribute('href', '#/en-cours');
  await expect(nav.getByRole('link').nth(8)).toHaveAttribute('href', '#/tests');
  await expect(nav.getByRole('link').last()).toHaveAttribute('href', '#/configuration');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('recettes');
  await ouvert(page, 'Atelier');
  await expect(page.getByLabel('Ton idée')).toBeVisible();
  // Shift+Tab va au dernier élément qui prend le focus : il est dans le contenu, pas en pied.
  await page.keyboard.press('Shift+Tab');
  await expect(page.locator('main :focus')).toHaveCount(1);
  for (const largeur of [390, 1280]) {
    await page.setViewportSize({ width: largeur, height: 720 });
    for (const nom of [...ONGLETS].reverse()) {
      await nav.getByRole('link', { name: nom, exact: true }).click();
      await ouvert(page, nom);
      const pied = await verifierPied(page);
      // Le seul texte d'un pied placé après le contenu, sans lien ni bouton.
      await expect(page.locator('body > footer')).toHaveCount(1);
      await expect(pied.locator('*')).toHaveCount(0);
    }
  }
  // Les dix onglets entiers dans la fenêtre, sans défilement de côté.
  for (const largeur of [390, 768, 1280]) {
    await page.setViewportSize({ width: largeur, height: 720 });
    await expect(nav.getByRole('link')).toHaveCount(10);
    for (const onglet of await nav.getByRole('link').all()) {
      await expect(onglet).toBeInViewport({ ratio: 1 });
    }
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(largeur);
  }
  // Au téléphone : trois lignes, des onglets assez grands, qu'en ouvrir un ne déplace pas.
  await page.setViewportSize({ width: 390, height: 844 });
  let lignes;
  for (const nom of ONGLETS) {
    await nav.getByRole('link', { name: nom, exact: true }).click();
    await ouvert(page, nom);
    const places = await nav.getByRole('link').evaluateAll((liens) =>
      liens.map((a) => {
        const { y, width, height } = a.getBoundingClientRect();
        return { y, width, height };
      }),
    );
    expect(new Set(places.map((p) => p.y)).size, nom).toBe(3);
    expect(Math.min(...places.map((p) => p.height)), nom).toBeGreaterThanOrEqual(36);
    expect(Math.min(...places.map((p) => p.width)), nom).toBeGreaterThanOrEqual(44);
    lignes ??= places.map((p) => p.y);
    expect(places.map((p) => p.y), nom).toEqual(lignes);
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

const NOM_LONG = 'gestion-des-recettes-de-famille-et-des-listes-de-courses-partagees';

test('REQ023_AC1_AC4_AC5_AC6_AC7_AC8_AC10 REQ034_AC7 : le logo de l’en-tête, à côté de « Kabiri » et du nom du projet', async ({
  page,
}) => {
  await page.goto(kabiri.adresse);
  const { logo, produit, titre } = await verifierLogo(page, 'recettes');

  // Tab passe tout droit au premier onglet.
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: 'Atelier' })).toBeFocused();

  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  await page.getByRole('button', { name: 'Passer au thème clair' }).click();
  await expect(logo).toHaveCSS('fill', 'rgb(10, 102, 204)');
  await page.getByRole('button', { name: 'Passer au thème sombre' }).click();
  await expect(logo).toHaveCSS('fill', 'rgb(92, 200, 255)');
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);

  // Le même bloc dans tous les onglets.
  const onglets = page.getByRole('navigation', { name: 'Vues' }).getByRole('link');
  for (const onglet of await onglets.all()) {
    await onglet.click();
    await expect(onglet).toHaveAttribute('aria-current', 'page');
    await expect(produit).toHaveText('Kabiri');
    await expect(titre.first()).toHaveText('recettes');
  }
  await page.getByRole('link', { name: 'Kanban', exact: true }).click();

  await page.setViewportSize({ width: 390, height: 844 });
  await page.route('**/donnees/projet.json', async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...(await response.json()), nom: NOM_LONG } });
  });
  await page.reload();
  await expect(titre).toHaveText(NOM_LONG);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  const etroit = await logo.boundingBox();
  expect([etroit.width, etroit.height]).toEqual([32, 32]);
  // « Kabiri » entier, sur une seule ligne.
  expect(
    await produit.evaluate((p) => {
      const texte = document.createRange();
      texte.selectNodeContents(p);
      return [texte.getClientRects().length, p.scrollWidth <= p.clientWidth];
    }),
  ).toEqual([1, true]);
  // Les lignes du nom : plusieurs, à droite du logo, aucune sous « ? » ni sous le thème.
  const lignes = await titre.evaluate((h1) => {
    const texte = document.createRange();
    texte.selectNodeContents(h1);
    return [...texte.getClientRects()].map((r) => r.toJSON());
  });
  expect(lignes.length).toBeGreaterThan(1);
  const theme = await page.getByRole('button', { name: 'Passer au thème clair' }).boundingBox();
  const aide = await page.getByRole('button', { name: "Ouvrir l'aide" }).boundingBox();
  expect(aide.x + aide.width).toBeLessThanOrEqual(theme.x);
  // Le logo et le bouton restent à la hauteur des deux premières lignes.
  const haut = await produit.boundingBox();
  expect(etroit.y - haut.y).toBe(8);
  expect(theme.y - haut.y).toBe(4);
  for (const ligne of lignes) {
    expect(ligne.left).toBeGreaterThanOrEqual(etroit.x + etroit.width);
    expect(ligne.right <= aide.x || ligne.top >= aide.y + aide.height).toBe(true);
  }
  // La page peut relire le projet à tout moment : finir la relecture en cours avant d'arrêter Kabiri.
  await page.unrouteAll({ behavior: 'wait' });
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
  await expect(page.getByText('depuis 12 min · environ 1,71 € · 7 k tokens')).toBeVisible();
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
    'Coûts',
  ]);
  await expect(page.getByText('T-001 — Socle')).toBeVisible();
  await expect(page.locator('.compteurs-tache .attention')).toHaveText([
    'Corrections : 2/2',
    'Relances : 1/1',
  ]);
  // Les durées des tests ont leur propre onglet (REQ-035).
  await expect(page.getByText('Dernière suite verte')).toHaveCount(0);
  await expect(page.getByRole('cell', { name: 'tests::lent' })).toHaveCount(0);
  await expect(page.getByRole('row', { name: /Total de la commande/ })).toContainText('1,71 €');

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

// Le kanban avec une seule question, posée pour le ticket 7.
const question = (id) =>
  contenuKanban(
    [],
    [
      {
        id,
        ticket: 7,
        date: debut,
        outil: 'AskUserQuestion',
        entree: { questions: [{ question: 'Quelle base ?' }] },
      },
    ],
  );

test('REQ032_AC1_AC2 : chaque changement paraît en moins de 2 secondes, et rien n’est redemandé entre deux', async ({
  page,
}) => {
  ecrire('factory/plan.md', 'Produit: recettes\n');
  await page.clock.install();
  let demandes = [];
  let derniere = Date.now();
  page.on('request', (demande) => {
    const { pathname } = new URL(demande.url());
    if (!pathname.startsWith('/donnees/')) return;
    demandes.push(pathname);
    derniere = Date.now();
  });
  await page.goto(`${kabiri.adresse}/#/`);
  await expect(page.getByRole('button', { name: 'Nouveau ticket' })).toBeVisible();
  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  const vite = { timeout: 2000 };

  // Un ticket ajouté par une session, puis une question.
  kabiri.kanban(['soumettre', 'prêt'], 'Copier la liste');
  await expect(page.getByRole('region', { name: 'Prêt', exact: true })).toContainText(
    'Copier la liste',
    vite,
  );
  ecrire('factory/suivis/kanban.json', question('a'));
  await expect(page.getByText('#7 te pose une question.')).toBeVisible(vite);
  // L'avancement, le budget et un rapport, écrits comme par un script. Le budget, que Kabiri lit
  // chez Claude, est donné à la page à sa place.
  const limites = [{ nom: 'Session', reste: 41 }];
  await page.route('**/donnees/budget.json', (route) =>
    route.fulfill({ json: { etat: 'lu', limites } }),
  );
  ecrire('factory/suivis/suivi.json', SUIVI);
  await expect(page.getByRole('list', { name: 'Budget Claude restant' })).toContainText('41', vite);
  await page.getByRole('link', { name: 'Développement', exact: true }).click();
  await expect(page.getByRole('progressbar', { name: 'Progression de la commande' })).toHaveAttribute(
    'aria-valuenow',
    '15',
    vite,
  );
  ecrire('factory/suivis/suivi.json', { ...SUIVI, progression: 60 });
  await expect(page.getByRole('progressbar', { name: 'Progression de la commande' })).toHaveAttribute(
    'aria-valuenow',
    '60',
    vite,
  );
  await page.getByRole('link', { name: 'Revues' }).click();
  ecrire('reviews/2026-12-12-securite.md', '# Revue de sécurité\n\nDate: 2026-12-12\n');
  await expect(page.getByRole('heading', { name: 'Revue de sécurité' })).toBeVisible(vite);
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);

  // Tout est lu : la page, calme, ne demande plus rien.
  await expect.poll(() => Date.now() - derniere).toBeGreaterThan(500);
  demandes = [];
  await page.clock.runFor(5000);
  await page.evaluate(() => fetch('/logo.svg'));
  expect(demandes).toEqual([]);
});

test('REQ011_AC1_AC2_AC3 REQ032_AC3 : Kabiri arrêté puis relancé sur le même port', async ({ page }) => {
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
    "Kabiri est arrêté. Dernier état connu, rien n'est modifiable. Relance kabiri dans le dossier du projet : la page repartira seule.",
  );
  await expect(page.getByText('Quelle base ?')).toBeVisible();
  await expect(nouveau).toHaveAttribute('disabled', '');
  await expect(repondre).toHaveAttribute('disabled', '');
  await page.getByRole('link', { name: 'Développement', exact: true }).click();
  await ouvert(page, 'Développement');
  await expect(page.getByRole('heading', { name: 'Construction · recettes' })).toBeVisible();
  await expect(arret).toBeVisible();
  await expect(repondre).toHaveAttribute('disabled', '');
  await page.getByRole('button', { name: 'Passer au thème clair' }).click();
  await expect(page.locator('html')).toHaveCSS('color-scheme', 'light');
  await page.getByRole('link', { name: 'Kanban' }).click();

  // Changé pendant la coupure : la page reconnectée le montre.
  ecrire('factory/suivis/suivi.json', { ...SUIVI, progression: 60 });
  await kabiri.relancer();
  await expect(arret).toHaveCount(0);
  await expect(nouveau).toBeEnabled();
  await page.getByRole('link', { name: 'Développement', exact: true }).click();
  await expect(
    page.getByRole('progressbar', { name: 'Progression de la commande' }),
  ).toHaveAttribute('aria-valuenow', '60');
  await page.getByRole('link', { name: 'Kanban' }).click();
  // La page relit la mémoire : une question posée après la relance s'y ajoute.
  ecrire('factory/suivis/kanban.json', question('b'));
  await expect(repondre).toBeEnabled();
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});
