// Le panneau d'un ticket dans « Analyse », la lecture de l'analyse et son arrêt (V-010, V-013), de
// la page au serveur avec le faux claude (P-023).
import { existsSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import {
  bouton,
  boutonsDe,
  contenuKanban,
  lancerTraitement,
  occuperLAnalyse,
} from './aides.js';

let kabiri;
test.afterEach(() => kabiri?.arreter());

const ANALYSES = 'faux-analyses';
const RAISON = 'Le journal se lit seulement pendant que la session tourne.';
const SANS_COMMIT = 'Faite sans aucun commit dans le projet.';
const arret = (id) =>
  `Arrêter le ticket #${id} ? Il ira dans «\u00a0À trier\u00a0» et ne repartira pas seul. Kabiri continue avec les autres tickets.`;
const illisible = (cause) =>
  `Impossible de lire l'analyse : ${cause}. Referme « Lire l'analyse », puis rouvre-la.`;

// La sortie d'une session d'analyse.
const rendu = (result, plus) => JSON.stringify({ is_error: false, result, ...plus });

const colonne = (page, nom) => page.getByRole('region', { name: nom, exact: true });
const carte = (page, nom, id) => colonne(page, nom).locator(`.ticket[data-id="${id}"]`);

function lieux(page) {
  const panneau = page.getByRole('dialog');
  const bloc = panneau.locator('details.analyse');
  return {
    panneau,
    titre: panneau.getByRole('heading', { level: 1 }),
    sousTitre: panneau.locator('.tete .doux'),
    fermer: bouton(panneau, 'Fermer'),
    lire: bouton(panneau, 'Lire le journal'),
    arreter: panneau.getByRole('button', { name: /^Arrêt/ }),
    bloc,
    resume: bloc.locator('summary'),
    // Le dernier élément du panneau, la pile des toasts mise à part.
    dernier: panneau.locator(':scope > :not(.toasts)').last(),
  };
}

// Ouvre le bloc et attend le texte, précédé de son commit.
async function deplier(page, texte) {
  const { bloc, resume, dernier } = lieux(page);
  await expect(resume).toHaveText("Lire l'analyse");
  await expect(bloc).toHaveJSProperty('open', false);
  await expect(dernier).toHaveClass('analyse');
  await resume.click();
  await expect(bloc.locator('.aide')).toHaveText(SANS_COMMIT);
  await expect(bloc.locator('.texte-md')).toContainText(texte);
}

// Le processus noté par la session de ce rang (d'analyse, sauf `sous`) tourne encore.
const vivant = (rang, nom, sous = ANALYSES) =>
  existsSync(`/proc/${readFileSync(kabiri.session(rang, nom, sous), 'utf8').trim()}`);
const questions = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'))
    .questions ?? [];

test('REQ079_AC1_AC4_AC5_AC7_AC8_AC12 REQ045_AC20_AC21 : suivre des analyses, les lire et les arrêter (P-023)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, 'Importer une recette');
  const soumettre = (titre) => kabiri.kanban(['soumettre', 'prêt'], titre);
  const analyse = (rang) => kabiri.attendreSession(rang, ANALYSES);
  await occuperLAnalyse(kabiri, () => soumettre('Copier la liste'));
  for (const titre of ['Exporter en PDF', 'Convertir les mesures', 'Noter une recette']) {
    soumettre(titre);
  }
  await page.goto(kabiri.adresse);
  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  const l = lieux(page);
  const { panneau, fermer, lire } = l;
  const note = panneau.locator('.note');
  const avis = panneau.locator('.avis');
  const fermerLe = async () => {
    await fermer.click();
    await expect(panneau).toHaveCount(0);
  };

  // En cours.
  await expect(carte(page, 'Analyse', 2)).toContainText('Analyse en cours');
  await carte(page, 'Analyse', 2).click();
  await expect(l.titre).toHaveText('Copier la liste');
  await expect(l.sousTitre).toHaveText('Ticket #2 · Analyse');
  await expect(panneau.locator('.pastille-s')).toHaveText('Analyse en cours');
  await expect(note).toHaveText(
    'Une session lit le code et prépare le développement, sans rien modifier.',
  );
  await expect(panneau.locator('input, textarea, select')).toHaveCount(0);
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Lire le journal',
    'Arrêter et remettre à trier',
  ]);
  await expect(lire).toBeEnabled();
  await expect(l.bloc).toHaveCount(0);
  await fermerLe();

  // #2 finit, #3 échoue, #4 pose une question : la page suit sans recharger.
  kabiri.finir(1, rendu('## Voie\n\nDirecte, pour copier.', { total_cost_usd: 0.35 }), ANALYSES);
  await expect(carte(page, 'Analyse', 2)).toContainText('Analyse terminée');
  await expect(carte(page, 'Analyse', 2)).toContainText('Analyse : 0,35 $');
  await analyse(2);
  kabiri.finir(2, '{"is_error": true, "result": "", "total_cost_usd": 0.1}', ANALYSES);
  await expect(carte(page, 'Analyse', 3)).toContainText('Analyse échouée');
  await analyse(3);
  kabiri.demander('analyse-4', 'AskUserQuestion', {
    questions: [{ question: 'Garder les mesures ?', options: [{ label: 'Oui' }, { label: 'Non' }] }],
  });
  await expect(carte(page, 'Analyse', 4)).toContainText('Attend ta réponse');

  // Terminée : coût, pas de journal, l'analyse à déplier.
  await carte(page, 'Analyse', 2).click();
  await expect(panneau.locator('.rang')).toHaveText("Analyse terminéeCoût de l'analyse : 0,35 $");
  await expect(note).toHaveText('Le ticket sera développé à son tour.');
  await expect(boutonsDe(panneau)).toHaveText(['Fermer', 'Arrêter et remettre à trier']);
  await deplier(page, 'Directe, pour copier.');
  await fermerLe();

  // Échouée : la cause, et un journal désactivé avec sa raison.
  await carte(page, 'Analyse', 3).click();
  await expect(avis).toHaveText(
    "Analyse échouée. La session s'est coupée. Le ticket sera développé quand même.",
  );
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Lire le journal',
    'Arrêter et remettre à trier',
  ]);
  await expect(note).toHaveText("Coût de l'analyse : 0,10 $");
  await expect(lire).toBeDisabled();
  await expect(lire).toHaveAccessibleDescription(RAISON);
  await expect(l.bloc).toHaveCount(0);
  await fermerLe();

  // Une question attend.
  await carte(page, 'Analyse', 4).click();
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Répondre : Garder les mesures ?',
    'Lire le journal',
    'Arrêter et remettre à trier',
  ]);
  await expect(bouton(panneau, 'Répondre : Garder les mesures ?')).toHaveClass('bouton fort');
  await fermerLe();

  // Arrêter #2 : refuser ne change rien ; accepter le remet en tête de « À trier ».
  soumettre('Traduire une recette');
  kabiri.kanban(['soumettre', 'à-trier'], 'Une autre idée');
  await carte(page, 'Analyse', 2).click();
  const demandes = [];
  let accepter = false;
  page.on('dialog', (d) => {
    demandes.push(d.message());
    return accepter ? d.accept() : d.dismiss();
  });
  const envois = [];
  let envoyer;
  const retenu = new Promise((resoudre) => {
    envoyer = resoudre;
  });
  await page.route('**/api/kanban', async (route) => {
    envois.push(route.request().postDataJSON());
    await retenu;
    await route.continue();
  });
  await l.arreter.click();
  expect(demandes).toEqual([arret(2)]);
  expect(envois).toEqual([]);
  await expect(panneau).toBeVisible();
  expect(kabiri.ticket(2).statut).toBe('analyse');
  accepter = true;
  await l.arreter.click();
  await expect(l.arreter).toHaveText('Arrêt en cours…');
  await expect(l.arreter).toBeDisabled();
  envoyer();
  await expect(panneau).toHaveCount(0);
  expect(envois).toEqual([{ action: 'arreter-l-analyse', id: 2 }]);
  await page.unroute('**/api/kanban');
  await expect(colonne(page, 'À trier').locator('.ticket:not(.modele)').first()).toHaveAttribute(
    'data-id',
    '2',
  );
  await expect(carte(page, 'À trier', 2)).toBeFocused();
  await expect(carte(page, 'À trier', 2)).toContainText('Non réalisé : arrêté à ta demande');
  await expect(page.getByText(/En pause\./)).toHaveCount(0);
  // Le développement et l'analyse de #4 continuent.
  await expect(carte(page, 'Développement', 1)).toBeVisible();
  expect([vivant(1, 'pid', 'sessions'), vivant(3, 'pid')]).toEqual([true, true]);
  await expect(carte(page, 'Analyse', 4)).toContainText('Analyse en cours');

  // Revenu dans « À trier », son analyse se lit toujours.
  await carte(page, 'À trier', 2).click();
  await expect(panneau.getByLabel('Demande')).toHaveValue('Copier la liste');
  await deplier(page, 'Directe, pour copier.');
  await fermerLe();

  // #1 finit : #3 se développe malgré son échec, puis finit à son tour.
  kabiri.kanban(['fait', '1']);
  kabiri.finir(1, '{"is_error": false, "result": "fait"}');
  await kabiri.attendreSession(2);
  await expect(carte(page, 'Développement', 3)).toBeVisible();
  kabiri.kanban(['fait', '3']);
  kabiri.finir(2, '{"is_error": false, "result": "fait"}');
  const faite = (titre) => colonne(page, 'Fait').locator('.ticket', { hasText: titre });
  await expect(faite('Exporter en PDF')).toBeVisible();

  // Le journal de l'analyse de #4, qui passe dans « Développement » pendant sa lecture.
  const message = (texte) => ({
    type: 'assistant',
    timestamp: '2026-12-25T14:20:51Z',
    message: { content: [{ type: 'text', text: texte }] },
  });
  kabiri.transcrire(3, [message('je lis les mesures')], { sous: ANALYSES });
  await carte(page, 'Analyse', 4).click();
  await lire.click();
  await expect(l.titre).toHaveText("Journal de l'analyse #4");
  const agents = panneau.getByRole('navigation').getByRole('button');
  await expect(agents).toHaveText([/^Session principaleEn cours/]);
  const entrees = panneau.locator('.entree');
  await expect(entrees).toHaveText([/je lis les mesures/]);
  kabiri.transcrire(3, [message('je propose des tâches')], { sous: ANALYSES });
  await expect(entrees).toHaveText([/je lis les mesures/, /je propose des tâches/]);
  kabiri.finir(3, rendu('Convertir par personne.'), ANALYSES);
  await kabiri.attendreSession(3);
  kabiri.transcrire(3, [message('je développe')]);
  await expect(panneau.getByRole('status').filter({ hasText: 'La session est' })).toContainText(
    'La session est terminée.',
  );
  await expect(l.titre).toHaveText("Journal de l'analyse #4");
  await expect(entrees).toHaveText([/je lis les mesures/, /je propose des tâches/]);
  await fermerLe();

  // Dans « Développement ».
  await carte(page, 'Développement', 4).click();
  await deplier(page, 'Convertir par personne.');
  await fermerLe();

  // #5, échouée, s'arrête aussi.
  await analyse(4);
  kabiri.finir(4, '{"is_error": true, "result": ""}', ANALYSES);
  await expect(carte(page, 'Analyse', 5)).toContainText('Analyse échouée');
  await carte(page, 'Analyse', 5).click();
  await l.arreter.click();
  await expect(panneau).toHaveCount(0);
  await expect(carte(page, 'À trier', 5)).toContainText('Non réalisé : arrêté à ta demande');

  // #6, en cours avec une question, s'arrête avec sa session ; #8 s'analyse aussitôt.
  await analyse(5);
  soumettre('Imprimer une fiche');
  kabiri.demander('analyse-6', 'AskUserQuestion', {
    questions: [{ question: 'Quelle langue ?', options: [{ label: 'Anglais' }, { label: 'Italien' }] }],
  });
  await expect(carte(page, 'Analyse', 6)).toContainText('Attend ta réponse');
  expect([vivant(5, 'pid'), vivant(5, 'enfant')]).toEqual([true, true]);
  await carte(page, 'Analyse', 6).click();
  await l.arreter.click();
  await expect(panneau).toHaveCount(0);
  await expect(carte(page, 'À trier', 6)).toContainText('Non réalisé : arrêté à ta demande');
  await expect.poll(() => [vivant(5, 'pid'), vivant(5, 'enfant')]).toEqual([false, false]);
  expect(questions()).toEqual([]);
  await analyse(6);
  await expect(carte(page, 'Analyse', 8)).toContainText('Analyse en cours');
  await expect(carte(page, 'Développement', 4)).toBeVisible();
  expect(vivant(3, 'pid', 'sessions')).toBe(true);
  await expect(page.getByText(/En pause\./)).toHaveCount(0);
  // Aucun arrêté ne repart seul.
  for (const id of [2, 5, 6]) expect(kabiri.ticket(id).statut).toBe('à-trier');

  // Écrits à la main, pendant que la seule place est prise : une analyse coupée, une finie sans
  // coût connu, un ticket revenu dans « Prêt » et un ticket fait sans bilan.
  const kanban = JSON.parse(
    readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'),
  );
  const [modele] = kanban.tickets;
  const ajoute = (id, statut, etat) => ({
    ...modele,
    id,
    statut,
    titre: `Ticket ${id}`,
    texte: `Ticket ${id}`,
    cause: null,
    commande: null,
    pret: new Date().toISOString().replace(/\.\d+Z$/, 'Z'),
    analyse: { etat, cause: null, cout: null },
  });
  for (const id of [10, 12]) kabiri.ecrire(`analyses/${id}.md`, `Commit: aucun\n\nDéjà étudié ${id}.`);
  kabiri.ecrire(
    'factory/suivis/kanban.json',
    contenuKanban([
      ...kanban.tickets,
      ajoute(9, 'analyse', 'interrompue'),
      ajoute(10, 'prêt', 'terminée'),
      ajoute(11, 'analyse', 'terminée'),
      ajoute(12, 'fait', 'terminée'),
    ]),
  );
  await carte(page, 'Analyse', 9).click();
  await expect(avis).toHaveText(
    'Analyse interrompue. Elle recommencera en premier, dans une nouvelle session.',
  );
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Lire le journal',
    'Arrêter et remettre à trier',
  ]);
  await expect(lire).toBeDisabled();
  await expect(lire).toHaveAccessibleDescription(RAISON);
  await expect(l.bloc).toHaveCount(0);
  await fermerLe();
  await carte(page, 'Analyse', 11).click();
  // Coût inconnu : rien à sa place.
  await expect(panneau.locator('.rang')).toHaveText('Analyse terminée');
  await fermerLe();
  await carte(page, 'Prêt', 10).click();
  await expect(panneau.getByLabel('Demande')).toHaveValue('Ticket 10');
  await deplier(page, 'Déjà étudié 10.');
  await fermerLe();
  await carte(page, 'Fait', 12).click();
  await expect(l.sousTitre).toHaveText('Fait');
  await deplier(page, 'Déjà étudié 12.');
  await fermerLe();
  // #4 finit : fait, avec son bilan.
  kabiri.kanban(['fait', '4']);
  kabiri.finir(3, '{"is_error": false, "result": "fait"}');
  await faite('Convertir les mesures').click();
  await expect(bouton(panneau, 'Voir tout le détail')).toBeVisible();
  await deplier(page, 'Convertir par personne.');
  await fermerLe();

  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});

