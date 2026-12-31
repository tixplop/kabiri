// Les vues Revues, Statistiques, Versions, Développement et Durée des tests, comparées à la page de
// simple-factory 0.38.0 (e2e/reference/projet.html) avec la même mémoire.
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import {
  choisirTaux,
  commande,
  contenuKanban,
  debordement,
  historique,
  lancerKabiri,
  ticket,
} from './aides.js';

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
});
test.afterEach(() => kabiri?.arreter());

const suivis = () => join(kabiri.dossier, '.kabiri/factory/suivis');
const tickets = () => JSON.parse(readFileSync(join(suivis(), 'kanban.json'), 'utf8')).tickets;

const REVUE = `# Revue — Code non livré (v0.2.0-3-gabc1234)

Date : 2026-12-18 · Commit : abc1234
Périmètre : v0.2.0..HEAD
Verdict : livrable avec réserves

## Synthèse

Le code est **clair**. Voir \`src/recherche.rs\`.

## Constats

### Majeure

| ID | Élément | Problème | Risque | Preuve |
| --- | --- | --- | --- | --- |
| C-001 | Performance | La recherche relit tout. Elle ralentit. | Page lente. | \`a.rs:42\` |
| C-002 | Stockage | Le cache grossit sans fin | Disque plein. | b.rs |

### Mineure

| ID | Élément | Problème |
| --- | --- | --- |
| C-003 | Textes | Le message <b>aucun résultat</b> ne propose rien |

### Info

| ID | Élément | Problème |
| --- | --- | --- |
| C-004 | Style | Un nom peu clair |

## Solutions

| ID | Solution | Effort |
| --- | --- | --- |
| C-001 | Garder une liste en mémoire. | S |

## Limites

- Les maquettes ne sont pas relues.
`;
const AUDIT = `# Revue de sécurité — Projet (v0.2.0)

Date : 2026-12-12 · Commit : def5678
Périmètre : dépôt entier
Verdict : livrable, analyse incomplète

## Synthèse

Rien de grave.

## Constats
`;
const NOTES = `# Notes de la revue

Un **texte** libre.

1. premier
2. second

| a | b |
| --- | --- |
| 1 | 2 |
`;

const agent = (nom, usd, appels = 3) => ({
  agent: nom,
  modele: 'claude-opus-5-6',
  appels,
  entree: 1000,
  cache_ecriture: 2000,
  cache_lecture: 3_000_000,
  sortie: 500,
  usd,
  sans_tarif: 0,
});
const tache = (id, titre, corrections, usd) => ({
  id,
  titre,
  statut: 'fait',
  debut: '2026-12-08T10:00:00Z',
  fin: '2026-12-08T10:20:00Z',
  actif: 1200,
  corrections,
  commit: 'abc1234',
  agents: [agent('developer', usd)],
  phases: [
    { phase: 'développement', usd: usd / 2, duree: 600 },
    { phase: 'relecture', usd: usd / 4, duree: 300 },
    { phase: 'correction', usd: usd / 4, duree: 300 },
  ],
});
const COMMANDES = [
  commande('08', 'build', {
    actif: 12720,
    agents: [agent('developer', 12), agent('reviewer', 6.4)],
    etapes: [
      { id: 'specifier', usd: 4, actif: 600 },
      { id: 'boucle', usd: 12, actif: 9000 },
    ],
    taches: [tache('T-001', 'Socle', 1, 6), tache('T-002', 'Liste', 0, 4)],
  }),
  commande('09', 'release', { version: 'v0.1.0', actif: 300, agents: [agent('developer', 0.4)] }),
  commande('10', 'improve', {
    arguments: 'Noter une recette',
    agents: [agent('developer', 2.11)],
    taches: [tache('T-003', 'Note', 0, 1)],
  }),
  commande('11', 'review', { actif: 600, agents: [agent('release-reviewer', 1.5)] }),
  commande('12', 'improve', { arguments: 'Trier les ingrédients', statut: 'arrêté' }),
  commande('13', 'release', { version: 'v0.2.0', actif: 300 }),
  commande('20', 'improve', {
    arguments: 'Trier par durée',
    agents: [agent('developer', 2.29)],
    taches: [tache('T-004', 'Tri', 1, 1.2)],
  }),
];
const TICKETS = [
  ticket(1, 'Exporter en PDF', 'à-trier'),
  ticket(2, 'Accélérer la recherche', 'à-trier', {
    constat: { rapport: 'revue.md', id: 'C-002', severite: 'majeure', bloquant: false },
  }),
  ticket(3, 'Partager', 'prêt'),
  ticket(4, null, 'prêt', { type: 'livraison', texte: '' }),
  ticket(5, 'Trier par durée', 'fait', {
    commande: COMMANDES[6].debut,
    pret: '2026-12-20T09:00:00Z',
    pris: '2026-12-20T09:30:00Z',
    fini: COMMANDES[6].fin,
  }),
  ticket(6, null, 'fait', {
    type: 'revue',
    texte: '',
    perimetre: 'non-livré',
    rapport: 'revue.md',
    commande: COMMANDES[3].debut,
    fini: '2026-12-18T10:00:00Z',
  }),
];

const debut = new Date(Date.now() - 12 * 60_000 - 5000).toISOString();
const cout = (usd) => ({
  appels: 4,
  entree: 1000,
  cache_ecriture: 2000,
  cache_lecture: 3000,
  sortie: 500,
  usd,
  sans_tarif: 0,
});
const tacheSuivie = (id, titre, statut, autres) => ({
  id,
  titre,
  statut,
  phase: null,
  progression: 0,
  corrections: 0,
  relances: 0,
  detail: '',
  debut: null,
  fin: null,
  ...autres,
});
const SUIVI = {
  commande: 'build',
  arguments: 'des recettes',
  statut: 'en-cours',
  debut,
  mise_a_jour: debut,
  fin: null,
  progression: 15,
  etape_courante: 'boucle',
  activite: null,
  tarifs: '2026-12-01',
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
      debut: '2026-12-01T10:00:00Z',
      fin: '2026-12-01T10:09:00Z',
      cout: cout(1.5),
    },
    {
      id: 'boucle',
      titre: 'Réalisation des tâches',
      statut: 'en-cours',
      detail: '',
      total: 3,
      faits: 1,
      debut,
      fin: null,
    },
  ],
  taches: [
    tacheSuivie('T-001', 'Socle', 'fait', {
      debut: '2026-12-01T10:00:00Z',
      fin: '2026-12-01T10:12:00Z',
      corrections: 1,
      cout: cout(0.3),
    }),
    tacheSuivie('T-002', 'Liste', 'en-cours', {
      phase: 'relecture',
      progression: 80,
      corrections: 2,
      relances: 1,
      detail: 'reviewer',
      debut,
    }),
    tacheSuivie('T-003', 'Fiche', 'à-faire'),
  ],
  modeles: [{ modele: 'claude-opus-5-6', cout: cout(1.9) }],
  messages: [
    { date: debut, niveau: 'info', etape: 'boucle', source: 'orchestrateur', texte: 'Spec <b>' },
    { date: debut, niveau: 'alerte', etape: 'boucle', source: 'suite', texte: 'Machine lente' },
  ],
};
const TESTS = {
  suites: [
    { date: '2026-12-01T10:00:00Z', commit: 'a', duree: 50, corrigee: 50, tests: 9, facteur: 1 },
    { date: debut, commit: 'b', duree: 65, corrigee: 65, tests: 12, facteur: 1.2 },
  ],
  hausses: [{ nom: 'tests::lent', avant: 1000, apres: 2000, pct: 100, mesures: 3 }],
  lents: [{ nom: 'tests::long ; bis', duree: 4000 }],
};

