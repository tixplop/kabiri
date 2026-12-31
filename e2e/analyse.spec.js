// Le panneau d'un ticket dans « Analyse », la lecture de l'analyse et son arrêt (V-010, V-013), de
// la page au serveur avec le faux claude (P-023), et le ticket clos par son analyse (P-025).
import { existsSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import {
  ANALYSES,
  bouton,
  boutonsDe,
  colonne,
  commande,
  confirmationDArret,
  contenuKanban,
  lancerTraitement,
  message,
  occuperLAnalyse,
  rendu,
  choisirTaux,
} from './aides.js';

let kabiri;
test.afterEach(() => kabiri?.arreter());

const RAISON = 'Le journal se lit seulement pendant que la session tourne.';
const SANS_COMMIT = 'Faite sans aucun commit dans le projet.';
const illisible = (cause) =>
  `Impossible de lire l'analyse : ${cause}. Referme « Lire l'analyse », puis rouvre-la.`;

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

// Une session d'analyse, sauf `sous`.
const vivant = (rang, nom, sous = ANALYSES) => kabiri.vivant(rang, nom, sous);
const questions = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'))
    .questions ?? [];

// La consommation d'une session, comme Claude Code la rend : `total` tokens.
const consommes = (total) => ({
  modelUsage: {
    'claude-opus-5-6': {
      inputTokens: 1000,
      outputTokens: 1000,
      cacheCreationInputTokens: 1000,
      cacheReadInputTokens: total - 3000,
    },
  },
});

test('REQ079_AC1_AC4_AC5_AC7_AC8_AC12 REQ045_AC20_AC21 : suivre des analyses, les lire et les arrêter (P-023)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, 'Importer une recette');
  choisirTaux(kabiri);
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

  // Les cartes s'ouvrent par Entrée : un toast peut les couvrir, et un clic attendrait qu'il parte.
  // En cours.
  await expect(carte(page, 'Analyse', 2)).toContainText('Analyse en cours');
  await carte(page, 'Analyse', 2).press('Enter');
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
  kabiri.finir(1, rendu('## Voie\n\nDirecte, pour copier.', { total_cost_usd: 0.35, ...consommes(420_000) }), ANALYSES);
  await expect(carte(page, 'Analyse', 2)).toContainText('Analyse terminée');
  await expect(carte(page, 'Analyse', 2)).toContainText('Analyse : 0,32 € · 420 k tokens');
  await analyse(2);
  kabiri.finir(2, '{"is_error": true, "result": "", "total_cost_usd": 0.1}', ANALYSES);
  await expect(carte(page, 'Analyse', 3)).toContainText('Analyse échouée');
  await analyse(3);
  kabiri.demander('analyse-4', 'AskUserQuestion', {
    questions: [{ question: 'Garder les mesures ?', options: [{ label: 'Oui' }, { label: 'Non' }] }],
  });
  await expect(carte(page, 'Analyse', 4)).toContainText('Attend ta réponse');

  // Terminée : coût, pas de journal, l'analyse à déplier.
  await carte(page, 'Analyse', 2).press('Enter');
  await expect(panneau.locator('.rang')).toHaveText(
    "Analyse terminéeCoût de l'analyse : 0,32 € · 420 k tokens",
  );
  await expect(note).toHaveText('Le ticket attend #1.');
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Enregistrer',
    'Arrêter et remettre à trier',
  ]);
  await deplier(page, 'Directe, pour copier.');
  await fermerLe();

  // Échouée : la cause, et un journal désactivé avec sa raison.
  await carte(page, 'Analyse', 3).press('Enter');
  await expect(avis).toHaveText(
    "Analyse échouée. La session s'est coupée. Le ticket sera développé sans cette analyse.",
  );
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Enregistrer',
    'Lire le journal',
    'Arrêter et remettre à trier',
  ]);
  await expect(note).toHaveText(["Coût de l'analyse : 0,09 €", 'Le ticket attend #1, #2.']);
  await expect(bouton(panneau, 'Enregistrer')).toHaveClass('bouton fort');
  await expect(lire).toBeDisabled();
  await expect(lire).toHaveAccessibleDescription(RAISON);
  await expect(l.bloc).toHaveCount(0);
  await fermerLe();

  // Une question attend.
  await carte(page, 'Analyse', 4).press('Enter');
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
  await carte(page, 'Analyse', 2).press('Enter');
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
  expect(demandes).toEqual([confirmationDArret(2)]);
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
  await carte(page, 'À trier', 2).press('Enter');
  await expect(panneau.getByLabel('Demande')).toHaveValue('Copier la liste');
  await deplier(page, 'Directe, pour copier.');
  await fermerLe();

  // Échouée, #3 attend aussi #2, revenu dans « À trier » : sa liste est corrigée à la main.
  expect(kabiri.ticket(3).depend_de).toEqual([1, 2]);
  const lu = JSON.parse(
    readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'),
  );
  lu.tickets.find((t) => t.id === 3).depend_de = [1];
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban(lu.tickets));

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
  kabiri.transcrire(3, [message('je lis les mesures')], { sous: ANALYSES });
  await carte(page, 'Analyse', 4).press('Enter');
  await lire.click();
  await expect(l.titre).toHaveText("Journal de l'analyse #4");
  const agents = panneau.getByRole('navigation').getByRole('button');
  await expect(agents).toHaveText([/^Session principaleEn cours/]);
  const entrees = panneau.locator('.entree');
  await expect(entrees).toHaveText([/je lis les mesures/]);
  kabiri.transcrire(3, [message('je propose des tâches')], { sous: ANALYSES });
  await expect(entrees).toHaveText([/je lis les mesures/, /je propose des tâches/]);
  kabiri.finir(3, rendu('Convertir par personne.\n\nDépend de: aucun'), ANALYSES);
  await kabiri.attendreSession(3);
  kabiri.transcrire(3, [message('je développe')]);
  await expect(panneau.getByRole('status').filter({ hasText: 'La session est' })).toContainText(
    'La session est terminée.',
  );
  await expect(l.titre).toHaveText("Journal de l'analyse #4");
  await expect(entrees).toHaveText([/je lis les mesures/, /je propose des tâches/]);
  await fermerLe();

  // Dans « Développement ».
  await carte(page, 'Développement', 4).press('Enter');
  await deplier(page, 'Convertir par personne.');
  await fermerLe();

  // #5, échouée, s'arrête aussi.
  await analyse(4);
  kabiri.finir(4, '{"is_error": true, "result": ""}', ANALYSES);
  await expect(carte(page, 'Analyse', 5)).toContainText('Analyse échouée');
  await carte(page, 'Analyse', 5).press('Enter');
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
  await carte(page, 'Analyse', 6).press('Enter');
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
  await carte(page, 'Analyse', 9).press('Enter');
  await expect(avis).toHaveText(
    'Analyse interrompue. Elle recommencera en premier, dans une nouvelle session.',
  );
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Enregistrer',
    'Lire le journal',
    'Arrêter et remettre à trier',
  ]);
  await expect(lire).toBeDisabled();
  await expect(lire).toHaveAccessibleDescription(RAISON);
  await expect(l.bloc).toHaveCount(0);
  await fermerLe();
  await carte(page, 'Analyse', 11).press('Enter');
  // Coût inconnu : rien à sa place.
  await expect(panneau.locator('.rang')).toHaveText('Analyse terminée');
  await fermerLe();
  await carte(page, 'Prêt', 10).press('Enter');
  await expect(panneau.getByLabel('Demande')).toHaveValue('Ticket 10');
  await deplier(page, 'Déjà étudié 10.');
  await fermerLe();
  await carte(page, 'Fait', 12).press('Enter');
  await expect(l.sousTitre).toHaveText('Fait');
  await deplier(page, 'Déjà étudié 12.');
  await fermerLe();
  // #4 finit : fait, avec son bilan.
  kabiri.kanban(['fait', '4']);
  kabiri.finir(3, '{"is_error": false, "result": "fait"}');
  await faite('Convertir les mesures').press('Enter');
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

