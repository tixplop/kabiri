// Le kanban et les panneaux des tickets (V-004, V-010).
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import {
  AVIS_ILLISIBLE,
  boutonsDe,
  colonne,
  commande as commandePassee,
  contenuKanban,
  historique,
  lancerKabiri,
  occuperLAnalyse,
  ticket,
  verifierPied,
  choisirTaux,
} from './aides.js';

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
  choisirTaux(kabiri);
  await kabiri.connecter(context);
});
test.afterEach(() => kabiri?.arreter());

const ecrireKanban = (tickets, questions = []) =>
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban(tickets, questions));
const lireKanban = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'))
    .tickets;
// Ce qui est écrit de chaque ticket : « numéro statut titre », dans l'ordre.
const ecrits = () => lireKanban().map((t) => `${t.id} ${t.statut} ${t.titre}`);

const titres = (page, nom) => colonne(page, nom).locator('.ticket:not(.modele) .t');
const carte = (page, titre) => page.locator('.ticket', { hasText: titre });
const panneau = (page) => page.getByRole('dialog');
const cliquer = (page, nom) => panneau(page).getByRole('button', { name: nom, exact: true }).click();

// Les quatre nombres de tokens d'un appel : 1,5 M en tout.
const TOKENS = { entree: 100_000, cache_ecriture: 200_000, cache_lecture: 1_150_000, sortie: 50_000 };
// Une évolution livrée dans la v0.1.0 et une autre pas encore livrée.
const commande = (jour, nom, autres) => ({
  debut: `2026-01-0${jour}T10:00:00Z`,
  fin: `2026-01-0${jour}T11:00:00Z`,
  commande: nom,
  arguments: '',
  statut: 'terminé',
  version: null,
  actif: 1800,
  agents: [{ agent: 'developer', usd: 2, sans_tarif: 0, ...TOKENS }],
  taches: [],
  ...autres,
});
const HISTORIQUE = [
  commande(1, 'improve', { arguments: 'Noter les plats' }),
  commande(2, 'release', { version: 'v0.1.0' }),
  commande(3, 'improve', {
    arguments: 'Trier par durée',
    taches: [
      { id: 'T-001', titre: 'Tri', corrections: 1, agents: [{ usd: 2, sans_tarif: 0, ...TOKENS }] },
    ],
  }),
]
  .map((c) => `demande(${JSON.stringify(c)});\n`)
  .join('');

