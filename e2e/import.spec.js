// V-002 — import d'un projet simple-factory, dont la mémoire est à côté du code, dans `../project/`.
import { existsSync, mkdirSync, symlinkSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, commande, historique, lancerKabiri, verifierPied } from './aides.js';

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
});
test.afterEach(() => kabiri?.arreter());

const ancien = (nom) => join(kabiri.dossier, '..', 'project', nom);
function ecrireAncien(fichiers) {
  for (const [nom, contenu] of Object.entries(fichiers)) {
    mkdirSync(dirname(ancien(nom)), { recursive: true });
    writeFileSync(ancien(nom), typeof contenu === 'string' ? contenu : JSON.stringify(contenu));
  }
}

const MEMOIRE = {
  'factory/plan.md': 'Produit: recettes\n',
  'factory/spec.md': '### REQ-001 — a\n### REQ-002 — b\n',
  'factory/design.md': '# Design\n',
  'factory/maquettes/V-001.png': 'image',
  'factory/suivis/kanban.json': {
    $schema: 'kanban.schema.json',
    format: 1,
    suivant: 2,
    tickets: [
      {
        id: 1,
        type: 'demande',
        titre: 'Exporter en PDF',
        texte: 'Exporter en PDF',
        statut: 'à-trier',
        version: null,
        local: false,
        cree: '2026-12-02T10:00:00Z',
      },
    ],
  },
  'factory/suivis/historique.js': historique([
    // Une tâche finie : la vue Versions a de quoi comparer.
    commande('10', 'improve', {
      arguments: 'Trier par durée',
      taches: [{ id: 'T-001', titre: 'Tri', statut: 'fait', corrections: 0, actif: 60, agents: [] }],
    }),
    commande('13', 'release', { version: 'v0.2.0' }),
  ]),
  'factory/suivis/suivi.json': {
    commande: 'improve',
    arguments: 'Noter une recette',
    statut: 'terminé',
    debut: '2026-12-14T10:00:00Z',
    mise_a_jour: '2026-12-14T11:00:00Z',
    fin: '2026-12-14T11:00:00Z',
    progression: 100,
    etape_courante: null,
    activite: null,
    compteurs: { info: 0, alerte: 0, erreur: 0 },
    messages: [],
    etapes: [],
    taches: [],
  },
  'reviews/2026-12-18-revue.md': '# Notes de la revue\n\nUn texte libre.\n',
  'specs/produit.md': '# Produit\n',
};

const titre = (page, name) => page.getByRole('heading', { name });
const vues = (page) => page.getByRole('navigation', { name: 'Vues' });
const PROPOSITION = 'Importer ce projet de simple-factory\u00a0?';

