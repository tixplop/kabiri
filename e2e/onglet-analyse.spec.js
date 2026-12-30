// L'onglet « Analyse » (V-017) : la carte de l'analyse en cours et les tickets de la colonne, de la
// page au serveur avec le faux claude.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { contenuKanban, lancerTraitement, occuperLAnalyse } from './aides.js';

let kabiri;
test.afterEach(() => kabiri?.arreter());

const AUCUNE_EN_COURS =
  "Aucune analyse en cours. La prochaine s'affichera ici, avec son journal.";
const COLONNE_VIDE =
  "Aucune analyse pour l'instant. Elle apparaîtra ici dès que Kabiri analysera une demande mise dans « Prêt ».";

test('REQ081_AC2_AC8_AC10_AC16_AC17 : la carte de l’analyse en cours et les tickets de la colonne', async ({
  page,
  context,
}) => {
  // #1 reste en développement, puis l'analyse de #2 dure : les autres tickets ne bougent pas.
  kabiri = await lancerTraitement(context, 'Importer une recette');
  await occuperLAnalyse(kabiri, () => kabiri.kanban(['soumettre', 'prêt'], 'Convertir les mesures'));
  const lireTickets = () =>
    JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'))
      .tickets;
  const [dev, enCours] = lireTickets();
  const ecrire = (tickets, questions = []) =>
    kabiri.ecrire('factory/suivis/kanban.json', contenuKanban([dev, ...tickets], questions));
  const depuis = (minutes) => ({
    ...enCours,
    analyse: {
      ...enCours.analyse,
      debut: new Date(Date.now() - minutes * 60_000).toISOString(),
    },
  });

  await page.clock.install();
  await page.goto(`${kabiri.adresse}/#/analyse`);
  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  const carte = page.locator('.analyse-en-cours');
  const titreCarte = carte.getByRole('heading', { level: 2 });
  const etat = carte.locator('.rang > *');
  const liste = page.locator('.grille-t');
  const titres = page.locator('.contenu').getByRole('heading', { level: 2, name: /tickets de/ });
  await expect(titreCarte).toHaveText('Convertir les mesures #2');
  // Seul ticket de la colonne : ni titre ni liste.
  await expect(titres).toHaveCount(0);
  await expect(liste).toHaveCount(0);

  const autre = (id, titre, analyse) => ({
    ...enCours,
    id,
    titre,
    analyse: { cause: null, cout: null, ...analyse },
  });
  const finie = autre(3, 'Copier la liste', { etat: 'terminée', cout: 0.35 });
  const echouee = autre(4, 'Exporter en PDF', { etat: 'échouée', cause: "La session s'est coupée" });
  const coupee = autre(5, 'Noter une recette', { etat: 'interrompue' });
  const question = {
    id: 'a',
    analyse: 2,
    date: '2026-01-02T12:00:00Z',
    outil: 'AskUserQuestion',
    entree: { questions: [{ question: 'Garder les mesures ?' }] },
  };
  ecrire([finie, depuis(3), echouee, coupee], [question]);
  await expect(etat).toHaveText(['Analyse en cours', 'depuis 3 min', 'Attend ta réponse']);

  // Les autres tickets de la colonne, dans son ordre, avec leur état et le coût connu.
  await expect(titres).toHaveText('Les autres tickets de « Analyse »');
  await expect(liste.locator('.ticket .t')).toHaveText([
    'Copier la liste',
    'Exporter en PDF',
    'Noter une recette',
  ]);
  const lignes = (id) => liste.locator(`.ticket[data-id="${id}"] > *`);
  await expect(lignes(3)).toHaveText([
    'Copier la liste',
    '#3',
    'Analyse terminée',
    'Analyse : 0,35 $',
  ]);
  await expect(lignes(4)).toHaveText([
    'Exporter en PDF',
    '#4',
    'Analyse échouée',
    "La session s'est coupée. Il sera développé quand même.",
  ]);
  await expect(lignes(5)).toHaveText([
    'Noter une recette',
    '#5',
    'Analyse interrompue',
    'Elle recommencera en premier.',
  ]);

  // La durée avance d'elle-même.
  await page.clock.fastForward('01:00');
  await expect(etat.nth(1)).toHaveText('depuis 4 min');

  // Un clic, ou Entrée, ouvre le panneau du ticket.
  // Le panneau retiré du document, pas seulement fermé : le focus est alors rendu, et ne viendra
  // plus sous la touche Entrée.
  const panneau = page.locator('dialog');
  const titrePanneau = panneau.getByRole('heading', { level: 1 });
  const fermer = panneau.getByRole('button', { name: 'Fermer', exact: true });
  await liste.locator('.ticket[data-id="3"]').click();
  await expect(titrePanneau).toHaveText('Copier la liste');
  await fermer.click();
  await expect(panneau).toHaveCount(0);
  await liste.locator('.ticket[data-id="4"]').press('Enter');
  await expect(titrePanneau).toHaveText('Exporter en PDF');
  await fermer.click();
  await expect(panneau).toHaveCount(0);

  // Sans heure de départ, la durée manque et le reste s'affiche.
  const { debut, ...sansDebut } = enCours.analyse;
  ecrire([{ ...enCours, analyse: sansDebut }, finie], [question]);
  await expect(etat).toHaveText(['Analyse en cours', 'Attend ta réponse']);
  await expect(titreCarte).toHaveText('Convertir les mesures #2');

  // Plus d'analyse en cours : le texte, puis la liste sous son autre titre.
  ecrire([finie, echouee]);
  const texte = page.locator('.contenu p.carte.doux');
  await expect(texte).toHaveText(AUCUNE_EN_COURS);
  await expect(carte).toHaveCount(0);
  await expect(titres).toHaveText('Les tickets de « Analyse »');
  await expect(liste.locator('.ticket .t')).toHaveText(['Copier la liste', 'Exporter en PDF']);

  // Colonne vide : le texte seul.
  ecrire([]);
  await expect(texte).toHaveText(COLONNE_VIDE);
  await expect(titres).toHaveCount(0);
  await expect(liste).toHaveCount(0);
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});