test("REQ009_AC3_AC4_AC9_AC20_AC22 REQ012_AC7 : la vie d'un ticket, mise à jour pendant une saisie", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 500 });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  await page.goto(kabiri.adresse);
  await expect(colonne(page, 'Développement')).toContainText('Rien en cours.');
  await expect(colonne(page, 'Livré')).toContainText('Rien de livré.');
  await page.evaluate(() => {
    window.sansRechargement = true;
  });

  // Créer : un refus laisse le panneau ouvert, puis le ticket part dans « À trier ».
  const nouveau = page.getByRole('button', { name: 'Nouveau ticket' });
  await nouveau.click();
  const erreurs = [];
  page.on('pageerror', (erreur) => erreurs.push(erreur.message));
  await panneau(page).getByRole('radio', { name: /^Livraison/ }).click();
  await expect(panneau(page).getByRole('heading', { level: 1 })).toHaveText('Livraison');
  await cliquer(page, 'Fermer');
  expect(erreurs).toEqual([]);
  await nouveau.click();
  await cliquer(page, 'Créer le ticket');
  await expect(panneau(page).getByRole('alert')).toHaveText(
    'écris ta demande avant de créer le ticket',
  );
  await expect(panneau(page).getByRole('radio', { name: /^Prêt, en tête/ })).toHaveAccessibleName(
    'Prêt, en tête Le prochain pris par Kabiri.',
  );
  await panneau(page).getByLabel('Que veux-tu ?').fill('Exporter en PDF');
  await cliquer(page, 'Créer le ticket');
  await expect(panneau(page)).toHaveCount(0);
  await expect(titres(page, 'À trier')).toHaveText(['Exporter en PDF']);
  await expect(nouveau).toBeFocused();
  expect(ecrits()).toEqual(['1 à-trier Exporter en PDF']);

  // Modifier, puis mettre dans « Prêt ».
  await carte(page, 'Exporter en PDF').click();
  await panneau(page).getByLabel('Titre').fill('Exporter en PDF A4');
  await panneau(page).getByLabel('Demande').fill('Exporter une recette en PDF au format A4');
  await cliquer(page, 'Enregistrer');
  await expect(titres(page, 'À trier')).toHaveText(['Exporter en PDF A4']);
  await expect(carte(page, 'Exporter en PDF A4')).toBeFocused();
  expect(lireKanban()[0].texte).toBe('Exporter une recette en PDF au format A4');
  await carte(page, 'Exporter en PDF A4').click();
  await cliquer(page, 'Mettre dans Prêt');
  await expect(titres(page, 'Prêt')).toHaveText(['Exporter en PDF A4']);

  // Une revue, créée par son modèle, et une livraison, glissée dans « Prêt ».
  await carte(page, 'Qualité, stabilité, sécurité').click();
  await cliquer(page, 'Créer le ticket');
  await expect(titres(page, 'Prêt')).toHaveText([
    'Exporter en PDF A4',
    "Revue : ce qui n'est pas livré",
  ]);
  // Le point de chute reste à l'écran avec la carte prise, toujours avant la première carte : un
  // défilement de Playwright pendant le geste ferait prendre le modèle voisin.
  await carte(page, 'Taguer et pousser une version').dragTo(colonne(page, 'Prêt'), {
    targetPosition: { x: 20, y: 60 },
  });
  await panneau(page).getByRole('radio', { name: /Autre numéro/ }).check();
  await cliquer(page, 'Mettre dans Prêt');
  await expect(panneau(page).getByRole('alert')).toHaveText('Écris le numéro de version.');
  await panneau(page).getByRole('textbox', { name: 'Numéro de version' }).fill('v1.0.0');
  await cliquer(page, 'Mettre dans Prêt');
  await expect(titres(page, 'Prêt')).toHaveText([
    'Livraison v1.0.0',
    'Exporter en PDF A4',
    "Revue : ce qui n'est pas livré",
  ]);

  // Déplacer par glisser-déposer, puis supprimer.
  await carte(page, "Revue : ce qui n'est pas livré").dragTo(colonne(page, 'À trier'));
  await expect(titres(page, 'À trier')).toHaveText(["Revue : ce qui n'est pas livré"]);
  await carte(page, 'Livraison v1.0.0').click();
  page.once('dialog', (confirmation) => confirmation.accept());
  await cliquer(page, 'Supprimer');
  await expect(titres(page, 'Prêt')).toHaveText(['Exporter en PDF A4']);
  expect(lireKanban().map((t) => `${t.id} ${t.statut}`)).toEqual(['1 prêt', '2 à-trier']);

  // Un ticket, une question et l'avancement écrits ailleurs apparaissent ; la saisie, le focus et
  // le défilement ne bougent pas. La fenêtre est plus basse : à 500 px, la page ne défile plus assez.
  await page.setViewportSize({ width: 1280, height: 400 });
  await page.evaluate(() => window.scrollTo(0, 60));
  await nouveau.evaluate((e) => e.click());
  const saisie = panneau(page).getByLabel('Que veux-tu ?');
  await saisie.pressSequentially('Partager une recette');
  await saisie.press('ArrowLeft');
  const etat = () =>
    saisie.evaluate((e) => ({
      texte: e.value,
      focus: document.activeElement === e,
      curseur: e.selectionStart,
      panneau: e.closest('dialog').scrollTop,
      page: window.scrollY,
    }));
  const avant = await etat();
  expect(avant).toMatchObject({ texte: 'Partager une recette', focus: true, curseur: 19 });
  expect(avant.page).toBeGreaterThan(0);
  // La session du ticket #7 reste en cours, sans rien dépenser.
  kabiri.ecrire('faux/garder', '');
  ecrireKanban([
    { ...ticket(7, 'Importer une recette', 'prêt'), pret: '2026-01-02T11:00:00Z' },
    ...lireKanban(),
  ]);
  const prisEnCharge = () => lireKanban().find((t) => t.id === 7).commande;
  await expect.poll(prisEnCharge).toBeTruthy();
  const question = {
    id: 'a',
    ticket: 7,
    date: '2026-01-02T12:00:00Z',
    outil: 'AskUserQuestion',
    entree: { questions: [{ question: 'Quelle base ?' }] },
  };
  ecrireKanban(lireKanban(), [question]);
  const suivi = (progression) => {
    const fichier = join(kabiri.dossier, '.kabiri/factory/suivis/suivi.json');
    kabiri.ecrire('factory/suivis/suivi.json', {
      ...JSON.parse(readFileSync(fichier, 'utf8')),
      progression,
      etape_courante: 'stack',
      etapes: [{ id: 'stack', titre: 'Validation de la stack', statut: 'en-cours' }],
    });
  };
  suivi(20);
  // Par son numéro : une lecture faite pendant la prise en charge montre aussi, un instant, la
  // carte « Lancé sans ticket » du même nom.
  const enCours = page.locator('.ticket[data-id="7"]');
  await expect(enCours).toContainText('Attend ta réponse');
  // Le nom de la colonne n'est pas la valeur enregistrée.
  await expect(colonne(page, 'Développement').locator('.ticket[data-id="7"]')).toBeVisible();
  expect(lireKanban().find((t) => t.id === 7).statut).toBe('en-cours');
  await expect(enCours).toContainText('20 % · Validation de la stack');
  await expect(page.getByText('#7 te pose une question.')).toBeVisible();
  expect(await etat()).toEqual(avant);
  await cliquer(page, 'Fermer');

  // Hors panneau, une carte garde le focus quand la vue est redessinée.
  await carte(page, 'Exporter en PDF A4').focus();
  const defilement = await page.evaluate(() => window.scrollY);
  suivi(45);
  await expect(enCours).toContainText('45 % · Validation de la stack');
  await expect(carte(page, 'Exporter en PDF A4')).toBeFocused();
  expect(await page.evaluate(() => window.scrollY)).toBe(defilement);

  // Un ticket en cours se lit sans se modifier.
  await enCours.click();
  await expect(boutonsDe(panneau(page))).toHaveText([
    'Fermer',
    'Répondre : Quelle base ?',
    'Voir la commande en cours',
    'Lire le journal',
    'Arrêter et remettre à trier',
  ]);
  // L'onglet a le nom de la colonne, et son adresse donne le ticket (AC-101-4).
  await cliquer(page, 'Voir la commande en cours');
  await expect(page).toHaveURL(/#\/en-cours\/7$/);
  const onglet = page.getByRole('link', { name: 'Développement', exact: true });
  await expect(onglet).toHaveAttribute('aria-current', 'page');
  await page.goBack();

  // Les commandes passées : chiffres, « Fait », « Livré » et leurs panneaux.
  kabiri.ecrire('factory/suivis/historique.js', HISTORIQUE);
  await expect(titres(page, 'Fait')).toHaveText(['Trier par durée']);
  await expect(page.locator('.chiffres')).toContainText('médiane sur 2 demandes');
  await carte(page, 'Trier par durée').click();
  await expect(panneau(page)).toContainText('pas encore livré');
  await expect(panneau(page)).toContainText('T-001 · Tri');
  // REQ107_AC1 : les tokens à côté de chaque coût des panneaux.
  const precisionDuCout = panneau(page).locator('.chiffres small').first();
  await expect(precisionDuCout).toHaveText('1,5 M tokens · 1,0 × la médiane');
  await expect(panneau(page).locator('.rep.tokens .n:not(.doux)')).toHaveText(
    '1,80 € · 1,5 M tokens',
  );
  await expect(panneau(page).locator('li', { hasText: 'T-001' }).locator('span').last()).toHaveText(
    '1 corr. · 1,80 € · 1,5 M tokens',
  );
  await cliquer(page, 'Fermer');
  await carte(page, 'v0.1.0').click();
  await expect(panneau(page).getByRole('link', { name: 'Noter les plats' })).toBeVisible();
  await expect(panneau(page).locator('.chiffres small').nth(1)).toHaveText(
    '1,5 M tokens · hors livraison',
  );
  await expect(panneau(page).locator('li span').last()).toHaveText('1,80 € · 1,5 M tokens');
  await cliquer(page, 'Fermer');

  // Une revue faite montre son verdict et mène à son rapport.
  kabiri.ecrire(
    'reviews/r.md',
    '# Revue — Tout\n\nVerdict : livrable avec réserves\n\n## Constats\n\n### Majeure\n\n| ID | Problème |\n| --- | --- |\n| C-1 | Lent |\n| C-2 | Fragile |\n',
  );
  const revue = { ...ticket(9, null, 'fait'), type: 'revue', perimetre: 'tout', rapport: 'r.md' };
  ecrireKanban([...lireKanban(), { ...revue, texte: '', fini: '2026-01-04T10:00:00Z' }]);
  const faite = carte(page, 'Revue : tout le projet');
  await expect(faite).toContainText('Livrable avec réserves2 majeuresLire le rapport');
  await faite.click();
  await expect(page).toHaveURL(/#\/revues\/r\.md$/);
  await page.goBack();
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);

  // Un échec du glisser-déposer s'annonce et le ticket reste à sa place.
  const glisser = async () => {
    // Depuis une page défilée, `dragTo` la fait défiler entre l'appui et le déplacement : rien ne glisse.
    await page.evaluate(() => window.scrollTo(0, 0));
    await carte(page, 'Exporter en PDF A4').dragTo(colonne(page, 'À trier'), {
      targetPosition: { x: 20, y: 15 },
    });
  };
  await page.route('**/api/kanban', (route) =>
    route.fulfill({ status: 400, json: { erreur: 'déplacement refusé' } }),
  );
  await glisser();
  await expect(page.getByRole('alert')).toHaveText('déplacement refusé');
  await expect(titres(page, 'Prêt')).toHaveText(['Exporter en PDF A4']);
  await page.unroute('**/api/kanban');

  // Kanban illisible : son avis remplace cette alerte, et un refus n'en ajoute pas.
  const intact = readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8');
  kabiri.ecrire('factory/suivis/kanban.json', 'illisible');
  await expect(page.getByRole('alert')).toHaveText(AVIS_ILLISIBLE);
  const refus = page.waitForResponse('**/api/kanban');
  await glisser();
  expect((await refus).status()).toBe(400);
  await expect(page.getByRole('alert')).toHaveText(AVIS_ILLISIBLE);
  await expect(titres(page, 'Prêt')).toHaveText(['Exporter en PDF A4']);
  // Réparé : l'échec refusé entre-temps ne revient pas.
  kabiri.ecrire('factory/suivis/kanban.json', intact);
  await expect(page.getByRole('alert')).toHaveCount(0);

  // Kabiri arrêté : tout se lit, rien ne se modifie.
  await kabiri.couper();
  await expect(carte(page, 'Taguer et pousser une version')).toBeDisabled();
  await carte(page, 'Exporter en PDF A4').click();
  await expect(boutonsDe(panneau(page))).toHaveText(['Fermer']);
});