function memoire() {
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('reviews/revue.md', REVUE);
  kabiri.ecrire('reviews/audit.md', AUDIT);
  kabiri.ecrire('reviews/notes.md', NOTES);
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban(TICKETS));
  kabiri.ecrire('factory/suivis/historique.js', historique(COMMANDES));
  kabiri.ecrire('factory/suivis/suivi.json', SUIVI);
  kabiri.ecrire('factory/suivis/tests.js', `testsRecus(${JSON.stringify(TESTS)});\n`);
}

// La page de simple-factory, servie avec la mémoire du même projet. Dans sa propre fenêtre : le
// rendu d'un onglet en arrière-plan est ralenti, et chaque geste y attend près d'une seconde.
async function ouvrirReference(browser) {
  const page = await browser.newPage();
  const fichier = fileURLToPath(new URL('./reference/projet.html', import.meta.url));
  await page.route('http://reference.test/**', (route) => {
    const chemin = new URL(route.request().url()).pathname;
    if (chemin === '/') return route.fulfill({ path: fichier, contentType: 'text/html' });
    const suivi = join(suivis(), chemin.replace('/project/factory/suivis/', ''));
    return existsSync(suivi)
      ? route.fulfill({ body: readFileSync(suivi, 'utf8') })
      : route.fulfill({ status: 404, body: '' });
  });
  await page.goto('http://reference.test/');
  return page;
}

// La référence ne lit le kanban qu'à son ouverture et sur sa vue, et ne redessine pas ses
// statistiques à son arrivée : elle est rechargée sur le kanban, et il est attendu.
async function recharger(reference) {
  await reference.goto('http://reference.test/#/');
  await reference.reload();
  await expect(reference.locator('.col-k .ticket', { hasText: 'Lire le rapport' })).toBeVisible();
}

// Les écarts voulus avec simple-factory dans les textes comparés (design.md : textes remplacés,
// durées). Dans la commande en cours, les maquettes (V-006) en ajoutent, hors comparaison : pas de
// pourcentage ni de coût par étape, pas de ligne « Durée » (elle est en tête), la date de la
// dernière mise à jour au lieu de « il y a … ».
const REMPLACEMENTS = [
  [/project\/(reviews|factory)/g, '.kabiri/$1'],
  [
    /\/factory:kanban traite «\s*Prêt\s*» [\s\S]*? en pause\./g,
    "Un ticket mis dans « Prêt » démarre seul. Pendant un développement, les demandes suivantes sont analysées, puis démarrent dès que possible. Un développement qui échoue met en pause.",
  ],
  [/(\d+)\s*min \d\d s/g, '$1 min'],
  [
    /Coche les tests à optimiser : la commande à coller dans Claude Code s'affichera ici\./g,
    'Créer le ticket Coche un ou plusieurs tests : ils iront dans un même ticket.',
  ],
  [/≈/g, 'environ'],
  // La référence est en dollars : au taux de 1, seuls la phrase des statistiques et le titre du
  // graphique diffèrent, et l'unité est normalisée (`texteDe`).
  [
    /au tarif public de l'API, rien n'est facturé à l'appel avec un abonnement\./g,
    "au tarif public de l'API, convertis en euros au taux de 1,00 $ pour 1 dollar (31 décembre 2026). Avec un abonnement, rien n'est facturé à l'appel. Tokens : la lecture du cache en fait la plus grande part, mais coûte peu.",
  ],
  [/en dollars/g, 'en euros'],
];
const remplace = (texte) =>
  REMPLACEMENTS.reduce((t, [avant, apres]) => t.replace(avant, apres), texte);
// Sans les blancs : la mise en page diffère, pas les contenus.
const serre = (texte) => texte.replace(/\s+/g, '');

const enDollars = (texte) => texte.replaceAll('€', '$');
const texteDe = async (locator) => enDollars(serre((await locator.allInnerTexts()).join(' ')));
// La référence n'a pas les tokens à côté des coûts (REQ-107).
const sansTokens = (texte) =>
  texte.replace(/[\d,]+[kM]?tokens·/g, '').replace(/·[\d,]+[kM]?tokens/g, '');
// La vue de la référence sans son en-tête, propre à chaque page.
const vueReference = (reference) =>
  reference.evaluate(() => {
    const vue = document.querySelector('#m').cloneNode(true);
    vue.querySelector('.haut')?.remove();
    document.body.append(vue);
    const texte = vue.innerText;
    const dessins = [...vue.querySelectorAll('svg')].map((s) => s.textContent);
    vue.remove();
    return { texte, dessins };
  });

// Les deux côtés sont relus à chaque essai : les durées en cours avancent.
const pareil = (lu, attendu, message) =>
  expect(async () => expect(await lu(), message).toEqual(await attendu())).toPass();
// La vue de Kabiri sans ce que la référence n'a pas : la liste « Coût en » (REQ-108), les colonnes
// de tokens et, à côté des coûts, leurs tokens (REQ-107).
async function lireVue(page) {
  const texte = await page.evaluate(() => {
    const vue = document.querySelector('.contenu').cloneNode(true);
    vue.querySelector('[data-cle="filtre-en"]')?.closest('.filtres > *').remove();
    for (const table of vue.querySelectorAll('table')) {
      const rangees = [...table.rows].map((rangee) => {
        let colonne = 0;
        return [...rangee.cells].map((cellule) => {
          const lue = { cellule, colonne };
          colonne += cellule.colSpan;
          return lue;
        });
      });
      const tokens = rangees[0].find((c) => c.cellule.textContent.startsWith('Tokens'))?.colonne;
      for (const c of rangees.flat()) if (c.colonne === tokens) c.cellule.remove();
    }
    document.body.append(vue);
    const lu = vue.innerText;
    vue.remove();
    return lu;
  });
  return sansTokens(enDollars(serre(texte)));
}
const memesTextes = (page, reference) =>
  pareil(
    () => lireVue(page),
    async () => (await lue(reference)).texte,
  );

async function memeVue(page, reference, adresse) {
  await reference.goto(`http://reference.test/#/${adresse}`);
  await page.goto(`${kabiri.adresse}/#/${adresse}`);
  await pareil(
    async () => ({
      texte: await lireVue(page),
      dessins: (await page.locator('.contenu svg').allTextContents()).map(serre),
    }),
    () => lue(reference),
    `vue ${adresse}`,
  );
  await sansCommande(page);
}
async function lue(reference) {
  const { texte, dessins } = await vueReference(reference);
  return { texte: serre(remplace(texte)), dessins: dessins.map(serre) };
}

