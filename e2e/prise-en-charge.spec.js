// V-003 — la prise en charge d'un projet existant, depuis la carte de l'onglet Atelier.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, contenuKanban, lancerKabiri } from './aides.js';

const TITRE = 'Prendre en charge ce projet\u00a0?';
const INTERROMPUE = 'Prise en charge interrompue';
const PREPARATION = 'Écris CARTE.md, puis traite la duplication.';

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
});
test.afterEach(() => kabiri?.arreter());

const git = (...args) =>
  execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', ...args], {
    cwd: kabiri.dossier,
  });
const ecrire = (nom, texte = '') => writeFileSync(join(kabiri.dossier, nom), texte);
const retirer = (...noms) => {
  for (const nom of noms) rmSync(join(kabiri.dossier, nom));
};
// Un dépôt avec un commit, que la mémoire de Kabiri ignore d'elle-même.
function avecDuCode() {
  git('init', '--quiet');
  ecrire('main.js', 'export {};\n');
  git('add', 'main.js');
  git('commit', '--quiet', '-m', 'socle');
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
}

const titre = (page, name) => page.getByRole('heading', { name });
const onglet = (page, name) => page.getByRole('navigation', { name: 'Vues' }).getByRole('link', { name });
const chiffre = (page, libelle) =>
  page.locator('dl.chiffres > div').filter({ has: page.getByText(libelle, { exact: true }) }).locator('dd');
const sansDefilement = (page) =>
  page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);