test('REQ069_AC2_AC3_AC4_AC5 : une demande sans commit porte « Rien à livrer » et ne part pas', async ({
  page,
}) => {
  const faire = (jour, nom, autres) =>
    commandePassee(jour, 'improve', { arguments: nom, ...autres });
  const vide = faire('03', 'Changer le plan', { commits: 0 });
  const ranger = (...commandes) =>
    kabiri.ecrire('factory/suivis/historique.js', historique(commandes));
  const mention = 'Rien à livrer';
  const ouvrirLivraison = () => carte(page, 'Taguer et pousser une version').click();
  ecrireKanban([{ ...ticket(1, 'Changer le plan', 'fait'), commande: vide.debut }]);
  ranger(
    vide,
    faire('04', 'Trier par durée', {
      commits: 1,
      taches: [{ id: 'T-001', titre: 'Tri', corrections: 0, commit: 'abc1234', agents: [] }],
    }),
    faire('05', 'Corriger la régression', { commits: 1 }),
    faire('06', 'Ancienne demande'),
    faire('07', 'Demande sans git', { commits: null }),
  );
  await page.goto(`${kabiri.adresse}/#/kanban`);

  // La mention, sur la seule demande sans commit : carte, panneau et page de détail.
  const aLivrer = [
    'Demande sans git',
    'Ancienne demande',
    'Corriger la régression',
    'Trier par durée',
  ];
  await expect(titres(page, 'Fait')).toHaveText([...aLivrer, 'Changer le plan']);
  await expect(carte(page, 'Changer le plan').getByText(mention, { exact: true })).toBeVisible();
  await expect(page.getByText(mention, { exact: true })).toHaveCount(1);
  await carte(page, 'Changer le plan').click();
  await expect(panneau(page).getByText('Ticket #1 · Rien à livrer', { exact: true })).toBeVisible();
  await cliquer(page, 'Voir tout le détail');
  await expect(page.locator('.versions')).toContainText(mention);
  await expect(page.locator('.versions')).not.toContainText('pas encore livrée');
  await page.goBack();
  for (const titre of aLivrer) {
    await carte(page, titre).click();
    await expect(panneau(page).getByText('pas encore livré', { exact: true })).toBeVisible();
    await cliquer(page, 'Fermer');
  }
  await carte(page, 'Trier par durée').click();
  await cliquer(page, 'Voir tout le détail');
  await expect(page.locator('.versions')).toContainText('pas encore livrée');
  await page.goBack();

  // La livraison ne cite que les autres, puis rien.
  await ouvrirLivraison();
  await expect(panneau(page).getByRole('heading', { name: 'Ce qui part' })).toBeVisible();
  for (const titre of aLivrer) await expect(panneau(page)).toContainText(titre);
  await expect(panneau(page)).not.toContainText('Changer le plan');
  await cliquer(page, 'Fermer');
  ranger(vide);
  await expect(titres(page, 'Fait')).toHaveText(['Changer le plan']);
  await ouvrirLivraison();
  await expect(panneau(page)).toContainText("Rien de nouveau à livrer pour l'instant.");
  await expect(panneau(page)).not.toContainText('Changer le plan');
  await cliquer(page, 'Fermer');

  // La version suivante l'emporte, sans la mention.
  ranger(vide, commandePassee('08', 'release', { version: 'v0.2.0', commits: 0 }));
  await expect(titres(page, 'Livré')).toHaveText(['v0.2.0']);
  await expect(titres(page, 'Fait')).toHaveCount(0);
  await carte(page, 'v0.2.0').click();
  await panneau(page).getByRole('link', { name: 'Changer le plan' }).click();
  await expect(page.locator('.versions')).toContainText('livrée dans v0.2.0');
  await expect(page.locator('.versions')).not.toContainText(mention);
});