// Aucun texte de la page ne renvoie à une commande de la factory ni à Claude Code, et aucun ne
// montre de dollars.
async function sansCommande(page) {
  const texte = await page.evaluate(() =>
    [
      document.body.textContent,
      ...[...document.querySelectorAll('[placeholder], [title], [aria-label]')].map(
        (e) => `${e.placeholder ?? ''} ${e.title} ${e.ariaLabel ?? ''}`,
      ),
    ].join(' '),
  );
  expect(texte).not.toContain('/factory:');
  expect(texte).not.toMatch(/dans\s+Claude\s+Code/);
  expect(texte).not.toContain('$');
  // « dollar » ne sert qu'à dire le taux.
  expect(texte.replace(/pour\s1\sdollar/g, '')).not.toMatch(/dollar/i);
}

// Le kanban : chiffres, colonnes et cartes ; l'ordre des détails d'une carte suit la maquette.
const lireKanban = (page) =>
  page.evaluate(() => {
    // L'unité est normalisée avant le tri : la référence est en dollars.
    const lire = (texte) =>
      texte
        .replace(/\s+/g, '')
        .replaceAll('€', '$')
        // Comme `sansTokens`, hors d'atteinte dans la page.
        .replace(/[\d,]+[kM]?tokens·/g, '')
        .replace(/·[\d,]+[kM]?tokens/g, '');
    const fragments = (e) => {
      const marcheur = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
      const lus = [];
      while (marcheur.nextNode()) lus.push(lire(marcheur.currentNode.textContent));
      return lus.filter(Boolean).sort().join('|');
    };
    return {
      chiffres: lire(document.querySelector('.chiffres')?.innerText ?? ''),
      colonnes: [...document.querySelectorAll('.col-k')].map((c) => ({
        titre: lire([c.querySelector('h2'), c.querySelector('p')].map((e) => e.textContent).join('')),
        cartes: [...c.querySelectorAll('.ticket')].map(fragments),
      })),
    };
  });

// Les blocs de simple-factory dans la commande en cours, chacun sous son titre.
const blocReference = (reference, titre) =>
  reference.evaluate((nom) => {
    const h2 = [...document.querySelectorAll('#direct h2')].find((e) => e.textContent === nom);
    const textes = [];
    for (let e = h2; e && (e === h2 || e.tagName !== 'H2'); e = e.nextElementSibling) {
      textes.push(e.innerText);
    }
    return textes.join(' ');
  }, titre);