test('REQ039_AC1_AC3_AC4_AC5_AC8_AC9_AC11 REQ040_AC6 REQ041_AC6 REQ042_AC1_AC6_AC7 : proposer, lancer, reprendre, finir (P-011)', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 800 });
  avecDuCode();
  await page.goto(kabiri.adresse);

  // La carte, à la place du formulaire d'idée.
  await expect(page).toHaveURL(/#\/atelier$/);
  await expect(titre(page, TITRE)).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Ton idée' })).toHaveCount(0);
  await expect(chiffre(page, 'Commits')).toHaveText('1');
  await expect(chiffre(page, 'Fichiers suivis par git')).toHaveText('1');
  await expect(chiffre(page, 'Dernière version')).toHaveText('aucune');
  await expect(
    page.getByText(
      "Kabiri lira le code, puis lancera l'installation et les tests du projet. Il ne modifiera pas tes fichiers.",
      { exact: true },
    ),
  ).toBeVisible();
  const carte = page.locator('main .carte');
  await expect(carte).toHaveCount(1);
  await expect(carte.getByRole('button')).toHaveCount(1);
  const prendre = bouton(page, 'Prendre en charge');
  await expect(prendre).toBeEnabled();
  expect(await sansDefilement(page)).toBe(true);

  // Le bouton garde le focus quand la carte se redessine.
  await prendre.focus();
  git('commit', '--quiet', '--allow-empty', '-m', 'deux');
  await expect(chiffre(page, 'Commits')).toHaveText('2');
  await expect(prendre).toBeFocused();
  // Il le reprend quand un fichier, qui le désactive, est retiré.
  ecrire('passant.js');
  await expect(prendre).toBeDisabled();
  retirer('passant.js');
  await expect(prendre).toBeEnabled();
  await expect(prendre).toBeFocused();

  // Une autre commande : le bouton attend, sa raison dessous.
  kabiri.ecrire('factory/suivis/suivi.json', {
    commande: 'review',
    statut: 'en-cours',
    debut: '2026-01-02T10:00:00Z',
  });
  await expect(prendre).toBeDisabled();
  await expect(prendre).toHaveAccessibleDescription(
    'Une commande est en cours. La prise en charge pourra commencer quand elle sera finie.',
  );
  rmSync(join(kabiri.dossier, '.kabiri/factory/suivis/suivi.json'));
  await expect(prendre).toBeEnabled();

  // Des fichiers non commités : le bouton attend, la raison et la liste le décrivent.
  ecrire('seul.js');
  await expect(prendre).toHaveAccessibleDescription(
    /^1 fichier n'est pas commité\. Commite-le ou retire-le.*seul\.js$/,
  );
  retirer('seul.js');
  const non = ['export.js', 'notes.txt', `${'tres-long-'.repeat(8)}nom.js`];
  for (const nom of non) ecrire(nom);
  await expect(prendre).toBeDisabled();
  const raison =
    '3 fichiers ne sont pas commités. Commite-les ou retire-les\u00a0: le bouton redeviendra actif tout seul.';
  await expect(page.getByText(raison, { exact: true })).toBeVisible();
  const fichiers = page.locator('.fichiers li');
  await expect(fichiers).toHaveText(non);
  for (const texte of [raison, ...non]) {
    await expect(prendre).toHaveAccessibleDescription(new RegExp(texte.replaceAll('.', '\\.')));
  }
  expect(await sansDefilement(page)).toBe(true);

  // Au-delà de cinq : les cinq premiers, puis le compte des autres.
  const plus = Array.from({ length: 14 }, (_, i) => `z${String(i).padStart(2, '0')}`);
  for (const nom of plus) ecrire(nom);
  await expect(fichiers).toHaveText([...non, 'z00', 'z01', 'et 12 autres']);

  // Retirés : le bouton redevient actif sans recharger.
  retirer(...non, ...plus);
  await expect(prendre).toBeEnabled();
  await expect(fichiers).toHaveCount(0);
  await expect(prendre).not.toHaveAttribute('aria-describedby');

  // Le clic lance `adopt`, puis l'onglet « Développement ».
  await prendre.click();
  await expect(page).toHaveURL(/#\/en-cours$/);
  await expect(onglet(page, 'Développement')).toHaveAttribute('aria-current', 'page');
  await kabiri.attendreSession(1);
  expect(readFileSync(kabiri.session(1, 'entree'), 'utf8').trim()).toBe('/factory:adopt');
  await onglet(page, 'Atelier').click();
  await expect(titre(page, 'Prise en charge en cours')).toBeVisible();
  await expect(
    page.getByText(
      "Kabiri lit le code et lance les tests du projet. L'atelier s'ouvrira quand il aura fini.",
      { exact: true },
    ),
  ).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Ton idée' })).toHaveCount(0);
  await expect(bouton(page, 'Construire')).toHaveCount(0);
  await bouton(page, "Voir l'avancement").click();
  await expect(page).toHaveURL(/#\/en-cours$/);
  await expect(onglet(page, 'Développement')).toHaveAttribute('aria-current', 'page');
  await onglet(page, 'Atelier').click();

  // La session échoue : la cause, et de quoi reprendre.
  kabiri.finir(1, '{"is_error": true, "result": "limite d\'usage atteinte."}');
  await expect(titre(page, INTERROMPUE)).toBeVisible();
  await expect(
    page.getByText("La session s'est coupée : limite d'usage atteinte.", { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByText("Ce qui est déjà fait est gardé. Kabiri reprendra là où il s'est arrêté.", {
      exact: true,
    }),
  ).toBeVisible();
  const reprendre = bouton(page, 'Reprendre la prise en charge');
  await expect(reprendre).toBeEnabled();

  // Un fichier suivi modifié bloque la reprise, sans recharger.
  ecrire('main.js', 'export const a = 1;\n');
  await expect(reprendre).toBeDisabled();
  const modifie =
    '1 fichier est modifié. Commite-le ou annule son changement\u00a0: le bouton redeviendra actif tout seul.';
  await expect(page.getByText(modifie, { exact: true })).toBeVisible();
  await expect(fichiers).toHaveText(['main.js']);
  await expect(reprendre).toHaveAccessibleDescription(/1 fichier est modifié\..*main\.js/);
  ecrire('main.js', 'export {};\n');
  await expect(reprendre).toBeEnabled();

  await reprendre.click();
  await expect(page).toHaveURL(/#\/en-cours$/);
  await expect(onglet(page, 'Développement')).toHaveAttribute('aria-current', 'page');
  await kabiri.attendreSession(2);
  await onglet(page, 'Atelier').click();

  // La commande fait sa clôture : l'onglet ouvert ne change pas.
  for (const [nom, texte] of [
    ['plan.md', 'Produit: recettes\nOrigine: code existant\n'],
    ['spec.md', '# Spec\n'],
    ['preparation.md', PREPARATION],
    ['prise-en-charge.tsv', 'lancé\ntesté\nfini\n'],
  ]) {
    kabiri.ecrire(`factory/${nom}`, texte);
  }
  git('tag', 'v0.1.0');
  kabiri.finir(2, '{"is_error": false, "result": "fini"}');
  await expect(titre(page, 'Que veux-tu changer\u00a0?')).toBeVisible();
  await expect(page).toHaveURL(/#\/atelier$/);
  await page.goto(kabiri.adresse);
  await expect(onglet(page, 'Kanban')).toHaveAttribute('aria-current', 'page');
  await expect(page.locator('.col-k[data-col="à-trier"]')).toContainText('Préparer le projet');
});

test('REQ039_AC10 : une demande refusée dit sa raison dans la carte, sans changer d’onglet', async ({
  page,
}) => {
  avecDuCode();
  // Le fichier naît juste avant l'envoi : la page ne le sait pas encore.
  await page.route('**/api/kanban', async (route) => {
    ecrire('neuf.js');
    await route.continue();
  });
  await page.goto(kabiri.adresse);
  await bouton(page, 'Prendre en charge').click();
  const refus = page.locator('main .carte').getByRole('alert');
  await expect(refus).toHaveText(
    "La prise en charge n'a pas démarré : des fichiers ne sont pas commités. Commite-les ou retire-les, puis réessaie.",
  );
  // La carte se redessine avec le fichier : le refus reste.
  await expect(page.locator('.fichiers li')).toHaveText(['neuf.js']);
  await expect(refus).toBeVisible();
  await expect(page).toHaveURL(/#\/atelier$/);
  await expect(onglet(page, 'Atelier')).toHaveAttribute('aria-current', 'page');

  // Commande close sans tag : la reprise ne refait que les vérifications, et reste sur place.
  await page.unroute('**/api/kanban');
  retirer('neuf.js');
  // Les fichiers réglés, le refus n'a plus lieu d'être.
  await expect(bouton(page, 'Prendre en charge')).toBeEnabled();
  await expect(refus).toHaveCount(0);
  await bouton(page, 'Prendre en charge').click();
  await kabiri.attendreSession(1);
  kabiri.ecrire('factory/prise-en-charge.tsv', 'fini\n');
  kabiri.finir(1, '{"is_error": false, "result": "fini"}');
  await page.goto(`${kabiri.adresse}/#/atelier`);
  await expect(titre(page, INTERROMPUE)).toBeVisible();
  const reponse = page.waitForResponse('**/api/kanban');
  await bouton(page, 'Reprendre la prise en charge').click();
  expect((await (await reponse).json()).atelier.prise_en_charge.etat).toBe('interrompue');
  await expect(bouton(page, 'Reprendre la prise en charge')).toBeEnabled();
  await expect(page).toHaveURL(/#\/atelier$/);
});

test('REQ040_AC7_AC8 REQ042_AC8 : les avis de la prise en charge, sa question et son interruption', async ({
  page,
}) => {
  avecDuCode();
  await page.goto(kabiri.adresse);
  const avis = page.locator('main .avis');
  const ouvrir = bouton(page, "Ouvrir l'Atelier");

  // Proposée, « Prêt » vide : rien à dire. Avec un ticket, le Kanban dit pourquoi il attend.
  await onglet(page, 'Kanban').click();
  await expect(page.locator('.col-k[data-col="prêt"]')).toBeVisible();
  await expect(avis).toHaveCount(0);
  kabiri.kanban(['soumettre', 'prêt'], 'Copier la liste');
  await expect(avis).toHaveText(
    "Projet pas encore pris en charge. Les tickets attendent que tu la lances dans l'Atelier.Ouvrir l'Atelier",
  );
  await onglet(page, 'Développement').click();
  await expect(avis).toHaveCount(0);
  await onglet(page, 'Kanban').click();
  await ouvrir.click();
  await expect(page).toHaveURL(/#\/atelier$/);

  // En cours : le Kanban le dit, sans bouton.
  await bouton(page, 'Prendre en charge').click();
  await kabiri.attendreSession(1);
  await onglet(page, 'Kanban').click();
  await expect(avis).toHaveText(
    'Prise en charge en cours. Les tickets attendent sa fin.',
  );
  await expect(avis.getByRole('button')).toHaveCount(0);

  // Sa question s'affiche dans tous les onglets, Atelier compris.
  kabiri.demander('prise-en-charge', 'AskUserQuestion', {
    questions: [{ question: 'Quelle version de départ ?', options: [{ label: 'v0.1.0' }] }],
  });
  const demande = avis.filter({ hasText: 'te pose une question' });
  const vues = page.getByRole('navigation', { name: 'Vues' }).getByRole('link');
  await expect(demande).toBeVisible();
  for (const vue of await vues.all()) {
    await vue.click();
    await expect(vue).toHaveAttribute('aria-current', 'page');
    await expect(demande).toHaveText(
      'La prise en charge te pose une question. Quelle version de départ ?Répondre',
    );
  }
  await onglet(page, 'Atelier').click();
  await demande.getByRole('button', { name: 'Répondre', exact: true }).click();
  const panneau = page.getByRole('dialog');
  await expect(panneau.getByText('Prise en charge · recettes', { exact: true })).toBeVisible();
  await expect(page).toHaveURL(/#\/atelier$/);
  await panneau.getByRole('button', { name: 'Fermer', exact: true }).click();

  // Interrompue, « Prêt » vide : le Kanban et « Développement » le disent, avec la cause.
  kabiri.finir(1, '{"is_error": true, "result": "limite d\'usage atteinte."}');
  await expect(titre(page, INTERROMPUE)).toBeVisible();
  await expect(avis).toHaveCount(0);
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban());
  const interrompue =
    "Prise en charge interrompue. La session s'est coupée\u00a0: limite d'usage atteinte. Rien ne reprend sans toi.Ouvrir l'Atelier";
  for (const vue of ['Kanban', 'Développement']) {
    await onglet(page, vue).click();
    await expect(avis).toHaveText(interrompue);
    await expect(page.locator('.col-k[data-col="prêt"] .ticket')).toHaveCount(0);
    await ouvrir.click();
    await expect(page).toHaveURL(/#\/atelier$/);
  }

  // Kabiri arrêté : « Ouvrir l'Atelier » ne modifie rien, il reste actif.
  await onglet(page, 'Kanban').click();
  await kabiri.couper();
  await expect(avis.filter({ hasText: 'Kabiri est arrêté.' })).toBeVisible();
  await expect(ouvrir).toBeEnabled();
  await ouvrir.click();
  await expect(page).toHaveURL(/#\/atelier$/);
});