test('REQ009_AC11_AC18 REQ024_AC3_AC5 : en 390 px, le kanban défile dans sa zone et « Prêt » se range aux boutons', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const tickets = [
    ticket(1, 'Copier la liste', 'prêt'),
    ticket(2, 'Noter les plats', 'prêt'),
    ticket(3, 'Exporter en PDF'),
  ];
  ecrireKanban(tickets);
  await page.goto(`${kabiri.adresse}/#/`);
  await expect(titres(page, 'Prêt')).toHaveText(['Copier la liste', 'Noter les plats']);
  const largeurs = () =>
    page.evaluate(() => {
      const zone = document.querySelector('.tableau-k');
      return {
        page: document.documentElement.scrollWidth,
        zone: zone.scrollWidth - zone.clientWidth,
      };
    });
  expect((await largeurs()).page).toBe(390);
  expect((await largeurs()).zone).toBeGreaterThan(0);
  // Chaque colonne a la hauteur de ses tickets : aucune ne défile de haut en bas.
  const depassements = await page
    .locator('.col-k .liste')
    .evaluateAll((listes) => listes.map((liste) => liste.scrollHeight - liste.clientHeight));
  expect(depassements).toEqual([0, 0, 0, 0, 0, 0]);
  // Contenu long : la version suit le contenu, et n'est vue qu'en bas de la page.
  const pied = await verifierPied(page);
  await expect(pied).not.toBeInViewport();
  await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
  // Le défilement s’arrête au pixel entier : le bas du pied peut dépasser d’une fraction.
  await expect(pied).toBeInViewport({ ratio: 0.95 });

  await carte(page, 'Exporter en PDF').click();
  expect((await panneau(page).boundingBox()).width).toBe(390);
  await cliquer(page, 'Mettre dans Prêt');
  await expect(titres(page, 'Prêt')).toHaveText([
    'Copier la liste',
    'Noter les plats',
    'Exporter en PDF',
  ]);
  await carte(page, 'Exporter en PDF').click();
  await cliquer(page, 'Monter');
  await expect(titres(page, 'Prêt')).toHaveText([
    'Copier la liste',
    'Exporter en PDF',
    'Noter les plats',
  ]);
  await carte(page, 'Copier la liste').click();
  await cliquer(page, 'Descendre');
  await expect(titres(page, 'Prêt')).toHaveText([
    'Exporter en PDF',
    'Copier la liste',
    'Noter les plats',
  ]);
  expect(ecrits().map((t) => t.slice(0, 5))).toEqual(['3 prê', '1 prê', '2 prê']);
  await carte(page, 'Copier la liste').click();
  await cliquer(page, 'Remettre à trier');
  await expect(titres(page, 'À trier')).toHaveText(['Copier la liste']);

  // Une mise à jour ne ramène pas les colonnes à leur début.
  // Le panneau fermé rend le focus à la carte, en différé : ce geste la montre, et ramènerait les
  // colonnes au début s'il arrivait après le défilement.
  await expect(carte(page, 'Copier la liste')).toBeFocused();
  const zone = page.locator('.tableau-k');
  await zone.evaluate((e) => e.scrollTo(200, 0));
  ecrireKanban([...lireKanban(), ticket(4, 'Partager')]);
  await expect(carte(page, 'Partager')).toBeAttached();
  expect(await zone.evaluate((e) => e.scrollLeft)).toBe(200);
  expect((await largeurs()).page).toBe(390);

  // Le bilan d'une demande faite : chaque montant reste sur la ligne de son nom, centré sur lui
  // quand ses tokens passent dessous.
  const faite = commande(3, 'improve', { arguments: 'Trier par durée' });
  kabiri.ecrire('factory/suivis/historique.js', `demande(${JSON.stringify(faite)});\n`);
  ecrireKanban([
    ...lireKanban(),
    {
      ...ticket(5, 'Trier par durée', 'fait'),
      commande: faite.debut,
      pret: '2026-01-03T09:00:00Z',
      pris: '2026-01-03T10:00:00Z',
      fini: faite.fin,
    },
  ]);
  // La carte de la demande porte le numéro du ticket une fois le kanban relu.
  await expect(carte(page, 'Trier par durée')).toContainText('#5');
  await carte(page, 'Trier par durée').click();
  await expect(panneau(page)).toContainText('Où passe le délai');
  await expect(panneau(page)).toContainText('Où passe le coût');
  const decalages = await panneau(page)
    .locator('.rep')
    .evaluateAll((listes) =>
      listes.flatMap((liste) => {
        const noms = liste.querySelectorAll(':scope > span:not(.n)');
        const montants = liste.querySelectorAll(':scope > .n');
        const milieu = (e) => {
          const b = e.getBoundingClientRect();
          return b.top + b.height / 2;
        };
        return [...noms].map((nom, i) => Math.round(Math.abs(milieu(nom) - milieu(montants[i]))));
      }),
    );
  // Trois délais et un rôle.
  expect(decalages).toEqual([0, 0, 0, 0]);
});

// Ce qui doit tenir : combien de chaque, et s'il est en entier dans la fenêtre.
const fenetre = (page) =>
  page.evaluate(() => {
    const racine = document.documentElement;
    const dedans = (e) => {
      const b = e.getBoundingClientRect();
      return (
        b.height > 0 &&
        b.top >= 0 &&
        b.left >= 0 &&
        b.right <= racine.clientWidth &&
        b.bottom <= racine.clientHeight
      );
    };
    const blocs = ['.haut', '.budget', '.outils button', '.avis', '.chiffres', '.col-k', '.pied'];
    return {
      depasse: [racine.scrollWidth - racine.clientWidth, racine.scrollHeight - racine.clientHeight],
      blocs: blocs.map((bloc) => {
        const trouves = [...document.querySelectorAll(bloc)];
        return `${bloc} ${trouves.filter(dedans).length}/${trouves.length}`;
      }),
    };
  });
// Tout tient, avec `avis` avis.
const tient = (avis) => ({
  depasse: [0, 0],
  blocs: [
    '.haut 1/1',
    '.budget 1/1',
    '.outils button 1/1',
    `.avis ${avis}/${avis}`,
    '.chiffres 1/1',
    '.col-k 6/6',
    '.pied 1/1',
  ],
});
// Les textes coupés par leur cadre : ceux des `parties` de chaque élément `cadres`. Un cadre hors de
// la partie visible de sa colonne n'est pas coupé pour autant.
const coupes = (page, cadres, parties) =>
  page.locator(cadres).evaluateAll(
    (lus, choix) =>
      lus.flatMap((carte) => {
        const cadre = carte.getBoundingClientRect();
        return [...carte.querySelectorAll(choix)]
          .filter((e) => {
            const b = e.getBoundingClientRect();
            return (
              !b.height || e.scrollWidth > e.clientWidth || b.bottom > cadre.bottom || b.right > cadre.right
            );
          })
          .map((e) => e.textContent);
      }),
    parties,
  );
// Les libellés, valeurs et précisions des chiffres qui sont coupés.
const chiffresCoupes = (page) => coupes(page, '.chiffres > div', 'dt, dd, small');
// Les titres de colonne qui ne tiennent pas sur une ligne avec leur nombre.
const titresCoupes = (page) =>
  page.locator('.col-k h2').evaluateAll((titresLus) =>
    titresLus
      .filter((h2) => {
        const nom = document.createRange();
        nom.selectNodeContents(h2.firstChild);
        const lus = [...nom.getClientRects()];
        const nombre = h2.querySelector('small').getBoundingClientRect();
        return lus.length !== 1 || nombre.top >= lus[0].bottom || h2.scrollWidth > h2.clientWidth;
      })
      .map((h2) => h2.textContent),
  );