test('REQ079_AC6_AC11_AC13 : arrêt refusé une fois en développement, analyse illisible puis relue', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, 'Importer une recette');
  await occuperLAnalyse(kabiri, () => kabiri.kanban(['soumettre', 'prêt'], 'Copier la liste'));
  await page.goto(kabiri.adresse);
  const l = lieux(page);
  const { panneau, fermer } = l;
  await carte(page, 'Analyse', 2).click();
  await expect(l.arreter).toBeVisible();
  // Pendant que le panneau est ouvert, #2 passe dans « Développement ».
  kabiri.kanban(['fait', '1']);
  kabiri.finir(1, '{"is_error": false, "result": "fait"}');
  kabiri.finir(1, rendu('Directe.'), ANALYSES);
  await kabiri.attendreSession(2);
  page.on('dialog', (d) => d.accept());
  await l.arreter.click();
  await expect(panneau.getByRole('alert')).toHaveText(
    "Le ticket #2 n'est plus dans « Analyse » : rien n'a changé. Ferme ce panneau pour voir où il en est.",
  );
  // Au-dessus des boutons, le panneau reste ouvert et ses boutons actifs.
  await expect(panneau.locator('.erreur + .actions')).toBeVisible();
  await expect(l.arreter).toHaveText('Arrêter et remettre à trier');
  await expect(l.arreter).toBeEnabled();
  expect(kabiri.ticket(2).statut).toBe('en-cours');
  expect(vivant(2, 'pid', 'sessions')).toBe(true);
  await fermer.click();

  // Fichier effacé, puis remis : rouvrir le bloc réessaie.
  const fichier = join(kabiri.dossier, '.kabiri/analyses/2.md');
  const contenu = readFileSync(fichier, 'utf8');
  rmSync(fichier);
  await carte(page, 'Développement', 2).click();
  await l.resume.click();
  const alerte = l.bloc.getByRole('alert');
  await expect(alerte).toHaveText(illisible('le fichier .kabiri/analyses/2.md est introuvable'));
  kabiri.ecrire('analyses/2.md', contenu);
  await l.resume.click();
  await expect(l.bloc).toHaveJSProperty('open', false);
  await l.resume.click();
  await expect(l.bloc.locator('.texte-md')).toHaveText('Directe.');
  await expect(alerte).toHaveCount(0);
  await fermer.click();

  // Kabiri arrêté : le bloc est là, et dit pourquoi il ne lit pas.
  await kabiri.couper();
  await expect(page.getByText('Kabiri est arrêté.')).toBeVisible();
  await carte(page, 'Développement', 2).click();
  await l.resume.click();
  await expect(alerte).toHaveText(illisible('Kabiri ne répond pas'));
});