test('REQ008_AC2_AC7_AC10_AC13 REQ026_AC7 REQ034_AC1 importer : sans onglets, copie en cours, Kanban puis les cinq vues', async ({
  page,
}) => {
  ecrireAncien(MEMOIRE);
  // L'envoi est retenu : la page reste en cours de copie.
  let liberer;
  const retenue = new Promise((resoudre) => {
    liberer = resoudre;
  });
  await page.route('**/api/kanban', async (route) => {
    await retenue;
    await route.continue();
  });
  await page.clock.install();
  await page.goto(kabiri.adresse);

  await expect(titre(page, PROPOSITION)).toBeVisible();
  await expect(titre(page, 'recettes')).toBeVisible();
  await expect(page.getByRole('navigation')).toHaveCount(0);
  await expect(page.locator('.budget')).toHaveCount(0);
  await expect(page.getByText('Kabiri a trouvé sa mémoire dans ../project/.')).toBeVisible();
  await expect(page.locator('dl > div')).toHaveText([
    'Dernière versionv0.2.0',
    'Exigences2',
    'Tickets1',
    'Rapports1',
  ]);
  const copie =
    "Tout sera copié dans .kabiri/. Ton code et l'ancien dossier ne changent pas.";
  await expect(page.getByText(copie)).toBeVisible();
  // Juste après, dans son propre paragraphe, ce que deviennent les tickets.
  await expect(page.locator('.carte p', { hasText: copie }).locator('+ p')).toHaveText(
    'Les tickets «\u00a0Prêt\u00a0», «\u00a0Analyse\u00a0» et «\u00a0Développement\u00a0» reviendront dans «\u00a0À trier\u00a0»\u00a0: rien ne démarre sans toi.',
  );

  // Le guide s'ouvre et se ferme devant la proposition : rien n'est importé.
  await bouton(page, "Ouvrir l'aide").click();
  const guide = page.getByRole('dialog', { name: 'Guide de Kabiri' });
  await bouton(guide, 'Fermer').click();
  await expect(guide).toHaveCount(0);
  await expect(titre(page, PROPOSITION)).toBeVisible();
  expect(existsSync(join(kabiri.dossier, '.kabiri/factory/plan.md'))).toBe(false);

  await bouton(page, 'Importer').click();
  await expect(bouton(page, 'Import en cours…')).toBeDisabled();
  await expect(bouton(page, 'Import en cours…')).toHaveAttribute('aria-busy', 'true');
  await expect(bouton(page, 'Pas maintenant')).toBeDisabled();
  // Une copie de plus de 30 s n'est pas donnée pour un échec.
  await page.clock.fastForward(31_000);
  await expect(page.locator('main').getByRole('status')).toHaveText(
    'La copie dure plus que prévu. La page se mettra à jour toute seule.',
  );
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(bouton(page, 'Import en cours…')).toBeDisabled();
  liberer();

  await expect(vues(page).getByRole('link', { name: 'Kanban' })).toHaveAttribute(
    'aria-current',
    'page',
  );
  await expect(page.getByText('Exporter en PDF')).toBeVisible();
  await expect(titre(page, PROPOSITION)).toHaveCount(0);
  for (const nom of ['factory/plan.md', 'factory/spec.md', 'factory/design.md', 'specs/produit.md']) {
    expect(existsSync(join(kabiri.dossier, '.kabiri', nom)), nom).toBe(true);
  }
  const maquette = await page.request.get(`${kabiri.adresse}/donnees/maquettes/V-001.png`);
  expect(await maquette.text()).toBe('image');
  for (const [vue, texte] of [
    ['Revues', 'Notes de la revue'],
    ['Statistiques', 'Trier par durée'],
    ['Versions', '0.38.0'],
    ['Développement', 'Noter une recette'],
  ]) {
    await vues(page).getByRole('link', { name: vue, exact: true }).click();
    await expect(page.getByText(texte).first(), vue).toBeVisible();
  }
});

test('REQ008_AC7_AC8_AC14 REQ024_AC1_AC5 un import qui échoue le dit, puis « Pas maintenant » le remet', async ({
  page,
}) => {
  const { 'factory/suivis/historique.js': _, ...sansHistorique } = MEMOIRE;
  ecrireAncien(sansHistorique);
  // Un lien qui sort, au chemin de 120 caractères.
  const lien = `specs/${'a'.repeat(100)}.md`;
  expect(`../project/${lien}`).toHaveLength(120);
  symlinkSync(join(kabiri.dossier, '../../../Cargo.toml'), ancien(lien));
  kabiri.ecrire('factory/spec.md', 'atelier');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(kabiri.adresse);
  // Contenu court : le pied touche le bas de la fenêtre, sans défilement vertical.
  const piedEnBas = async () => {
    const pied = await verifierPied(page);
    const bas = await pied.evaluate((e) => e.getBoundingClientRect().bottom);
    expect(Math.abs(bas - 800)).toBeLessThanOrEqual(0.5);
    expect(await page.evaluate(() => document.documentElement.scrollHeight)).toBe(800);
  };
  await expect(titre(page, PROPOSITION)).toBeVisible();
  await piedEnBas();
  await expect(page.locator('dl > div').first()).toHaveText('Dernière versionaucune');
  await expect(page.locator('.carte')).toContainText(
    /Ce que contient déjà \.kabiri\/factory\/ sera mis de côté dans \.kabiri\/avant-import-[\d-]+\/, rien n'est effacé\./,
  );

  await bouton(page, 'Importer').click();
  await expect(page.getByRole('alert')).toHaveText(
    `L'import n'a pas abouti\u00a0: le lien ../project/${lien} mène hors du dossier qui contient project/ et ton code. Remplace-le par le vrai fichier ou dossier, puis réessaie. Rien n'a été gardé.`,
  );
  await expect(bouton(page, 'Importer')).toBeEnabled();
  await expect(bouton(page, 'Pas maintenant')).toBeEnabled();
  await piedEnBas();
  await page.setViewportSize({ width: 390, height: 800 });
  await expect(page.getByRole('alert')).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);

  await bouton(page, 'Pas maintenant').click();
  await expect(titre(page, 'Import remis à plus tard')).toBeVisible();
  await expect(
    page.getByText(
      "Rien n'a été copié. Relance kabiri dans ce dossier pour retrouver cette proposition.",
    ),
  ).toBeVisible();
  // Il ne reste que le thème, hors de la carte.
  await expect(page.locator('.carte button')).toHaveCount(0);
  await expect(page.getByRole('navigation')).toHaveCount(0);
});