test('REQ009_AC12_AC13_AC14_AC15_AC16_AC17_AC28 : le kanban tient dans la fenêtre, chaque colonne défile seule', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/historique.js', HISTORIQUE);
  // La session du ticket #1 reste en cours : les tickets de « Prêt » ne sont pas pris.
  kabiri.ecrire('faux/garder', '');
  const nommes = (debut, nombre, statut) =>
    Array.from({ length: nombre }, (_, i) => ticket(debut + i, `Recette ${debut + i}`, statut));
  ecrireKanban([
    { ...ticket(1, 'Importer une recette', 'prêt'), pret: '2026-01-02T11:00:00Z' },
    ...nommes(2, 20, 'prêt'),
    ...nommes(22, 3, 'à-trier'),
    {
      ...ticket(25, 'Trier par durée', 'fait'),
      commande: '2026-01-03T10:00:00Z',
      pret: '2026-01-03T09:00:00Z',
      pris: '2026-01-03T10:00:00Z',
      fini: '2026-01-03T11:00:00Z',
    },
  ]);
  await expect.poll(() => lireKanban().find((t) => t.id === 1).commande).toBeTruthy();
  const question = {
    id: 'a',
    ticket: 1,
    date: '2026-01-02T12:00:00Z',
    outil: 'AskUserQuestion',
    entree: { questions: [{ question: 'Quelle base ?' }] },
  };
  ecrireKanban(lireKanban(), [question]);
  // Un nom de projet long, sans dossier à ce nom.
  const nom = 'application-de-recettes-familiales';
  await page.route('**/donnees/projet.json', async (route) => {
    const reponse = await route.fetch();
    await route.fulfill({ json: { ...(await reponse.json()), nom } });
  });
  await page.goto(kabiri.adresse);
  await expect(titres(page, 'Prêt')).toHaveCount(20);
  // Les dix onglets sur une ligne ; le nom, entier, sur plusieurs lignes à leur gauche.
  const onglets = page.getByRole('navigation', { name: 'Vues' }).getByRole('link');
  await expect(onglets).toHaveCount(10);
  const places = await onglets.evaluateAll((liens) =>
    liens.map((a) => {
      const { x, y } = a.getBoundingClientRect();
      return { x, y };
    }),
  );
  expect(new Set(places.map((p) => p.y)).size).toBe(1);
  const titreProjet = page.getByRole('heading', { level: 1 });
  await expect(titreProjet).toHaveText(nom);
  await expect(titreProjet).toBeInViewport({ ratio: 1 });
  expect(await titreProjet.evaluate((h1) => h1.scrollWidth - h1.clientWidth)).toBe(0);
  const boite = await titreProjet.boundingBox();
  expect(boite.height).toBeGreaterThan(30);
  expect(boite.x + boite.width).toBeLessThanOrEqual(places[0].x);
  await expect(page.locator('.budget')).toContainText('Budget Claude restant');
  await expect(page.locator('.chiffres dt')).toHaveCount(5);
  const avis = page.locator('.avis');
  await expect(avis).toContainText('#1 te pose une question.');
  expect((await avis.locator('span').boundingBox()).height).toBeLessThan(30);

  const hauteurs = () =>
    page
      .locator('.col-k')
      .evaluateAll((colonnes) => colonnes.map((c) => c.getBoundingClientRect().height));
  expect(await fenetre(page)).toEqual(tient(1));
  for (const hauteur of await hauteurs()) expect(hauteur).toBeGreaterThanOrEqual(240);
  expect(await chiffresCoupes(page)).toEqual([]);
  await expect(page.locator('.chiffres small')).toHaveCount(5);
  ecrireKanban(lireKanban());
  await expect(avis).toHaveCount(0);
  expect(await fenetre(page)).toEqual(tient(0));

  // « Prêt » défile seule à la molette jusqu'au dernier ticket, sous son titre et son nombre.
  const liste = (nom) => colonne(page, nom).locator('.liste');
  const hautDe = (nom) => liste(nom).evaluate((e) => e.scrollTop);
  // Vrai quand la carte, contour du focus compris, est dans la partie visible de sa colonne.
  const visible = (cartes) =>
    cartes.evaluate((e) => {
      const b = e.getBoundingClientRect();
      const cadre = e.closest('.liste').getBoundingClientRect();
      return b.top - 4 >= cadre.top && b.bottom + 4 <= cadre.bottom;
    });
  const derniere = carte(page, 'Recette 21');
  expect(await visible(derniere)).toBe(false);
  await liste('Prêt').hover();
  await page.mouse.wheel(0, 5000);
  await expect.poll(() => visible(derniere)).toBe(true);
  const titre = colonne(page, 'Prêt').getByRole('heading');
  await expect(titre).toHaveText('Prêt 20');
  await expect(titre).toBeInViewport({ ratio: 1 });
  expect([await hautDe('À trier'), await page.evaluate(() => scrollY)]).toEqual([0, 0]);
  await derniere.click();
  await expect(panneau(page).getByLabel('Titre')).toHaveValue('Recette 21');
  await cliquer(page, 'Fermer');

  // À la touche Tab, chaque ticket de « Prêt » vient en entier dans la partie visible.
  await liste('Prêt').evaluate((e) => e.scrollTo(0, 0));
  await colonne(page, 'À trier').locator('.ticket').last().focus();
  for (let id = 2; id <= 21; id += 1) {
    await page.keyboard.press('Tab');
    const prise = page.locator(`.ticket[data-id="${id}"]`);
    await expect(prise).toBeFocused();
    expect(await visible(prise), `#${id}`).toBe(true);
    expect(await page.evaluate(() => scrollY)).toBe(0);
  }

  // Une mise à jour reçue ne change pas le défilement des colonnes.
  await liste('Prêt').evaluate((e) => e.scrollTo(0, 300));
  await liste('À trier').evaluate((e) => e.scrollTo(0, 100));
  expect([await hautDe('Prêt'), await hautDe('À trier')]).toEqual([300, 100]);
  ecrireKanban([...lireKanban(), ticket(26, 'Partager')]);
  await expect(carte(page, 'Partager')).toBeAttached();
  expect([await hautDe('Prêt'), await hautDe('À trier')]).toEqual([300, 100]);

  // Fenêtre trop basse : les colonnes gardent leur hauteur, la page défile jusqu'à la version.
  await page.setViewportSize({ width: 1280, height: 500 });
  for (const hauteur of await hauteurs()) expect(hauteur).toBeGreaterThanOrEqual(240);
  const pied = await verifierPied(page);
  await expect(pied).not.toBeInViewport();
  await page.mouse.move(8, 250);
  await page.mouse.wheel(0, 5000);
  await expect(pied).toBeInViewport({ ratio: 0.95 });
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

test('REQ107_AC12 REQ009_AC16_AC25 : les coûts et leurs tokens se lisent en entier, en grand et sur téléphone', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  // Près d’un milliard de tokens, et des appels sans tarif : les textes les plus longs.
  const gros = {
    ...TOKENS,
    agent: 'developer',
    cache_lecture: 987_000_000,
    usd: 12.34,
    sans_tarif: 1,
  };
  const passee = (jour) =>
    commande(jour, 'improve', {
      agents: [gros],
      taches: [{ id: 'T-001', titre: 'Tri', corrections: 1, agents: [] }],
    });
  const historique = [
    passee(1),
    commande(2, 'release', { version: 'v0.1.0', agents: [] }),
    passee(3),
  ];
  kabiri.ecrire(
    'factory/suivis/historique.js',
    historique.map((c) => `demande(${JSON.stringify(c)});\n`).join(''),
  );
  // La session de développement de #1 reste en cours.
  kabiri.ecrire('faux/garder', '');
  ecrireKanban([{ ...ticket(1, 'Importer une recette', 'prêt'), pret: '2026-01-02T11:00:00Z' }]);
  await expect.poll(() => kabiri.ticket(1).commande).toBeTruthy();
  const developpe = { ...kabiri.ticket(1), analyse: analyse('terminée', 12.34, null, 987_000_000) };
  const fait = {
    ...ticket(2, 'Trier par durée', 'fait'),
    commande: '2026-01-03T10:00:00Z',
    pret: '2026-01-03T09:00:00Z',
    pris: '2026-01-03T10:00:00Z',
    fini: '2026-01-03T11:00:00Z',
  };
  const question = {
    id: 'a',
    ticket: 1,
    date: '2026-01-03T11:00:00Z',
    outil: 'AskUserQuestion',
    entree: { questions: [{ question: 'Quelle base ?' }] },
  };
  kabiri.ecrire('factory/suivis/suivi.json', {
    commande: 'improve',
    statut: 'en-cours',
    arguments: 'Importer une recette',
    debut: developpe.commande,
    progression: 45,
    cout: gros,
  });
  ecrireKanban([developpe, fait], [question]);
  await page.goto(kabiri.adresse);
  await expect(page.locator('.chiffres dt')).toHaveCount(5);
  await expect(page.locator('.avis')).toHaveCount(1);
  await expect(page.locator('.chiffres small').first()).toContainText('M tokens · environ');
  // La carte en cours, la faite et la version livrée.
  await expect(page.locator('.col-k .ticket', { hasText: 'M tokens' })).toHaveCount(3);
  const lisibles = async () => {
    expect(await chiffresCoupes(page)).toEqual([]);
    expect(await coupes(page, '.col-k .ticket', 'span, small')).toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
  };
  for (const theme of ['Passer au thème clair', 'Passer au thème sombre']) {
    await page.setViewportSize({ width: 1280, height: 720 });
    expect(await fenetre(page)).toEqual(tient(1));
    await lisibles();
    for (const colonne of await page.locator('.col-k').all()) {
      expect((await colonne.boundingBox()).height).toBeGreaterThanOrEqual(240);
    }
    expect(await page.locator('.tableau-k').evaluate((e) => e.scrollWidth - e.clientWidth)).toBe(0);
    expect(await titresCoupes(page)).toEqual([]);
    await page.setViewportSize({ width: 390, height: 844 });
    await lisibles();
    await page.getByRole('button', { name: theme }).click();
  }
});