test("REQ082_AC9_AC10_AC11_AC12_AC13_REQ069_AC6_REQ079_AC3 : une demande close par son analyse, de la question à la version livrée (P-025)", async ({
  page,
  context,
}) => {
  const TITRE = "Corriger l'alerte de sécurité";
  const DEMANDE = 'GitHub signale une faille.';
  const PHRASE = "L'analyse dit pourquoi, et s'il te reste quelque chose à faire.";
  const VERDICT = 'VERDICT: rien-a-developper';
  const analyse = `## Ce qu'il te reste à faire\n\nFermer l'alerte.\n\n${VERDICT}\n`;
  kabiri = await lancerTraitement(context, 'Importer une recette');
  choisirTaux(kabiri, 0.9, true);
  await occuperLAnalyse(kabiri, () =>
    kabiri.kanban(['soumettre', 'prêt', 'titre'], `${TITRE}\n${DEMANDE}`),
  );
  await page.goto(kabiri.adresse);
  const l = lieux(page);
  const { panneau, fermer } = l;
  const lignesDe = (nom, id) => carte(page, nom, id).locator(':scope > *');
  const nombre = (nom) => colonne(page, nom).locator('h2 small');
  const titres = (nom) => colonne(page, nom).locator('.ticket:not(.modele) .t');

  // La question arrive malgré le réglage ; répondue sur la page, l'analyse clôt le ticket.
  const reponse = kabiri.demander('analyse-2', 'AskUserQuestion', {
    questions: [
      {
        question: 'Que faire de ce ticket ?',
        options: [{ label: 'Rien à développer' }, { label: 'Développer quand même' }],
      },
    ],
  });
  await expect(carte(page, 'Analyse', 2)).toContainText('Attend ta réponse');
  await carte(page, 'Analyse', 2).click();
  await bouton(panneau, 'Répondre : Que faire de ce ticket ?').click();
  await panneau.getByRole('radio', { name: 'Rien à développer' }).check();
  await bouton(panneau, 'Envoyer la réponse').click();
  await expect(panneau).toHaveCount(0);
  await reponse;
  kabiri.finir(1, rendu(analyse, { total_cost_usd: 0.35, ...consommes(380_000) }), ANALYSES);
  await expect(lignesDe('Fait', 2)).toHaveText([
    TITRE,
    '#2',
    'Rien à développer',
    'Analyse : 0,32 € · 380 k tokens',
  ]);
  // #1 finit, développé sans commit : la seule carte à « Rien à livrer ».
  kabiri.kanban(['fait', '1']);
  kabiri.finir(1, '{"is_error": false, "result": "fait"}');
  const developpee = colonne(page, 'Fait').locator('.ticket', { hasText: 'Importer une recette' });
  await expect(developpee).toContainText('Rien à livrer');
  await expect(developpee).not.toContainText('Rien à développer');
  await expect(carte(page, 'Fait', 2)).not.toContainText('Rien à livrer');

  // Écrits à la main : #3, clos sans coût connu et né d'un constat bloquant, plus récent que #2 ;
  // #4, revenu dans « À trier » avec la même analyse, et #5, fait sans commande, sans la marque.
  const kanban = JSON.parse(
    readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'),
  );
  const clos = kanban.tickets.find((t) => t.id === 2);
  for (const id of [3, 4, 5]) kabiri.ecrire(`analyses/${id}.md`, `Commit: aucun\n\n${analyse}`);
  kabiri.ecrire(
    'factory/suivis/kanban.json',
    contenuKanban([
      ...kanban.tickets,
      {
        ...clos,
        id: 3,
        titre: 'Ranger les photos',
        texte: 'Ranger les photos',
        fini: '2050-01-01T10:00:00Z',
        constat: { rapport: 'revue.json', id: 'C-1', severite: 'majeure', bloquant: true },
        analyse: { ...clos.analyse, cout: null },
      },
      {
        ...clos,
        id: 4,
        statut: 'à-trier',
        fini: null,
        analyse: { etat: 'terminée', cause: null, cout: null },
      },
      {
        ...clos,
        id: 5,
        titre: 'Ticket 5',
        texte: 'Ticket 5',
        analyse: { etat: 'terminée', cause: null, cout: 0.35 },
      },
    ]),
  );
  await expect(lignesDe('Fait', 3)).toHaveText(['Ranger les photos', '#3', 'Rien à développer']);
  await expect(lignesDe('Fait', 5)).toHaveText(['Ticket 5', '#5']);

  // Rien d'autre que ces tickets : rien à livrer.
  await colonne(page, 'À trier').locator('.ticket.modele', { hasText: 'Livraison' }).click();
  await expect(panneau.getByRole('heading', { name: 'Ce qui part' })).toBeVisible();
  await expect(panneau.locator('h2 + *')).toHaveText("Rien de nouveau à livrer pour l'instant.");
  await fermer.click();

  // Le panneau, et l'analyse sans sa ligne de verdict.
  await carte(page, 'Fait', 2).click();
  await expect(l.sousTitre).toHaveText('Ticket #2 · Rien à développer');
  await expect(panneau.getByRole('heading')).toHaveText([TITRE]);
  await expect(panneau.locator('.demande, .note, details.analyse')).toHaveText([
    DEMANDE,
    PHRASE,
    "Lire l'analyse",
  ]);
  await expect(boutonsDe(panneau)).toHaveText(['Fermer']);
  await deplier(page, "Fermer l'alerte.");
  await expect(l.bloc.locator('.texte-md > *')).toHaveText([
    "Ce qu'il te reste à faire",
    "Fermer l'alerte.",
  ]);
  await fermer.click();
  // Sans la marque : la ligne reste, et #5 garde son panneau.
  await carte(page, 'À trier', 4).click();
  await deplier(page, VERDICT);
  await fermer.click();
  await carte(page, 'Fait', 5).click();
  await expect(l.titre).toHaveText('Ticket #5');
  await expect(l.sousTitre).toHaveText('Fait');
  await fermer.click();

  // Rangées par date de fin avec les demandes développées, et comptées.
  const passee = (annee, nom) =>
    commande('01', 'improve', {
      debut: `${annee}-01-01T10:00:00Z`,
      fin: `${annee}-01-01T11:00:00Z`,
      arguments: nom,
    });
  const fichier = join(kabiri.dossier, '.kabiri/factory/suivis/historique.js');
  const reel = readFileSync(fichier, 'utf8');
  const ajouter = (...commandes) =>
    kabiri.ecrire(
      'factory/suivis/historique.js',
      reel + commandes.map((c) => `demande(${JSON.stringify(c)});\n`).join(''),
    );
  const passees = [passee(2000, 'Trier les recettes'), passee(2100, 'Noter une recette')];
  ajouter(...passees);
  await expect(titres('Fait')).toHaveText([
    'Ticket 5',
    'Noter une recette',
    'Ranger les photos',
    'Importer une recette',
    TITRE,
    'Trier les recettes',
  ]);
  await expect(nombre('Fait')).toHaveText('6');

  // Version livrée après eux : les tickets clos quittent « Fait » sans entrer dans « Livré ».
  const livraison = commande('01', 'release', {
    debut: '2100-01-02T10:00:00Z',
    fin: '2100-01-02T11:00:00Z',
    version: 'v1.0.0',
  });
  ajouter(...passees, livraison);
  await expect(titres('Livré')).toHaveText(['v1.0.0']);
  await expect(titres('Fait')).toHaveText(['Ticket 5']);
  await expect(nombre('Fait')).toHaveText('1');
  // Les trois demandes développées, sans les deux tickets clos.
  await expect(nombre('Livré')).toHaveText('3');
});

