// V-010 — créer un ticket à partir d'un modèle (REQ-049, P-015).
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, contenuKanban, lancerKabiri } from './aides.js';

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban());
});
test.afterEach(() => kabiri?.arreter());

const tickets = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'))
    .tickets;
const modele = (nom, titre, texte, parametres = {}) => ({
  nom,
  titre,
  texte,
  parametres: Object.entries(parametres).map(([p, type]) => ({ nom: p, type })),
});
const poserModeles = (...modeles) => kabiri.ecrire('modeles.json', JSON.stringify({ modeles }));

const LONG_NOM = 'p'.repeat(60);
const TITRE = 'Importer les recettes de ${site}';
const TEXTE = [
  "Ajoute l'import des recettes du site ${site}.",
  'Pas plus de ${recettes_max} recettes par import.',
  'À finir avant le ${date_limite}.',
  'Points à surveiller : ${remarques}',
].join('\n');
const SITE = modele('Importer un site', TITRE, TEXTE, {
  site: 'court',
  recettes_max: 'nombre',
  date_limite: 'date',
  remarques: 'long',
});
const BUG = modele('Corriger un bug', '', 'Corrige le bug de ${ecran}.', { ecran: 'court' });
const MAJ = modele('Mettre à jour les bibliothèques', '', `Mets à jour \${${LONG_NOM}}.`, {
  [LONG_NOM]: 'court',
});

const dialogue = (page) => page.getByRole('dialog', { name: 'Nouveau ticket' });
const liste = (p) => p.getByRole('combobox', { name: 'Modèle', exact: true });
const champ = (p, nom) => p.getByRole('textbox', { name: nom, exact: true });
const demandeLibre = (p) => champ(p, 'Que veux-tu ?');
const titreLibre = (p) => champ(p, 'Titre');
const texteDuModele = (p) => p.locator('pre.modele-texte');
const enErreur = async (saisie, message) => {
  await expect(saisie).toHaveAttribute('aria-invalid', 'true');
  await expect(saisie.locator('..').getByRole('alert')).toHaveText(message);
};

// Atteint `cible` avec la seule touche Tab, ou Maj+Tab.
async function tabuler(page, cible, touche = 'Tab') {
  for (let i = 0; i < 40; i++) {
    if (await cible.evaluate((e) => e === document.activeElement)) return;
    await page.keyboard.press(touche);
  }
  await expect(cible).toBeFocused();
}
const remonter = (page, cible) => tabuler(page, cible, 'Shift+Tab');