const analyse = (etat, cout = null, cause = null, tokens = undefined) => ({
  etat,
  cause,
  cout,
  tokens,
});

test('REQ009_AC12_AC22_AC24_AC25_AC26 REQ034_AC48_AC55 REQ077_AC6_AC14_AC15_AC16_AC17 REQ078_AC9 REQ079_AC3_AC14 REQ107_AC4_AC15 : la colonne « Analyse » à 1280 × 720 (P-023)', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/historique.js', HISTORIQUE);
  // La session de développement de #38 reste en cours.
  kabiri.ecrire('faux/garder', '');
  const aPrendre = (id, titre) => ({ ...ticket(id, titre, 'prêt'), pret: '2026-01-02T11:00:00Z' });
  ecrireKanban([aPrendre(38, 'Importer une recette')]);
  await expect.poll(() => kabiri.ticket(38).commande).toBeTruthy();
  // Puis l'analyse de #41 dure : la seule place est prise, plus aucune analyse ne démarre.
  await occuperLAnalyse(kabiri, () =>
    ecrireKanban([...lireKanban(), aPrendre(41, 'Convertir les mesures')]),
  );
  const [dev, enCours] = [kabiri.ticket(38), kabiri.ticket(41)];
  kabiri.ecrire('factory/suivis/suivi.json', {
    commande: 'improve',
    statut: 'en-cours',
    arguments: 'Importer une recette',
    debut: dev.commande,
    progression: 45,
    cout: { usd: 1.2, ...TOKENS },
  });
  await page.goto(kabiri.adresse);
  const region = (nom) => colonne(page, nom);
  const numero = (id) => page.locator(`.ticket[data-id="${id}"]`);
  const lignes = (id) => numero(id).locator(':scope > *');
  // P-023, étape 1 : #41 est en analyse sans attendre la fin de #38.
  await expect(region('Analyse').locator('.ticket')).toHaveCount(1);
  await expect(lignes(41)).toHaveText(['Convertir les mesures', '#41', 'Analyse en cours']);

  // Étape 2 : une analyse finie, une échouée, une coupée, et #41 pose une question.
  const enAnalyse = (id, titre, etat) => ({ ...ticket(id, titre, 'analyse'), analyse: etat });
  const attendant = (t, ...depend_de) => ({ ...t, depend_de });
  const finie = attendant(
    enAnalyse(39, 'Copier la liste de courses', analyse('terminée', 0.35, null, 420_000)),
    38,
    44,
  );
  const echouee = attendant(
    enAnalyse(40, 'Exporter en PDF', analyse('échouée', null, "La session s'est coupée")),
    38,
  );
  const coupee = attendant(enAnalyse(42, 'Noter une recette', analyse('interrompue')), 38);
  const analyses = [finie, echouee, attendant(enCours, 38), coupee];
  const developpe = { ...dev, analyse: analyse('terminée', 0.3, null, 360_000) };
  const livraison = { ...ticket(43, 'Livraison', 'prêt'), type: 'livraison' };
  const aTrier = attendant(ticket(44, 'Traduire une recette'), 38);
  const question = {
    id: 'a',
    analyse: 41,
    date: '2026-01-02T12:00:00Z',
    outil: 'AskUserQuestion',
    entree: { questions: [{ question: 'Garder les mesures ?' }] },
  };
  ecrireKanban([developpe, ...analyses, livraison, aTrier], [question]);
  await expect(page.locator('.col-k h2')).toHaveText([
    'À trier 1',
    'Prêt 1',
    'Analyse 4',
    'Développement 1',
    'Fait 1',
    'Livré 1',
  ]);
  await expect(region('Analyse').locator('.liste > p')).toHaveText('Kabiri prépare la suite.');
  await expect(lignes(39)).toHaveText([
    'Copier la liste de courses',
    '#39',
    'Analyse terminée',
    'Analyse : 0,32 € · 420 k tokens',
    'Attend #38, #44',
    '#44 est dans « À trier » : mets-le dans « Prêt ».',
  ]);
  await expect(lignes(40)).toHaveText([
    'Exporter en PDF',
    '#40',
    'Analyse échouée',
    "La session s'est coupée. Il sera développé sans cette analyse.",
    'Attend #38',
  ]);
  await expect(lignes(44)).toHaveText(['Traduire une recette', '#44', 'Attend #38']);
  await expect(lignes(41)).toHaveText([
    'Convertir les mesures',
    '#41',
    'Analyse en cours',
    'Attend ta réponse',
  ]);
  await expect(lignes(42)).toHaveText([
    'Noter une recette',
    '#42',
    'Analyse interrompue',
    'Elle recommencera en premier.',
  ]);
  // Le développement : sans « Attend ta réponse », le coût de l'analyse sur sa propre ligne.
  await expect(lignes(38)).toHaveText([
    'Importer une recette',
    '#38',
    '',
    '45 %',
    '1,08 € à ce jour · 1,5 M tokens',
    'Analyse : 0,27 € · 360 k tokens',
  ]);
  await expect(lignes(39).nth(2)).toHaveClass('pastille-s oui');
  await expect(lignes(40).nth(2)).toHaveClass('pastille-s critique');
  await expect(lignes(41).nth(2)).toHaveClass('pastille-s mineure');
  await expect(lignes(42).nth(2)).toHaveClass('jeton');
  await expect(region('Analyse').locator('.ticket.actif')).toHaveAttribute('data-id', '41');
  await expect(region('Analyse').locator('.jauge')).toHaveCount(0);
  await expect(page.locator('.avis')).toHaveCount(1);
  await expect(page.locator('.avis')).toContainText('#41 te pose une question.');
  await expect(lignes(43)).toHaveText([
    'Livraison',
    '#43',
    'Livre tout ce qui est au-dessus.',
    'Attend que «\u00a0Analyse\u00a0» et «\u00a0Développement\u00a0» soient vides.',
  ]);
  // 2 $ faits et 1,20 $ en cours, le reste de #38, puis les quatre demandes de « Analyse ».
  const prevu = page.locator('.chiffres > div').first().locator('small');
  await expect(prevu).toHaveText('3,0 M tokens · environ 11,40 € à la livraison');
  // La médiane des tokens, à côté de celle du coût.
  await expect(page.locator('.chiffres > div').nth(1).locator('small')).toHaveText(
    '1,5 M tokens · médiane sur 2 demandes',
  );
  await expect(region('Livré').locator('.ticket small')).toHaveText(
    '1 demande · 1,80 € · 1,5 M tokens',
  );
  await expect(region('Fait').locator('.ticket small')).toHaveText(
    '1 tâche · 30 min · 1,80 € · 1,5 M tokens',
  );

  // Tout tient, les six colonnes en entier, chaque titre sur une ligne.
  expect(await fenetre(page)).toEqual(tient(1));
  expect(await chiffresCoupes(page)).toEqual([]);
  await verifierPied(page);
  expect(await page.locator('.tableau-k').evaluate((e) => e.scrollWidth - e.clientWidth)).toBe(0);
  expect(await titresCoupes(page)).toEqual([]);

  // La règle : deux lignes, à côté de « Nouveau ticket ».
  const regle = page.locator('.outils .petit');
  await expect(regle).toHaveText(
    "Un ticket mis dans « Prêt » démarre seul. Pendant un développement, les demandes suivantes sont analysées, puis démarrent dès que possible. Un développement qui échoue met en pause.",
  );
  const place = await regle.evaluate((e) => {
    const lui = e.getBoundingClientRect();
    const voisin = e.previousElementSibling.getBoundingClientRect();
    return {
      lignes: Math.round(lui.height / Number.parseFloat(getComputedStyle(e).lineHeight)),
      aDroite: lui.left >= voisin.right,
      enFace: lui.top < voisin.bottom && lui.bottom > voisin.top,
    };
  });
  expect(place).toEqual({ lignes: 2, aDroite: true, enFace: true });

  // « Analyse » ne se glisse pas et rien ne s'y dépose.
  await expect(region('Analyse').locator('.ticket[draggable]')).toHaveCount(0);
  const envois = [];
  page.on('request', (r) => r.url().includes('/api/') && envois.push(r.url()));
  await numero(44).dragTo(region('Analyse'));
  await region('À trier').locator('.ticket.modele').first().dragTo(region('Analyse'));
  await expect(panneau(page)).toHaveCount(0);
  await expect(region('Analyse').locator('.ticket')).toHaveCount(4);
  expect(envois).toEqual([]);

  await page.locator('.avis').getByRole('button', { name: 'Répondre' }).click();
  await expect(panneau(page)).toContainText('Ticket #41 · Convertir les mesures');
  await cliquer(page, 'Fermer');
  // Le ticket en cours : ses tokens avant la projection, en euros seuls.
  await numero(38).click();
  await expect(panneau(page).locator('.chiffres small').first()).toHaveText(
    '1,5 M tokens · environ 2,40 € à la fin',
  );
  await cliquer(page, 'Fermer');
  await numero(43).click();
  await expect(panneau(page)).toContainText(
    /Importer une recette\s*en cours[\s\S]*Copier la liste de courses\s*en analyse[\s\S]*Noter une recette\s*en analyse/,
  );
  await cliquer(page, 'Fermer');

  // Sans livraison : le prévu compte « Analyse » et « Prêt », et personne n'attend.
  const demande = attendant(ticket(45, 'Classer par saison', 'prêt'), 39);
  ecrireKanban([developpe, ...analyses, demande]);
  await expect(prevu).toHaveText('3,0 M tokens · environ 13,20 € avec « Analyse » et « Prêt »');
  // Sous « Prêt », une estimation reste en euros seuls.
  await expect(region('Prêt').locator('.liste > p')).toHaveText(
    "Dans l'ordre. Environ 1,80 € pour 1 demande.",
  );
  await expect(lignes(45)).toHaveText(['Classer par saison', '#45', 'Attend #39']);

  // En tête de « Prêt », elle attend tant qu'une des deux colonnes a un ticket.
  const retenue =
    'Attend que «\u00a0Analyse\u00a0» et «\u00a0Développement\u00a0» soient vides.';
  const attente = page.getByText(retenue);
  const revue = { ...ticket(46, 'Revue', 'prêt'), type: 'revue', perimetre: 'tout' };
  const sansCout = { ...developpe, analyse: analyse('terminée') };
  ecrireKanban([sansCout, revue]);
  await expect(region('Analyse').locator('.liste > p')).toHaveText('Rien à analyser.');
  await expect(numero(46)).toContainText(retenue);
  // Un coût inconnu n'est pas écrit.
  await expect(numero(38)).not.toContainText('Analyse :');
  ecrireKanban([finie, livraison]);
  await expect(region('Développement').locator('.ticket[data-id]')).toHaveCount(0);
  await expect(numero(43)).toContainText(retenue);
  ecrireKanban([livraison]);
  await expect(region('Analyse').locator('.ticket')).toHaveCount(0);
  await expect(numero(43)).toBeVisible();
  await expect(attente).toHaveCount(0);

  // « Analyse » ne contient que des tickets qui en attendent d'autres : la livraison dit lesquels.
  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  const retenus = [finie, attendant(echouee, 39)];
  ecrireKanban([...retenus, livraison, aTrier]);
  await expect(lignes(43)).toHaveText([
    'Livraison',
    '#43',
    'Livre tout ce qui est au-dessus.',
    'Attend #39, qui attend #44.',
    'Attend #40, qui attend #39.',
    'Pour débloquer, mets #44 dans « Prêt », au-dessus de ce ticket.',
  ]);
  await expect(attente).toHaveCount(0);
  // Le ticket attendu fait, les mentions disparaissent.
  ecrireKanban([...retenus, livraison, { ...aTrier, depend_de: [], statut: 'fait' }]);
  await expect(lignes(43)).toHaveText([
    'Livraison',
    '#43',
    'Livre tout ce qui est au-dessus.',
    'Attend que «\u00a0Analyse\u00a0» et «\u00a0Développement\u00a0» soient vides.',
  ]);
  await expect(lignes(39)).toHaveText([
    'Copier la liste de courses',
    '#39',
    'Analyse terminée',
    'Analyse : 0,32 € · 420 k tokens',
  ]);
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});