const AIDE =
  "Ce ticket attend que les demandes cochées soient dans « Fait ». L'analyse les coche pour toi. Si tu changes la liste, elle n'y touche plus.";
const SANS_FIN = 'ces tickets s\'attendraient sans fin. Rien n\'a été enregistré.';

test('REQ085_AC1_AC3_AC6_AC7_AC8_AC9_AC10_REQ079_AC8 : corriger « Dépend de » depuis le panneau (P-026)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, 'Importer une recette');
  choisirTaux(kabiri);
  await occuperLAnalyse(kabiri, () => kabiri.kanban(['soumettre', 'prêt'], 'Convertir les mesures'));
  kabiri.kanban(['soumettre', 'à-trier'], 'Exporter en PDF');
  kabiri.kanban(['soumettre', 'à-trier'], 'Noter une recette');
  kabiri.kanban(['soumettre', 'prêt'], 'Imprimer une fiche');
  const lireKanban = () =>
    JSON.parse(
      readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'),
    ).tickets;
  // #2, en cours d'analyse, a déjà une liste.
  kabiri.ecrire(
    'factory/suivis/kanban.json',
    contenuKanban(lireKanban().map((t) => (t.id === 2 ? { ...t, depend_de: [1] } : t))),
  );
  await page.goto(kabiri.adresse);
  const { panneau, fermer } = lieux(page);
  const groupe = panneau.getByRole('group', { name: 'Dépend de', exact: true });
  const cases = groupe.getByRole('checkbox');
  const caseDe = (id) => groupe.getByRole('checkbox', { name: new RegExp(`^#${id} ·`) });
  const enregistrer = bouton(panneau, 'Enregistrer');
  const alerte = panneau.getByRole('alert');
  const ouvrir = async (nom, id) => {
    await carte(page, nom, id).click();
    await expect(panneau).toBeVisible();
  };
  // Entrée, pas de clic : un toast peut couvrir le bouton, et le clic attendrait qu'il s'en aille.
  const enregistre = async (nom, id) => {
    await enregistrer.press('Enter');
    await expect(panneau).toHaveCount(0);
    await expect(carte(page, nom, id)).toBeFocused();
  };

  // « À trier » : les demandes pas faites, sauf le ticket ouvert, juste avant les boutons.
  await ouvrir('À trier', 3);
  await expect(groupe).toHaveAccessibleDescription(AIDE);
  await expect(groupe.locator('.option')).toHaveText([
    '#1 · Importer une recetteDéveloppement',
    '#2 · Convertir les mesuresAnalyse',
    '#5 · Imprimer une fichePrêt',
    '#4 · Noter une recetteÀ trier',
  ]);
  await expect(panneau.locator('fieldset + .erreur + .actions')).toBeVisible();
  // En ajouter une : cocher ne change pas l'ordre.
  await caseDe(4).check();
  await expect(cases.nth(3)).toBeChecked();
  await enregistre('À trier', 3);
  expect(kabiri.ticket(3).depend_de).toEqual([4]);
  await expect(carte(page, 'À trier', 3)).toContainText('Attend #4');

  // « Prêt » : #5 attend #3.
  await ouvrir('Prêt', 5);
  await caseDe(3).check();
  await enregistre('Prêt', 5);
  expect(kabiri.ticket(5).depend_de).toEqual([3]);

  // Une boucle est refusée : rien n'est enregistré, la saisie reste.
  await ouvrir('À trier', 4);
  const titre = panneau.getByLabel('Titre');
  const demande = panneau.getByLabel('Demande');
  await titre.fill('Noter sur cinq');
  await demande.fill('Noter une recette sur cinq');
  await caseDe(3).check();
  await enregistrer.click();
  const directe = `#3 attend déjà #4 : ${SANS_FIN} Décoche #3, puis réessaie.`;
  await expect(alerte).toHaveText(directe);
  await expect(panneau.locator('[role=alert] + .actions')).toBeVisible();
  await expect(titre).toHaveValue('Noter sur cinq');
  await expect(demande).toHaveValue('Noter une recette sur cinq');
  await expect(caseDe(3)).toBeChecked();
  expect(kabiri.ticket(4)).toMatchObject({ texte: 'Noter une recette', statut: 'à-trier' });
  expect(kabiri.ticket(4).depend_de ?? []).toEqual([]);
  // « Mettre dans Prêt » enregistre d'abord : refusé, le ticket ne bouge pas.
  await caseDe(3).uncheck();
  await caseDe(5).check();
  await bouton(panneau, 'Mettre dans Prêt').click();
  await expect(alerte).toHaveText(
    `#5 attend #3, qui attend #4 : ${SANS_FIN} Décoche #5, puis réessaie.`,
  );
  await expect(panneau).toBeVisible();
  await expect(caseDe(5)).toBeChecked();
  expect(kabiri.ticket(4)).toMatchObject({ texte: 'Noter une recette', statut: 'à-trier' });
  // Liste revenue comme à l'ouverture : elle n'est pas envoyée, le reste l'est.
  await caseDe(5).uncheck();
  const envoi = page.waitForRequest('**/api/kanban');
  await enregistre('À trier', 4);
  expect((await envoi).postDataJSON()).toEqual({
    action: 'modifier',
    id: 4,
    titre: 'Noter sur cinq',
    texte: 'Noter une recette sur cinq',
  });

  // En retirer une.
  await ouvrir('À trier', 3);
  await expect(cases.first()).toHaveAccessibleName(/^#4 · Noter sur cinq/);
  await caseDe(4).uncheck();
  await enregistre('À trier', 3);
  expect(kabiri.ticket(3).depend_de).toEqual([]);

  // Analyse en cours : les seules cochées, désactivées, sans « Enregistrer ».
  await ouvrir('Analyse', 2);
  await expect(cases).toHaveCount(1);
  await expect(caseDe(1)).toBeChecked();
  await expect(caseDe(1)).toBeDisabled();
  await expect(groupe).toHaveAccessibleDescription(
    "Tu pourras corriger cette liste à la fin de l'analyse.",
  );
  await expect(groupe).not.toContainText(AIDE);
  await expect(enregistrer).toHaveCount(0);
  await expect(panneau.locator('.tete .doux')).toHaveText('Ticket #2 · Analyse');
  await expect(panneau.locator('.note')).toHaveText(
    'Une session lit le code et prépare le développement, sans rien modifier.',
  );
  await fermer.click();

  // « Développement » : pas de liste.
  await ouvrir('Développement', 1);
  await expect(groupe).toHaveCount(0);
  await fermer.click();

  // Analyse terminée : seule la liste se modifie.
  kabiri.finir(1, rendu('Directe.\n\nDépend de: #1', { total_cost_usd: 0.35 }), ANALYSES);
  await expect(carte(page, 'Analyse', 2)).toContainText('Analyse terminée');
  await ouvrir('Analyse', 2);
  await expect(panneau.locator('.rang')).toHaveText("Analyse terminéeCoût de l'analyse : 0,32 €");
  await expect(panneau.locator('.note')).toHaveText('Le ticket attend #1.');
  await expect(groupe).toHaveAccessibleDescription(AIDE);
  await expect(panneau.locator('textarea, select, input:not([type=checkbox])')).toHaveCount(0);
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Enregistrer',
    'Arrêter et remettre à trier',
  ]);
  await expect(enregistrer).toHaveClass('bouton fort');
  // Au clavier : Espace coche, Entrée enregistre, le focus revient au ticket.
  await caseDe(3).focus();
  await page.keyboard.press('Space');
  await enregistrer.focus();
  await page.keyboard.press('Enter');
  await expect(panneau).toHaveCount(0);
  await expect(carte(page, 'Analyse', 2)).toBeFocused();
  await expect(carte(page, 'Analyse', 2)).toContainText('Attend #1, #3');
  expect(kabiri.ticket(2)).toMatchObject({
    statut: 'analyse',
    texte: 'Convertir les mesures',
    depend_de: [1, 3],
  });

  // À 390 px, rien ne défile de côté.
  await page.setViewportSize({ width: 390, height: 844 });
  await ouvrir('Analyse', 2);
  await expect(panneau.locator('.note')).toHaveText(
    'Le ticket attend #1, #3. #3 est dans «\u00a0À trier\u00a0»\u00a0: mets-le dans «\u00a0Prêt\u00a0».',
  );
  const debord = (e) => e.scrollWidth - e.clientWidth;
  expect(await panneau.evaluate(debord)).toBe(0);
  expect(await groupe.locator('.liste-choix').evaluate(debord)).toBe(0);
  await caseDe(1).uncheck();
  await caseDe(3).uncheck();
  await enregistre('Analyse', 2);
  await ouvrir('Analyse', 2);
  await expect(panneau.locator('.note')).toHaveText("Le ticket n'attend aucune autre demande.");
  await caseDe(1).check();
  await enregistre('Analyse', 2);

  // Kabiri arrêté : les seules cochées, désactivées ; aucune cochée, pas de liste.
  await ouvrir('À trier', 3);
  await caseDe(1).check();
  await enregistre('À trier', 3);
  await kabiri.couper();
  await expect(page.getByText('Kabiri est arrêté.')).toBeVisible();
  for (const [nom, id, coche] of [
    ['Analyse', 2, 1],
    ['À trier', 3, 1],
  ]) {
    await ouvrir(nom, id);
    await expect(cases).toHaveCount(1);
    await expect(caseDe(coche)).toBeDisabled();
    await expect(groupe).not.toContainText(AIDE);
    await expect(groupe).not.toHaveAttribute('aria-describedby');
    await expect(enregistrer).toHaveCount(0);
    // Échap, pour la même raison : le toast peut couvrir « Fermer ».
    await page.keyboard.press('Escape');
    await expect(panneau).toHaveCount(0);
  }
  await ouvrir('À trier', 4);
  await expect(panneau).toContainText('Noter une recette sur cinq');
  await expect(groupe).toHaveCount(0);
});