test('REQ049_AC1_AC2_AC3_AC5_AC7_AC9_AC11_AC12_AC14_REQ048_AC7 : un ticket à partir d’un modèle, au clavier (P-015)', async ({
  page,
}) => {
  poserModeles(MAJ, SITE, BUG);
  await page.goto(`${kabiri.adresse}/#/`);
  const nouveau = bouton(page, 'Nouveau ticket');
  await expect(nouveau).toBeVisible();
  await tabuler(page, nouveau);
  await page.keyboard.press('Enter');
  const p = dialogue(page);
  const creer = bouton(p, 'Créer le ticket');

  // « Type de ticket », puis « Modèle » : « Sans modèle » d'abord, le focus sur la demande.
  const types = p.getByRole('group', { name: 'Type de ticket' });
  await expect(types.getByRole('radio')).toHaveCount(4);
  for (const [i, nom] of ['Demande', 'Revue', 'Audit de sécurité', 'Livraison'].entries()) {
    await expect(types.getByRole('radio').nth(i)).toHaveAccessibleName(new RegExp(`^${nom}`));
  }
  await expect(liste(p).locator('option')).toHaveText([
    'Sans modèle',
    'Corriger un bug',
    'Importer un site',
    'Mettre à jour les bibliothèques',
  ]);
  await expect(liste(p)).toHaveValue('');
  await expect(demandeLibre(p)).toBeFocused();
  const dessous = await liste(p).boundingBox();
  const groupe = await types.boundingBox();
  expect(dessous.y).toBeGreaterThan(groupe.y + groupe.height);
  // Pour une demande seulement.
  await remonter(page, types.getByRole('radio', { name: /^Demande/ }));
  await page.keyboard.press('ArrowDown');
  await expect(p.getByRole('radio', { name: /^Revue/ })).toBeFocused();
  await expect(liste(p)).toHaveCount(0);
  await page.keyboard.press('ArrowUp');
  await expect(p.getByRole('radio', { name: /^Demande/ })).toBeFocused();

  // Un brouillon sans modèle, puis le modèle choisi : ses champs le remplacent.
  await tabuler(page, demandeLibre(p));
  await page.keyboard.type('Un brouillon');
  await tabuler(page, titreLibre(p));
  await page.keyboard.type('Mon titre');
  await remonter(page, liste(p));
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(liste(p).locator('option:checked')).toHaveText('Importer un site');
  await expect(liste(p)).toBeFocused();
  await expect(demandeLibre(p)).toHaveCount(0);
  await expect(titreLibre(p)).toHaveCount(0);
  await expect(p.locator('.lib')).toHaveText([
    'Modèle',
    'site',
    'recettes_max',
    'date_limite',
    'remarques',
    'Texte du modèle',
  ]);
  const site = champ(p, 'site');
  const max = champ(p, 'recettes_max');
  const date = p.getByLabel('date_limite', { exact: true });
  const remarques = champ(p, 'remarques');
  await expect(site).toHaveJSProperty('type', 'text');
  await expect(max).toHaveJSProperty('type', 'text');
  await expect(max).toHaveAttribute('placeholder', '12 ou -2,5');
  await expect(date).toHaveAttribute('type', 'date');
  await expect(remarques).toHaveJSProperty('tagName', 'TEXTAREA');
  await expect(texteDuModele(p)).toHaveJSProperty('textContent', `${TITRE}\n\n${TEXTE}`);
  await expect(texteDuModele(p).locator('b')).toHaveText(TITRE);
  await expect(texteDuModele(p)).not.toHaveAttribute('contenteditable');
  await expect(p.locator('.note')).toContainText('tu approuveras les maquettes avant tout code');

  // Refusé : chaque champ a son message, le focus va au premier, rien n'est créé.
  await tabuler(page, site);
  await page.keyboard.type('   ');
  await tabuler(page, max);
  await page.keyboard.type('deux cents');
  // Le mois seul : la date est commencée, pas finie.
  await tabuler(page, date);
  await page.keyboard.type('01');
  await tabuler(page, creer);
  await page.keyboard.press('Enter');
  await enErreur(site, 'Remplis « site ».');
  await enErreur(max, '« recettes_max » doit être un nombre, par exemple 12 ou -2,5.');
  await enErreur(date, '« date_limite » doit être une date complète.');
  await enErreur(remarques, 'Remplis « remarques ».');
  await expect(site).toBeFocused();
  await expect(site).toHaveValue('   ');
  await expect(max).toHaveValue('deux cents');
  expect(tickets()).toEqual([]);

  // Corrigé. La saisie de chaque modèle, et le brouillon, se retrouvent.
  await page.keyboard.press('Control+A');
  await page.keyboard.type('cuisine-du-marche.example');
  await tabuler(page, max);
  await page.keyboard.press('Control+A');
  await page.keyboard.type('  -2,5 ');
  await page.keyboard.press('Tab');
  await expect(date).toBeFocused();
  await page.keyboard.type('01152027');
  await expect(date).toHaveValue('2027-01-15');
  await tabuler(page, remarques);
  await page.keyboard.type('Pas de photo.');
  await page.keyboard.press('Enter');
  await page.keyboard.type('${site} $& <b>gras</b>');
  await expect(texteDuModele(p)).toHaveJSProperty('textContent', `${TITRE}\n\n${TEXTE}`);
  await remonter(page, liste(p));
  await page.keyboard.press('Home');
  await expect(liste(p)).toHaveValue('');
  await expect(demandeLibre(p)).toHaveValue('Un brouillon');
  await expect(titreLibre(p)).toHaveValue('Mon titre');
  await expect(site).toHaveCount(0);
  await expect(texteDuModele(p)).toHaveCount(0);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(site).toHaveValue('cuisine-du-marche.example');
  await expect(date).toHaveValue('2027-01-15');
  await expect(remarques).toHaveValue('Pas de photo.\n${site} $& <b>gras</b>');

  await tabuler(page, creer);
  await page.keyboard.press('Enter');
  await expect(p).toHaveCount(0);
  expect(tickets()).toHaveLength(1);
  expect(tickets()[0]).toMatchObject({
    type: 'demande',
    statut: 'à-trier',
    titre: 'Importer les recettes de cuisine-du-marche.example',
    texte: [
      "Ajoute l'import des recettes du site cuisine-du-marche.example.",
      'Pas plus de -2,5 recettes par import.',
      'À finir avant le 2027-01-15.',
      'Points à surveiller : Pas de photo.\n${site} $& <b>gras</b>',
    ].join('\n'),
  });

  // Un modèle sans titre : le ticket en reçoit un comme les autres.
  await tabuler(page, nouveau);
  await page.keyboard.press('Enter');
  await tabuler(page, liste(p), 'Shift+Tab');
  await page.keyboard.press('ArrowDown');
  await tabuler(page, champ(p, 'ecran'));
  await page.keyboard.type('Courses');
  await tabuler(page, creer);
  await page.keyboard.press('Enter');
  await expect(p).toHaveCount(0);
  expect(tickets()[1]).toMatchObject({
    titre: 'Corrige le bug de Courses',
    titre_auto: true,
    texte: 'Corrige le bug de Courses.',
  });

  // Sur téléphone, avec un nom de paramètre de 60 caractères, erreur comprise.
  await page.setViewportSize({ width: 390, height: 844 });
  await tabuler(page, nouveau);
  await page.keyboard.press('Enter');
  await remonter(page, liste(p));
  for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowDown');
  await tabuler(page, creer);
  await page.keyboard.press('Enter');
  await enErreur(champ(p, LONG_NOM), `Remplis « ${LONG_NOM} ».`);
  await expect(champ(p, LONG_NOM)).toBeFocused();
  expect(await p.evaluate((d) => d.scrollWidth - d.clientWidth)).toBe(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  await page.keyboard.press('Escape');
  await expect(p).toHaveCount(0);

  // Modifier le modèle ne change aucun ticket déjà créé.
  await page.setViewportSize({ width: 1280, height: 720 });
  const avant = tickets();
  await page.goto(`${kabiri.adresse}/#/configuration`);
  await bouton(page, 'Modifier le modèle Importer un site').click();
  await champ(page.getByRole('dialog'), 'Demande').fill('Autre texte pour ${site}.');
  await bouton(page, 'Enregistrer le modèle').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(readFileSync(join(kabiri.dossier, '.kabiri/modeles.json'), 'utf8')).toContain(
    'Autre texte',
  );
  expect(tickets()).toEqual(avant);
});

const REVUE = `# Revue — Code non livré

Date : 2026-12-18 · Commit : abc1234
Périmètre : tout
Verdict : livrable avec réserves

## Constats

### Mineure

| ID | Élément | Problème |
| --- | --- | --- |
| C-001 | Textes | Un message peu clair |
`;

test('REQ049_AC6_AC8_AC10 : la liste absente ou illisible, les refus de Kabiri, le ticket sans modèle', async ({
  page,
}) => {
  const p = dialogue(page);
  const creer = bouton(p, 'Créer le ticket');
  const ouvrir = async () => {
    await page.goto(`${kabiri.adresse}/#/`);
    await page.reload();
    await bouton(page, 'Nouveau ticket').click();
  };
  const ordinaire = async (titre, texte) => {
    await demandeLibre(p).fill(texte);
    await titreLibre(p).fill(titre);
    await creer.click();
    await expect(p).toHaveCount(0);
    expect(tickets().at(-1)).toMatchObject({
      type: 'demande',
      statut: 'à-trier',
      titre,
      texte,
    });
  };
  const ILLISIBLE =
    'Tes modèles ne peuvent pas être lus. Le détail est dans « Configuration ».';

  // Aucun modèle : ni liste ni ligne d'aide.
  await ouvrir();
  await expect(demandeLibre(p)).toBeVisible();
  await expect(liste(p)).toHaveCount(0);
  await expect(p).not.toContainText('Tes modèles');
  await ordinaire('Sans aucun modèle', 'Exporter en PDF');

  // Fichier illisible : la ligne remplace la liste, et le ticket se crée.
  kabiri.ecrire('modeles.json', '{');
  await ouvrir();
  await expect(p.locator('p.aide').filter({ hasText: 'Tes modèles' })).toHaveText(ILLISIBLE);
  await expect(liste(p)).toHaveCount(0);
  await ordinaire('Fichier illisible', 'Copier la liste');

  // Une demande reprise d'un constat : ni liste ni ligne.
  poserModeles(
    modele('Long', '${titre}', '${corps}', { titre: 'court', corps: 'long' }),
    modele('Fixe', 'Ranger', 'Range les recettes.'),
  );
  kabiri.ecrire('reviews/revue.md', REVUE);
  await page.goto(`${kabiri.adresse}/#/revues`);
  await page.reload();
  await page.getByRole('button', { name: 'Créer un ticket' }).click();
  const constat = page.getByRole('dialog', { name: 'Créer un ticket' });
  await expect(champ(constat, 'Demande')).toBeVisible();
  await expect(liste(constat)).toHaveCount(0);

  // « Sans modèle » crée le ticket comme avant.
  await ouvrir();
  await expect(liste(p)).toHaveValue('');
  await ordinaire('Avec des modèles', 'Imprimer une recette');

  // Trop long une fois rempli : le message d'un ticket ordinaire, rien n'est créé, la saisie reste.
  await ouvrir();
  await liste(p).selectOption({ label: 'Long' });
  const titre = champ(p, 'titre');
  const corps = champ(p, 'corps');
  const avant = tickets();
  const refus = (message) => expect(p.getByRole('alert').filter({ hasText: message })).toHaveText(message);
  await titre.fill('t'.repeat(81));
  await corps.fill('Court');
  await creer.click();
  await refus('titre trop long : 80 caractères au plus');
  await expect(titre).toHaveValue('t'.repeat(81));
  await titre.fill('Court');
  await corps.fill('c'.repeat(4001));
  await creer.click();
  await refus('demande trop longue : 4 000 caractères au plus');
  await expect(corps).toHaveValue('c'.repeat(4001));
  expect(tickets()).toEqual(avant);

  // Un modèle sans paramètre montre seulement son texte ; modifié ailleurs, il ne change rien ici.
  await liste(p).selectOption({ label: 'Fixe' });
  await expect(p.locator('.lib')).toHaveText(['Modèle', 'Texte du modèle']);
  poserModeles(modele('Fixe', 'Jeter', 'Jette les recettes.'));
  // Une carte écrite ensuite et déjà montrée : la page a relu les modèles aussi.
  const temoin = { ...tickets()[0], id: 99, titre: 'Témoin' };
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban([...tickets(), temoin]));
  await expect(page.locator('.ticket', { hasText: 'Témoin' })).toBeVisible();
  await expect(texteDuModele(p)).toHaveJSProperty('textContent', 'Ranger\n\nRange les recettes.');
  await expect(liste(p).locator('option')).toHaveText(['Sans modèle', 'Fixe', 'Long']);
  await creer.click();
  await expect(p).toHaveCount(0);
  expect(tickets().at(-1)).toMatchObject({ titre: 'Ranger', texte: 'Range les recettes.' });
});