test('REQ101_AC1_REQ098_AC9_REQ097_AC8_AC9 : deux tickets en développement, leurs cartes, les chiffres et les avis de pause (P-028)', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/historique.js', HISTORIQUE);
  // Des choix de MCP illisibles : Kabiri ne démarre ni ne reprend rien, les états restent écrits.
  kabiri.ecrire('mcp.json', '{');
  const developpe = (id, titre) => ({
    ...ticket(id, titre, 'en-cours'),
    pris: '2026-01-03T10:00:00Z',
    commande: `2026-01-03T10:00:${id}Z`,
  });
  const premier = developpe(41, 'Convertir les mesures');
  const second = developpe(43, 'Écrire une note');
  const question = {
    id: 'a',
    ticket: 43,
    date: '2026-01-03T11:00:00Z',
    outil: 'AskUserQuestion',
    entree: { questions: [{ question: 'Quelle police ?' }] },
  };
  ecrireKanban([premier, second], [question]);
  const suivi = (t, progression, titre, usd, statut = 'en-cours') => ({
    commande: 'improve',
    statut,
    arguments: t.titre,
    debut: t.commande,
    progression,
    etape_courante: 'e',
    etapes: [{ id: 'e', titre, statut: 'en-cours' }],
    cout: { usd, sans_tarif: t === second ? 1 : 0 },
  });
  const suivis = {
    // La session attend dans un terminal : aucune question du kanban pour #41.
    41: { suivi: suivi(premier, 5, 'Plan', 0.5, 'en-attente'), attend_tests: null },
    43: { suivi: suivi(second, 62, 'Développement', 1.24), attend_tests: 41 },
  };
  let traitement = { pauses: [], attente: null, sessions: [41, 43] };
  await page.route('**/donnees/suivis.json', (route) => route.fulfill({ json: suivis }));
  await page.route('**/donnees/traitement.json', (route) => route.fulfill({ json: traitement }));
  await page.goto(kabiri.adresse);
  const lignes = (id) => page.locator(`.ticket[data-id="${id}"] > *`);
  const debordement = () =>
    page.locator('html').evaluate((e) => e.scrollWidth - e.clientWidth);

  await expect(titres(page, 'Développement')).toHaveText([premier.titre, second.titre]);
  await expect(lignes(41)).toHaveText([
    premier.titre,
    '#41',
    'Attend ta réponse',
    '',
    '5 % · Plan',
    '0,45 € à ce jour',
  ]);
  await expect(lignes(43)).toHaveText([
    second.titre,
    '#43',
    'Attend ta réponse',
    '',
    '62 % · Attend la fin des tests de #41',
    '1,12 € + à ce jour',
  ]);
  // Les deux cartes tiennent, en grand comme sur téléphone.
  expect(await debordement()).toBe(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.locator('.ticket[data-id="43"]')).toBeVisible();
  expect(await debordement()).toBe(0);
  await page.setViewportSize({ width: 1280, height: 720 });
  // 2 $ faits, 0,50 $ et 1,24 $ en cours, puis le reste du seul ticket à 10 % ou plus.
  const cout = page.locator('.chiffres > div').first();
  // Des appels de #43 n'ont pas de tarif : la dépense le dit, la prévision non.
  await expect(cout.locator('dd')).toContainText('3,37 € +');
  await expect(cout.locator('small')).toHaveText('environ 4,05 € avec « Analyse » et « Prêt »');
  // Le journal de chacun des deux se lit.
  await page.locator('.ticket[data-id="43"]').click();
  await expect(panneau(page).getByRole('button', { name: 'Lire le journal' })).toBeEnabled();
  await cliquer(page, 'Fermer');

  suivis[43].attend_tests = null;
  kabiri.relire();
  await expect(lignes(43).nth(4)).toHaveText('62 % · Développement');

  // Une cause, l'autre ticket travaille.
  const REPRISE =
    'Rien ne démarre avant que tu mettes un ticket dans « Prêt » ou que tu continues.';
  const retour = { ...ticket(41, premier.titre), cause: 'un test échoue' };
  const echec = { ticket: 41, genre: 'echec', cause: 'un test échoue.' };
  const UNE = `En pause. #41 n'a pas abouti : un test échoue. Il est revenu dans « À trier ». ${REPRISE}`;
  traitement = { pauses: [echec], attente: null, sessions: [43] };
  ecrireKanban([retour, second]);
  const pause = page.getByRole('status').filter({ hasText: 'En pause.' });
  const texte = pause.locator(':scope > span');
  await expect(texte).toHaveText(`${UNE} #43 continue pendant la pause.`);
  // #43 fini, la phrase part.
  ecrireKanban([retour, { ...second, statut: 'fait', fini: '2026-01-03T12:00:00Z' }]);
  await expect(texte).toHaveText(UNE);

  // Deux causes : un seul avis, un seul « Continuer », le premier arrêté en haut.
  const coupe = { ...second, cause: 'limite d’usage atteinte' };
  traitement = {
    pauses: [echec, { ticket: 43, genre: 'coupure', cause: coupe.cause }],
    attente: null,
    sessions: [],
  };
  ecrireKanban([retour, coupe]);
  const causes = pause.locator('ul.causes > li');
  await expect(causes).toHaveText([
    "#41 n'a pas abouti : un test échoue. Il est revenu dans « À trier ».",
    "La session de #43 s'est coupée : limite d’usage atteinte. Il sera repris en premier quand tu continueras.",
  ]);
  await expect(pause).toHaveCount(1);
  await expect(texte).toContainText(`En pause. Deux tickets se sont arrêtés. ${REPRISE}`);
  await expect(texte).not.toContainText('continue pendant la pause');
  await expect(pause.getByRole('button')).toHaveText(['Continuer']);

  // Les deux cartes et l'avis à deux causes tiennent, en grand comme sur téléphone.
  expect(await debordement()).toBe(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(causes.last()).toBeVisible();
  expect(await debordement()).toBe(0);

  // Les deux autres genres de la liste.
  traitement = {
    pauses: [
      { ticket: 41, genre: 'demande', cause: 'arrêté à ta demande' },
      { ticket: 38, genre: 'retour', cause: 'des tests sont rouges.' },
    ],
    attente: null,
    sessions: [],
  };
  kabiri.relire();
  await expect(causes).toHaveText([
    '#41 est arrêté à ta demande. Il est revenu dans « À trier ».',
    '#38 est fini, mais pas encore dans le projet : des tests sont rouges.',
  ]);
});