test('REQ009_AC2_AC8 REQ101_AC8 REQ106_AC1_AC7 : avec la même mémoire, les mêmes contenus que simple-factory 0.38.0, en euros', async ({
  page,
  browser,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  memoire();
  choisirTaux(kabiri, 1);
  // Kabiri d'abord : il écrit revues.json à la lecture, pour les deux pages.
  await page.goto(`${kabiri.adresse}/#/revues`);
  await expect(page.getByRole('link', { name: /Revue Code non livré|Code non livré/ })).toBeVisible();
  const reference = await ouvrirReference(browser);
  await reference.setViewportSize({ width: 1280, height: 900 });

  await test.step('Kanban', async () => {
    await page.goto(`${kabiri.adresse}/#/`);
    await expect(reference.locator('.col-k')).toHaveCount(5);
    await expect(reference.locator('.col-k .ticket', { hasText: 'Lire le rapport' })).toBeVisible();
    await pareil(
      () => lireKanban(page),
      // La colonne renommée et « Analyse » (AC-009-22) : les seuls écarts voulus entre les deux
      // kanbans, avec le prévu qui nomme cette colonne.
      async () => {
        const lu = await lireKanban(reference);
        const colonnes = lu.colonnes.map((c) => ({
          ...c,
          titre: c.titre.replace(/^Encours/, 'Développement'),
        }));
        colonnes.splice(2, 0, { titre: 'Analyse0Rienàanalyser.', cartes: [] });
        const chiffres = lu.chiffres.replace('avectout«Prêt»', 'avec«Analyse»et«Prêt»');
        return { chiffres, colonnes };
      },
    );
    const regle = reference.locator('.outils .petit');
    expect(serre(remplace(await regle.innerText()))).toBe(
      await texteDe(page.locator('.outils .petit')),
    );
    await expect(page.locator('.chiffres')).toContainText('€');
    await expect(page.locator('.chiffres')).toContainText('M tokens');
    await sansCommande(page);
  });

  await test.step('Revues', async () => {
    for (const adresse of ['revues', 'revues/revue.md', 'revues/audit.md', 'revues/notes.md']) {
      await memeVue(page, reference, adresse);
    }
    await memeVue(page, reference, 'revues/absent.md');
    await page.goto(`${kabiri.adresse}/#/revues/revue.md`);
    await expect(page.locator('.contenu .petit', { hasText: '€' })).toHaveText(
      /10 min · 1,50\s€\s· 3,0\sM\stokens$/,
    );
  });

  await test.step('Statistiques et détails', async () => {
    await memeVue(page, reference, 'statistiques');
    for (const nom of ['Période', 'Commandes', 'Une barre par']) {
      await expect(page.getByRole('combobox', { name: nom })).toBeVisible();
    }
    for (const [nom, valeur] of [
      ['Commandes', 'Toutes'],
      ['Une barre par', 'semaine'],
      ['Période', '14 derniers jours'],
    ]) {
      await page.getByRole('combobox', { name: nom }).selectOption({ label: valeur });
      await reference.getByRole('combobox', { name: nom }).selectOption({ label: valeur });
      await memesTextes(page, reference);
    }
    await reference.getByRole('button', { name: 'Coût' }).click();
    await page.getByRole('button', { name: 'Coût' }).click();
    await expect(page.getByRole('columnheader', { name: 'Coût ↓' }).first()).toHaveAttribute(
      'aria-sort',
      'descending',
    );
    await memesTextes(page, reference);

    // La recherche garde son texte et le focus pendant que l'historique grandit.
    const recherche = page.getByRole('searchbox', { name: 'Chercher une demande' });
    await recherche.pressSequentially('tri');
    await reference.getByRole('searchbox').fill('tri');
    await memesTextes(page, reference);
    kabiri.ecrire(
      'factory/suivis/historique.js',
      historique([...COMMANDES, commande('21', 'improve', { arguments: 'Trier encore' })]),
    );
    await expect(page.getByRole('link', { name: 'Trier encore' })).toBeVisible();
    await expect(recherche).toBeFocused();
    await expect(recherche).toHaveValue('tri');
    kabiri.ecrire('factory/suivis/historique.js', historique(COMMANDES));

    const [construction, , , , arretee] = COMMANDES;
    for (const adresse of [
      `d/${construction.debut}`,
      `d/${arretee.debut}`,
      `d/${construction.debut}/T-001`,
      `d/${construction.debut}/T-009`,
      'd/2000-01-01T00:00:00Z',
    ]) {
      await memeVue(page, reference, adresse);
    }

    // Les filtres reviennent à leur choix de départ.
    await page.reload();
    await recharger(reference);
    await memeVue(page, reference, 'statistiques');
    const barre = (p) => p.locator('g.col').first();
    const bulles = () =>
      pareil(
        async () => sansTokens(await texteDe(page.locator('#bulle'))),
        () => texteDe(reference.locator('#bulle')),
      );
    for (const montrer of ['focus', 'hover']) {
      await barre(page)[montrer]();
      await barre(reference)[montrer]();
      await expect(page.locator('#bulle')).toBeVisible();
      await bulles();
      await barre(page).blur();
      await page.mouse.move(0, 0);
      await expect(page.locator('#bulle')).toBeHidden();
    }
    await barre(page).focus();
    await barre(page).press('Enter');
    await expect(page).toHaveURL(`${kabiri.adresse}/#/d/${construction.debut}`);
    await expect(page.locator('#bulle')).toBeHidden();

    // Un détail s'ouvre en haut ; au retour, la liste retrouve sa place.
    await page.goBack();
    const hauteur = () => page.evaluate(() => Math.round(window.scrollY));
    await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
    const bas = await hauteur();
    expect(bas).toBeGreaterThan(0);
    await page.getByRole('link', { name: 'Construction', exact: true }).click();
    await expect.poll(hauteur).toBe(0);
    await page.goBack();
    await expect.poll(hauteur).toBe(bas);

    // À partir de douze demandes : la médiane des dix dernières, en courbe.
    const jours = Array.from({ length: 12 }, (_, i) => String(i + 10));
    kabiri.ecrire(
      'factory/suivis/historique.js',
      historique(
        jours.map((jour, i) =>
          commande(jour, 'improve', {
            arguments: `Demande ${jour}`,
            actif: 600 * (i + 1),
            agents: [agent('developer', i + 1)],
          }),
        ),
      ),
    );
    await recharger(reference);
    await memeVue(page, reference, 'statistiques');
    await expect(page.getByText('médiane des 10 dernières')).toBeVisible();
    const courbes = (p) =>
      p.locator('path[stroke]').evaluateAll((traits) => traits.map((t) => t.getAttribute('d')));
    await expect(page.locator('.contenu path[stroke]')).toHaveCount(4);
    await pareil(
      () => courbes(page.locator('.contenu')),
      () => courbes(reference.locator('#m')),
    );
    kabiri.ecrire('factory/suivis/historique.js', historique(COMMANDES));
    await recharger(reference);
  });

  await test.step('Versions', async () => {
    await memeVue(page, reference, 'versions');
    await expect(page.locator('.contenu td', { hasText: '€' }).first()).toBeVisible();
    await expect(page.getByRole('heading', { level: 2 })).toHaveText([
      'Par version de la factory',
      'Par modèles',
    ]);
  });

  await test.step('Développement', async () => {
    await reference.goto('http://reference.test/#/en-cours');
    await page.goto(`${kabiri.adresse}/#/en-cours`);
    // La référence n'a pas non plus la colonne du total des tokens sur un écran large.
    await page.addStyleTag({ content: '#direct table.couts .court { display: none; }' });
    const sections = page.locator('.contenu > section');
    for (const nom of ['Tâches', 'Messages', 'Coûts']) {
      const titre = page.getByRole('heading', { level: 2, name: nom, exact: true });
      await expect(reference.locator('#direct h2', { hasText: nom }).first()).toBeVisible();
      await pareil(
        async () => sansTokens(await texteDe(sections.filter({ has: titre }))),
        async () => sansTokens(serre(remplace(await blocReference(reference, nom)))),
        nom,
      );
    }
    for (const selecteur of ['.etape .titre', '.etape .detail:not(:empty)', '.args']) {
      expect(await texteDe(page.locator(selecteur))).toBe(
        await texteDe(reference.locator(`#direct ${selecteur}`)),
      );
    }
    for (const nom of ['Début', 'Messages', 'Coût estimé à ce jour', 'Projection à la fin']) {
      const valeur = (p) => p.locator('.infos div', { hasText: nom }).locator('dd');
      expect(sansTokens(await texteDe(valeur(page)))).toBe(
        sansTokens(serre(remplace(await valeur(reference).innerText()))),
      );
    }
    await expect(page.locator('.contenu .couts')).toContainText('€');
    // Sans deux tickets en développement, aucun choix.
    await expect(page.getByRole('navigation', { name: 'Tickets en développement' })).toHaveCount(0);
    await sansCommande(page);
  });

  await test.step('Durée des tests', async () => {
    await page.goto(`${kabiri.adresse}/#/tests`);
    await pareil(
      () => texteDe(page.locator('.contenu > section')),
      async () => serre(remplace(await blocReference(reference, 'Durée des tests'))),
    );
    await sansCommande(page);
  });
});

test('REQ109_AC6_AC10_AC17 REQ106_AC5 : un taux changé met à jour les pages ouvertes, panneau et saisie compris', async ({
  page,
  context,
}) => {
  const demande = commande('08', 'improve', {
    arguments: 'Noter une recette',
    version: 'v0.1.0',
    agents: [{ ...agent('developer', 10), sans_tarif: 1 }],
  });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/historique.js', historique([demande]));
  choisirTaux(kabiri);
  await page.goto(`${kabiri.adresse}/#/statistiques`);
  const note = page.locator('.contenu p.note');
  await expect(note).toContainText(
    'convertis en euros au taux de 0,90 € pour 1 dollar (31 décembre 2026)',
  );
  const estime = page.locator('.chiffres dd').first();
  await expect(estime).toContainText('9,00 € +');
  // Une seconde page reste ouverte sur un bilan, dans son panneau.
  const bilan = await context.newPage();
  await bilan.goto(`${kabiri.adresse}/#/`);
  const livree = bilan.locator('.col-k .ticket', { hasText: 'v0.1.0' });
  await expect(livree).toContainText('1 demande · 9,00 € +');
  await livree.click();
  const panneau = bilan.getByRole('dialog');
  await expect(panneau.locator('.chiffres dd').nth(1)).toHaveText(
    '9,00 € +3,0 M tokens · hors livraison',
  );
  await expect(panneau.locator('li')).toContainText('9,00 € +');

  choisirTaux(kabiri, 0.5);
  await expect(note).toContainText('au taux de 0,50 € pour 1 dollar (31 décembre 2026)');
  await expect(estime).toContainText('5,00 € +');
  await expect(panneau.locator('.chiffres dd').nth(1)).toHaveText(
    '5,00 € +3,0 M tokens · hors livraison',
  );
  await expect(panneau.locator('li')).toContainText('5,00 € +');
  await bilan.close();

  // Un panneau avec une saisie : seuls les textes de coût changent.
  await page.goto(`${kabiri.adresse}/#/`);
  await page.getByRole('button', { name: 'Nouveau ticket' }).click();
  const nouveau = page.getByRole('dialog');
  const aide = nouveau.locator('.aide', { hasText: 'Une demande coûte en général' });
  await expect(aide).toContainText('en général 5,00 € et');
  const champ = nouveau.getByLabel('Que veux-tu ?');
  await champ.fill('Ajouter une photo');
  await champ.evaluate((saisie) => saisie.setSelectionRange(3, 3));
  await page.setViewportSize({ width: 1280, height: 300 });
  const defilement = () => nouveau.evaluate((e) => e.scrollTop);
  await nouveau.evaluate((e) => e.scrollTo(0, 40));
  expect(await defilement()).toBe(40);
  choisirTaux(kabiri, 0.8);
  await expect(aide).toContainText('en général 8,00 € et');
  await expect(champ).toHaveValue('Ajouter une photo');
  await expect(champ).toBeFocused();
  expect(await champ.evaluate((saisie) => saisie.selectionStart)).toBe(3);
  expect(await defilement()).toBe(40);
  // Le choix effacé : le taux de Kabiri sert de nouveau, sans recharger.
  kabiri.ecrire('reglages.json', { accepterRecommandations: false });
  await expect(aide).not.toContainText('8,00 €');
  await expect(aide).toContainText(/en général \d+,\d\d\s€ et/);
});

test('REQ009_AC3_AC8_AC23 : tickets des constats, des revues et des audits', async ({ page }) => {
  memoire();
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban());
  await page.goto(`${kabiri.adresse}/#/revues/revue.md`);
  const panneau = page.getByRole('dialog');
  const constat = (id) => page.getByRole('article').filter({ hasText: id });

  await constat('C-003').getByRole('button', { name: 'Créer un ticket' }).click();
  await expect(panneau.getByRole('heading', { level: 1 })).toHaveText('Créer un ticket');
  await expect(panneau).toContainText('Depuis le constat C-003, revue du 18 déc.');
  await expect(panneau.getByLabel('Titre')).toHaveValue(
    'Le message <b>aucun résultat</b> ne propose rien',
  );
  await expect(panneau.getByLabel('Demande')).toHaveValue(/^Corriger : .*revue\.md\)$/s);
  await expect(panneau).toContainText('Repris du rapport. Tu peux tout changer.');
  await expect(panneau.getByRole('radio', { name: /^À trier/ })).toBeChecked();
  await sansCommande(page);
  await panneau.getByRole('button', { name: 'Créer le ticket' }).click();
  await expect(panneau).toHaveCount(0);
  await expect(constat('C-003').getByRole('link')).toHaveText(/Ticket #1\s*À trier/);
  expect(tickets()[0].constat).toMatchObject({ rapport: 'revue.md', id: 'C-003' });

  await page.getByRole('button', { name: 'Créer les 2 tickets critiques et majeurs' }).click();
  await expect(constat('C-001').getByRole('link')).toContainText('Ticket #2');
  await expect(constat('C-002').getByRole('link')).toContainText('Ticket #3');
  expect(tickets().map((t) => t.constat.id)).toEqual(['C-003', 'C-001', 'C-002']);
  await constat('C-001').getByRole('link').click();
  await expect(panneau.getByRole('heading', { level: 1 })).toHaveText('Ticket #2');
  await panneau.getByRole('button', { name: 'Fermer' }).click();

  await page.getByRole('button', { name: 'Demander une revue' }).click();
  await panneau.getByRole('button', { name: 'Créer le ticket' }).click();
  await expect(panneau).toHaveCount(0);
  await page.getByRole('button', { name: 'Demander un audit de sécurité' }).click();
  await panneau.getByRole('button', { name: 'Créer le ticket' }).click();
  await expect(panneau).toHaveCount(0);
  expect(tickets().slice(3).map((t) => t.type)).toEqual(['revue', 'audit']);

  // Le statut d'un ticket pris porte le nom de sa colonne ; ses sessions restent ouvertes.
  await page.goto(`${kabiri.adresse}/#/revues/revue.md`);
  kabiri.ecrire('faux/garder', '');
  mkdirSync(join(kabiri.dossier, '.kabiri/faux-analyses'));
  const [pris, ...autres] = tickets();
  const analyse = { etat: 'interrompue', cause: null, cout: null };
  kabiri.ecrire(
    'factory/suivis/kanban.json',
    contenuKanban([{ ...pris, statut: 'analyse', analyse }, ...autres]),
  );
  await expect(constat('C-003').getByRole('link')).toHaveText(/^Ticket #1\s*Analyse$/);
  kabiri.ecrire(
    'factory/suivis/kanban.json',
    contenuKanban([{ ...pris, statut: 'en-cours' }, ...autres]),
  );
  await expect(constat('C-003').getByRole('link')).toHaveText(/^Ticket #1\s*Développement$/);

  // Kabiri arrêté : rien n'est modifiable.
  await kabiri.couper();
  await page.getByRole('link', { name: 'Revues' }).click();
  await expect(page.getByRole('button', { name: 'Demander une revue' })).toBeDisabled();
});

test('REQ009 : vues vides, commande finie ou en échec, écran étroit', async ({ page }) => {
  choisirTaux(kabiri);
  await page.goto(`${kabiri.adresse}/#/revues`);
  await expect(page.locator('.contenu')).toContainText(
    "Aucun rapport pour l'instant. Une revue relit la qualité, la stabilité et la sécurité du projet ; un audit cherche les failles du code et des bibliothèques.",
  );
  await page.getByRole('link', { name: 'Statistiques' }).click();
  await expect(page.locator('.contenu')).toHaveText(
    "Aucune commande terminée pour l'instant : chacune s'ajoute ici à sa fin.",
  );
  await page.getByRole('link', { name: 'Versions' }).click();
  await expect(page.locator('.contenu')).toHaveText(
    "Rien à comparer pour l'instant : les constructions et les évolutions finies s'ajoutent ici.",
  );

  // Commande finie : ses coûts sont dans les statistiques.
  const fin = new Date().toISOString();
  kabiri.ecrire('factory/suivis/historique.js', historique([commande('01', 'build', { debut })]));
  kabiri.ecrire('factory/suivis/suivi.json', { ...SUIVI, statut: 'terminé', fin, progression: 100 });
  await page.getByRole('link', { name: 'Développement', exact: true }).click();
  await expect(page.locator('.pastille')).toHaveText('Terminé');
  await expect(page.locator('.global')).toContainText('en 12 min · environ 1,71 €');
  await expect(page.locator('.barre.grande')).toHaveClass(/\bok\b/);
  await expect(page.getByRole('heading', { name: 'Coûts' })).toHaveCount(0);
  kabiri.ecrire('factory/suivis/suivi.json', { ...SUIVI, statut: 'échec', fin });
  await expect(page.locator('.pastille')).toHaveText('Échec');
  await expect(page.locator('.barre.grande')).toHaveClass(/\bko\b/);
  await page.getByRole('link', { name: 'Détail des coûts de cette demande' }).click();
  await expect(page.getByRole('heading', { level: 2, name: 'Agents et modèles' })).toBeVisible();
  const nav = page.getByRole('navigation', { name: 'Vues' });
  await expect(nav.getByRole('link', { name: 'Statistiques' })).toHaveAttribute(
    'aria-current',
    'page',
  );

  // Sous 800 px : la liste, puis le rapport et son retour.
  await page.setViewportSize({ width: 390, height: 844 });
  for (let i = 10; i < 22; i++) kabiri.ecrire(`reviews/revue-${i}.md`, REVUE);
  await page.goto(`${kabiri.adresse}/#/revues`);
  const liste = page.getByRole('navigation', { name: 'Rapports' });
  const rapport = page.getByRole('region', { name: 'Rapport' });
  await expect(liste).toBeVisible();
  await expect(rapport).toBeHidden();
  await expect(liste.getByRole('link')).toHaveCount(12);
  await liste.getByRole('link').last().scrollIntoViewIfNeeded();
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
  await liste.getByRole('link').last().click();
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
  await expect(rapport).toBeVisible();
  await expect(liste).toBeHidden();
  const largeur = () => page.evaluate(() => document.documentElement.scrollWidth);
  expect(await largeur()).toBe(390);
  await page.getByRole('link', { name: '← Tous les rapports' }).click();
  await expect(liste).toBeVisible();
});

test('REQ036_AC8 : la prise en charge et ses étapes ont leur nom à l’écran', async ({ page }) => {
  const etapes = ['reperage', 'tests', 'exigences', 'version', 'cloture'];
  const noms = ['Repérage', 'Tests', 'Exigences', 'Version', 'Clôture'];
  const passee = commande('05', 'adopt', {
    agents: [agent('developer', 5)],
    etapes: etapes.map((id) => ({ id, usd: 1, actif: 60 })),
  });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/historique.js', historique([passee]));
  kabiri.ecrire('factory/suivis/suivi.json', { ...SUIVI, commande: 'adopt', taches: [] });

  await page.goto(`${kabiri.adresse}/#/en-cours`);
  const titre = page.getByRole('heading', { level: 1, name: 'Prise en charge · recettes' });
  await expect(titre).toBeVisible();

  await page.goto(`${kabiri.adresse}/#/d/${passee.debut}`);
  await expect(page.locator('.contenu')).toContainText(/Prise en charge du .+ · terminée/);
  const cout = page.locator('h2:text-is("Où passe le coût") + .carte .rep > span:not([class])');
  await expect(cout).toHaveText(noms);
});

test('REQ062_AC8_AC9 : l’agent « direct » s’appelle « Voie directe » dans le ticket, la demande et la tâche', async ({
  page,
}) => {
  const agents = [agent('orchestrateur', 1), agent('reviewer', 2), agent('direct', 3)];
  const simple = commande('22', 'improve', {
    arguments: 'Trier par durée',
    agents,
    taches: [{ ...tache('T-005', 'Tri', 0, 3), agents }],
  });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/historique.js', historique([simple]));
  kabiri.ecrire('factory/suivis/kanban.json', {
    ...contenuKanban(),
    suivant: 2,
    tickets: [
      ticket(1, 'Trier par durée', 'fait', { commande: simple.debut, fini: simple.fin }),
    ],
  });
  const ordre = ['Voie directe', 'Relecteur', 'Orchestrateur'];

  await page.goto(`${kabiri.adresse}/#/`);
  await page.locator('.ticket', { hasText: 'Trier par durée' }).click();
  const panneau = page.getByRole('dialog');
  await expect(
    panneau.locator('h2:text-is("Où passe le coût") + .rep > span:not([class])'),
  ).toHaveText(ordre);

  // La colonne « Agent » : la première, sans la ligne du total.
  const colonne = page.locator('h2:text-is("Agents et modèles") + .carte tbody tr:not(.total) td:first-child');
  await page.goto(`${kabiri.adresse}/#/d/${simple.debut}`);
  await expect(colonne).toHaveText(ordre);
  await page.goto(`${kabiri.adresse}/#/d/${simple.debut}/T-005`);
  await expect(page.getByRole('heading', { level: 1, name: 'T-005 — Tri' })).toBeVisible();
  await expect(colonne).toHaveText(ordre);
});

test('REQ107_AC1_AC3_AC10_AC12_AC13_AC14_AC17 : les tokens dans « Statistiques », les détails et « Versions »', async ({
  page,
}) => {
  choisirTaux(kabiri);
  const appels = (nom, usd, entree, cache_ecriture, cache_lecture, sortie) => ({
    ...agent(nom, usd),
    entree,
    cache_ecriture,
    cache_lecture,
    sortie,
  });
  const etape = (id, usd, tokens) => ({ id, usd, tokens, actif: 600 });
  // 8,8794 $ et 9 643 685 tokens. Une étape et une phase d'avant cette version : sans tokens.
  const construction = commande('08', 'build', {
    version: 'v0.1.0',
    agents: [
      appels('developer', 6, 100_000, 500_000, 8_000_000, 100_000),
      appels('reviewer', 2.8794, 43_685, 100_000, 750_000, 50_000),
    ],
    etapes: [etape('specifier', 4, 4_000_000), etape('boucle', 3)],
    taches: [
      {
        ...tache('T-001', 'Socle', 1, 4),
        phases: [
          { phase: 'développement', usd: 2, tokens: 2_000_000, duree: 600 },
          { phase: 'relecture', usd: 1, duree: 300 },
          { phase: 'correction', usd: 1, tokens: 1_000_000, duree: 300 },
        ],
      },
      tache('T-002', 'Liste', 0, 1),
    ],
  });
  // Une étape sans tokens, trop petite pour être montrée.
  const petite = commande('10', 'improve', {
    arguments: 'Noter une recette',
    agents: [agent('developer', 2)],
    etapes: [etape('specifier', 1, 1_000_000), etape('design', 0.001)],
  });
  const connue = commande('12', 'improve', {
    arguments: 'Trier par durée',
    agents: [appels('developer', 3, 1000, 2000, 5_000_000, 500)],
    etapes: [etape('specifier', 1, 1_000_000)],
  });
  // Un nombre de tokens manque : son total est inconnu.
  const inconnue = commande('14', 'improve', {
    arguments: 'Importer une photo',
    factory: ['0.39.0'],
    agents: [{ ...agent('developer', 1), sortie: undefined }],
    taches: [{ ...tache('T-003', 'Photo', 0, 1), agents: [] }],
  });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire(
    'factory/suivis/historique.js',
    historique([construction, petite, connue, inconnue]),
  );

  const table = (titre) => page.locator(`h2:text-is("${titre}") + .carte table`);
  // Les cases d'une colonne, lignes du total comprises.
  const colonne = (titre, nom) =>
    table(titre).evaluate((t, nom) => {
      const debuts = (rangee) => {
        let debut = 0;
        return [...rangee.cells].map((c) => {
          const lue = [debut, c.textContent];
          debut += c.colSpan;
          return lue;
        });
      };
      const [rang] = debuts(t.tHead.rows[0]).find(([, texte]) => texte.startsWith(nom));
      return [...t.tBodies[0].rows].map((r) => debuts(r).find(([d]) => d === rang)[1]);
    }, nom);
  const chiffre = (nom) => page.locator('.chiffres > div', { hasText: nom }).locator('dd');
  const parts = (titre) =>
    page.locator(`h2:text-is("${titre}") + .carte .rep.tokens .n:not(.doux)`);
  const unies = async (lieu, texte) => expect(await lieu.textContent()).toContain(texte);
  const mentions = async () =>
    (await page.locator('body').textContent()).split('lecture du cache').length - 1;

  await test.step('Liste', async () => {
    await page.goto(`${kabiri.adresse}/#/statistiques`);
    await expect(table('Demandes').locator('th')).toHaveText([
      'Date ↓',
      'Demande',
      'Tâches',
      'Temps',
      'Coût',
      'Tokens',
      'Livrée dans',
      'Factory',
      'Modèles',
    ]);
    expect(await colonne('Demandes', 'Tokens')).toEqual([
      '–',
      '5,0\u00a0M',
      '3,0\u00a0M',
      '9,6\u00a0M',
    ]);
    await expect(table('Par version du produit').locator('th')).toHaveText([
      'Version',
      'Demandes',
      'Tâches',
      'Temps',
      'Coût',
      'Par tâche',
      'Tokens',
    ]);
    expect(await colonne('Par version du produit', 'Tokens')).toEqual(['–', '9,6\u00a0M']);
    // Une somme dont une partie est inconnue n'a pas de total.
    await expect(chiffre('Coût estimé')).toHaveText(/^13,39\s€médiane [\d,]+\s€ par demande$/);
    await expect(chiffre('Coût complet par tâche')).toHaveText(
      /€spécification et contrôles compris$/,
    );
    await expect(page.locator('.contenu p.note')).toContainText(
      'Tokens : la lecture du cache en fait la plus grande part, mais coûte peu.',
    );
    expect(await mentions()).toBe(1);

    await table('Demandes').getByRole('button', { name: 'Tokens' }).click();
    await expect(table('Demandes').getByRole('columnheader', { name: 'Tokens ↓' })).toHaveAttribute(
      'aria-sort',
      'descending',
    );
    expect(await colonne('Demandes', 'Tokens')).toEqual([
      '9,6\u00a0M',
      '5,0\u00a0M',
      '3,0\u00a0M',
      '–',
    ]);

    const recherche = page.getByRole('searchbox', {
      name: 'Chercher une demande',
    });
    await recherche.fill('Construction');
    await expect(chiffre('Coût estimé')).toHaveText(
      '7,99 €9,6 M tokens · médiane 7,99 € par demande',
    );
    await unies(chiffre('Coût estimé'), '9,6\u00a0M\u00a0tokens');
    await expect(chiffre('Coût complet par tâche')).toHaveText(
      '4,00 €4,8 M tokens · spécification et contrôles compris',
    );
    await unies(chiffre('Coût complet par tâche'), '4,8\u00a0M\u00a0tokens');
    await recherche.fill('');
  });

  await test.step('Détail d’une demande', async () => {
    await page.goto(`${kabiri.adresse}/#/d/${construction.debut}`);
    await expect(chiffre('Coût estimé')).toHaveText('7,99 €9,6 M tokens · proche de la médiane');
    await expect(table('Agents et modèles').locator('th')).toHaveText([
      'Agent',
      'Modèle',
      'Appels',
      'Entrée et cache écrit',
      'Cache lu',
      'Sortie',
      'Coût',
      'Tokens',
    ]);
    expect(await colonne('Agents et modèles', 'Tokens')).toEqual([
      '8,7\u00a0M',
      '944\u00a0k',
      '9,6\u00a0M',
    ]);
    expect(await colonne('Agents et modèles', 'Cache lu')).toEqual([
      '8,0\u00a0M',
      '750\u00a0k',
      '8,8\u00a0M',
    ]);
    await expect(table('Tâches').locator('th')).toHaveText([
      'Tâche',
      '',
      'Corrections',
      'Temps',
      'Coût',
      'Tokens',
    ]);
    expect(await colonne('Tâches', 'Tokens')).toEqual(['3,0\u00a0M', '3,0\u00a0M', '6,0\u00a0M']);
    // L'étape sans tokens et le reste : le coût seul.
    await expect(parts('Où passe le coût')).toHaveText([
      '3,60 € · 4,0 M tokens',
      '2,70 €',
      '1,69 €',
    ]);
    await unies(parts('Où passe le coût').first(), '4,0\u00a0M\u00a0tokens');
    expect(await mentions()).toBe(0);

    // Le reste : ses tokens quand toutes les étapes les donnent, même les plus petites.
    await page.goto(`${kabiri.adresse}/#/d/${connue.debut}`);
    await expect(parts('Où passe le coût')).toHaveText([
      '0,90 € · 1,0 M tokens',
      '1,80 € · 4,0 M tokens',
    ]);
    await page.goto(`${kabiri.adresse}/#/d/${petite.debut}`);
    await expect(parts('Où passe le coût')).toHaveText(['0,90 € · 1,0 M tokens', '0,90 €']);
  });

  await test.step('Détail d’une tâche', async () => {
    await page.goto(`${kabiri.adresse}/#/d/${construction.debut}/T-001`);
    await expect(chiffre('Coût estimé')).toContainText('3,60 €3,0 M tokens · ');
    expect(await colonne('Agents et modèles', 'Tokens')).toEqual(['3,0\u00a0M', '3,0\u00a0M']);
    await expect(parts('Déroulement')).toHaveText([
      '1,80 € · 2,0 M tokens',
      '0,90 €',
      '0,90 € · 1,0 M tokens',
    ]);
  });

  await test.step('Versions', async () => {
    await page.goto(`${kabiri.adresse}/#/versions`);
    await expect(table('Par version de la factory').locator('th')).toHaveText([
      'Factory',
      'Période',
      'Demandes',
      'Tâches',
      'Coût complet par tâche',
      'Tokens par tâche',
      'Temps par tâche',
      'Corrections par tâche',
    ]);
    expect(await colonne('Par version de la factory', 'Temps')).toHaveLength(2);
    await expect(table('Par version de la factory').locator('tbody td:nth-child(7)')).toHaveText([
      '–',
      '4,8 M',
    ]);
    await expect(table('Par modèles').locator('th').nth(5)).toHaveText('Tokens par tâche');
    expect(await mentions()).toBe(0);
  });

  await test.step('Sur téléphone, dans les deux thèmes', async () => {
    await page.setViewportSize({ width: 390, height: 844 });
    // Les textes hors des tableaux, qui défilent dans leur carte, sont entiers à l'écran.
    const coupes = () =>
      page.evaluate(() =>
        [...document.querySelectorAll('.chiffres dd, .chiffres small, .rep > span')]
          .filter(
            (e) => e.scrollWidth > e.clientWidth || e.getBoundingClientRect().right > innerWidth,
          )
          .map((e) => e.textContent),
      );
    const vues = [
      ['statistiques', 'Demandes'],
      [`d/${construction.debut}`, 'Où passe le coût'],
      [`d/${construction.debut}/T-001`, 'Déroulement'],
      ['versions', 'Par modèles'],
    ];
    for (const theme of ['Passer au thème clair', 'Passer au thème sombre']) {
      for (const [adresse, titre] of vues) {
        await page.goto(`${kabiri.adresse}/#/${adresse}`);
        await expect(page.getByRole('heading', { level: 2, name: titre })).toBeVisible();
        expect(await coupes(), adresse).toEqual([]);
        expect(await debordement(page), adresse).toBe(0);
      }
      await page.getByRole('button', { name: theme }).click();
    }
  });
});

test('REQ108_AC1_AC2_AC4_AC5_AC6 : « Coût en » passe le graphique des euros aux tokens', async ({
  page,
}) => {
  choisirTaux(kabiri);
  // En millions, du 8 au 19 ; le 12 est inconnu. Les dix premières demandes ont pour médiane
  // 5 M (et 4,5 M si l'inconnu comptait pour zéro), les dix dernières 6 M.
  const millions = [20.1, 1, 2, 3, null, 4, 5, 6, 7, 8, 9, 9];
  const demandes = millions.map((n, i) => {
    const jour = String(i + 8).padStart(2, '0');
    const appels = {
      ...agent('developer', i ? 13 - i : 18.4),
      entree: 0,
      cache_ecriture: 0,
      cache_lecture: n === null ? 0 : n * 1e6,
      sortie: n === null ? undefined : 0,
    };
    return commande(jour, 'improve', {
      arguments: `Demande ${jour}`,
      actif: i ? 600 : 12720,
      agents: [appels],
      taches: i ? [] : Array.from({ length: 9 }, (_, t) => tache(`T-00${t + 1}`, 'Tâche', 0, 1)),
    });
  });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/historique.js', historique(demandes));
  await page.goto(`${kabiri.adresse}/#/statistiques`);

  const titres = page.locator('.graphiques h3');
  const graphe = (rang) => page.locator('.graphiques svg[role="group"]').nth(rang);
  const axe = graphe(0).locator('text');
  const barres = graphe(0).getByRole('link');
  const courbe = () => graphe(0).locator('path[stroke="var(--texte)"]').getAttribute('d');
  const sommets = () =>
    barres.evaluateAll((cols) => cols.map((c) => c.querySelector('path')?.getBBox().y ?? null));
  const hauteurs = async () => (await courbe()).match(/,[\d.]+/g).map((y) => Number(y.slice(1)));
  const liste = page.getByRole('combobox', { name: 'Coût en' });
  const bulle = page.locator('#bulle');

  // À l'ouverture : la liste après « Une barre par », en euros.
  const listes = page.locator('.filtres select');
  await expect(listes).toHaveCount(4);
  await expect(listes.nth(2)).toHaveAccessibleName('Une barre par');
  await expect(listes.nth(3)).toHaveAccessibleName('Coût en');
  await expect(liste.locator('option')).toHaveText(['euros', 'tokens']);
  await expect(liste).toHaveValue('euros');
  await expect(titres.first()).toHaveText('Coût par demande, en euros');
  await expect(axe).toHaveText(['0', '10']);
  await expect(barres.first()).toHaveAccessibleName('08/12 : 16,56 €, 3 h 32');
  await expect(barres.nth(4)).toHaveAccessibleName('12/12 : 8,10 €, 10 min');
  await expect(barres.locator('path')).toHaveCount(12);
  const courbeEnEuros = await courbe();

  await liste.focus();
  await liste.selectOption('tokens');
  await expect(titres.first()).toHaveText('Coût par demande, en tokens');
  await expect(liste).toBeFocused();
  await expect(axe).toHaveText(['0', '10 M', '20 M']);
  await expect(barres.first()).toHaveAccessibleName('08/12 : 20,1 M tokens, 3 h 32');
  await expect(graphe(1).getByRole('link').first()).toHaveAccessibleName(
    '08/12 : 20,1 M tokens, 3 h 32',
  );
  // L'inconnu : pas de barre, mais sa place, sa bulle et son lien.
  const inconnue = barres.nth(4);
  await expect(inconnue).toHaveAccessibleName('12/12 : tokens inconnus, 10 min');
  await expect(barres).toHaveCount(12);
  await expect(barres.locator('path')).toHaveCount(11);
  await expect(inconnue.locator('path')).toHaveCount(0);
  await inconnue.focus();
  await expect(bulle).toContainText('8,10 € · 10 min · 0 tâches');
  await expect(bulle).not.toContainText('tokens');
  await barres.first().focus();
  await expect(bulle).toContainText('16,56 € · 20,1 M tokens · 3 h 32 · 9 tâches');
  // La médiane des tokens, à part de celle des euros et sans l'inconnu.
  const [hauts, medianes] = [await sommets(), await hauteurs()];
  expect(medianes).toHaveLength(3);
  for (const [i, rang] of [6, 6, 7].entries()) expect(medianes[i]).toBeCloseTo(hauts[rang], 1);
  await inconnue.focus();
  await inconnue.press('Enter');
  await expect(page).toHaveURL(`${kabiri.adresse}/#/d/${demandes[4].debut}`);

  // Le choix reste pendant la visite, et l'inconnu gagne sa semaine.
  await page.goto(`${kabiri.adresse}/#/versions`);
  await expect(page.getByRole('heading', { level: 2, name: 'Par modèles' })).toBeVisible();
  await page.getByRole('link', { name: 'Statistiques' }).click();
  await expect(liste).toHaveValue('tokens');
  await expect(titres.first()).toHaveText('Coût par demande, en tokens');
  await page.getByRole('combobox', { name: 'Une barre par' }).selectOption('semaine');
  await expect(barres).toHaveCount(2);
  await expect(barres.first()).toHaveAccessibleName('07/12 : tokens inconnus, 4 h 22');
  await expect(barres.last()).toHaveAccessibleName('14/12 : 44,0 M tokens, 1 h 00');
  await expect(barres.locator('path')).toHaveCount(1);
  await barres.first().focus();
  await expect(bulle).not.toContainText('tokens');
  await page.getByRole('combobox', { name: 'Une barre par' }).selectOption('demande');

  // Une seule demande de 9 M : l'axe au pas de 2,5.
  await page.getByRole('searchbox', { name: 'Chercher une demande' }).fill('Demande 19');
  await expect(axe).toHaveText(['0', '2,5 M', '5,0 M', '7,5 M']);
  await page.getByRole('searchbox', { name: 'Chercher une demande' }).fill('');

  // Retour aux euros, puis nouvelle visite : en euros.
  await liste.selectOption('euros');
  await expect(titres.first()).toHaveText('Coût par demande, en euros');
  await expect(axe).toHaveText(['0', '10']);
  await expect(barres.first()).toHaveAccessibleName('08/12 : 16,56 €, 3 h 32');
  expect(await courbe()).toBe(courbeEnEuros);
  await liste.selectOption('tokens');
  await expect(titres.first()).toHaveText('Coût par demande, en tokens');
  await page.reload();
  await expect(liste).toHaveValue('euros');
  await expect(titres.first()).toHaveText('Coût par demande, en euros');
});
