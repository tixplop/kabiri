// L'onglet « Analyse » (V-017) : la carte de l'analyse en cours et les tickets de la colonne, de la
// page au serveur avec le faux claude.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import {
  ANALYSES,
  bouton,
  confirmationDArret,
  contenuKanban,
  lancerTraitement,
  message,
  occuperLAnalyse,
  rendu,
  resultat,
  ligne,
  choisirTaux,
} from './aides.js';

let kabiri;
test.afterEach(() => kabiri?.arreter());

const AUCUNE_EN_COURS =
  "Aucune analyse en cours. La prochaine s'affichera ici, avec son journal.";
const COLONNE_VIDE =
  "Aucune analyse pour l'instant. Elle apparaîtra ici dès que Kabiri analysera une demande mise dans « Prêt ».";
const PANNE = 'Le journal ne se met plus à jour. Kabiri réessaie tout seul.';
const refus = (id) => `Le ticket #${id} n'est plus dans « Analyse » : rien n'a changé.`;

const questionDe = (question) => ({
  questions: [{ question, options: [{ label: 'Oui' }, { label: 'Non' }] }],
});

const lireKanban = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'));
// Modifie kanban.json à la main, comme le font les scripts.
const modifier = (changer) => {
  const kanban = lireKanban();
  changer(kanban);
  kabiri.ecrire('factory/suivis/kanban.json', kanban);
};
const changer = (id, champs) =>
  modifier(({ tickets }) => Object.assign(tickets.find((t) => t.id === id), champs));

// Une session d'analyse, sauf `sous`.
const vivant = (rang, nom, sous = ANALYSES) => kabiri.vivant(rang, nom, sous);

function lieux(page) {
  const carte = page.locator('.analyse-en-cours');
  return {
    carte,
    titreCarte: carte.locator(':scope > h2'),
    etat: carte.locator(':scope > .rang > *'),
    boutons: carte.locator(':scope > .actions > button'),
    arreter: carte.locator(':scope > .actions > button', { hasText: /^Arrêt/ }),
    agents: carte.getByRole('navigation', { name: 'Journaux de la session' }).getByRole('button'),
    zone: carte.locator('.entrees'),
    entrees: carte.locator('.entree'),
    suite: carte.getByRole('button', { name: /^Voir la suite/ }),
    texte: page.locator('.contenu p.carte.doux'),
    liste: page.locator('.grille-t'),
    avis: page.locator('.contenu > .avis'),
  };
}

test('REQ081_AC2_AC8_AC10_AC16_AC17 : la carte de l’analyse en cours et les tickets de la colonne', async ({
  page,
  context,
}) => {
  // #1 reste en développement, puis l'analyse de #2 dure : les autres tickets ne bougent pas.
  kabiri = await lancerTraitement(context, 'Importer une recette');
  choisirTaux(kabiri);
  await occuperLAnalyse(kabiri, () => kabiri.kanban(['soumettre', 'prêt'], 'Convertir les mesures'));
  const [dev, enCours] = lireKanban().tickets;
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
  const titreCarte = carte.locator(':scope > h2');
  const etat = carte.locator(':scope > .rang > *');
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
  const finie = { ...autre(3, 'Copier la liste', { etat: 'terminée', cout: 0.35 }), depend_de: [2] };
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
    'Analyse : 0,32 €',
    'Attend #2',
  ]);
  await expect(lignes(4)).toHaveText([
    'Exporter en PDF',
    '#4',
    'Analyse échouée',
    "La session s'est coupée. Il sera développé sans cette analyse.",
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

test('REQ081_AC1_AC3_AC4_AC6_AC9_AC11_AC14_AC15_AC19 REQ045_AC19 REQ079_AC15 : suivre l’analyse en direct, répondre puis l’arrêter (P-024)', async ({
  page,
  context,
}) => {
  // #1 en développement, #2 analysé qui attend, #3 en cours d'analyse.
  kabiri = await lancerTraitement(context, 'Importer une recette');
  choisirTaux(kabiri);
  const soumettre = (titre) => kabiri.kanban(['soumettre', 'prêt'], titre);
  await occuperLAnalyse(kabiri, () => soumettre('Copier la liste'));
  soumettre('Convertir les mesures');
  kabiri.finir(1, rendu('Copier.', { total_cost_usd: 0.35 }), ANALYSES);
  await kabiri.attendreSession(2, ANALYSES);
  kabiri.transcrire(1, [message('je développe')]);

  await page.clock.install();
  await page.goto(`${kabiri.adresse}/#/analyse`);
  await page.evaluate(() => {
    window.sansRechargement = true;
  });
  const l = lieux(page);
  const { carte, titreCarte, etat, boutons, agents, zone, entrees, suite, avis } = l;
  const panneau = page.getByRole('dialog');

  // La carte : numéro, titre, pastille, durée et journal, sans étape ni progression.
  await expect(carte).toBeVisible();
  await expect(titreCarte).toHaveText('Convertir les mesures #3');
  await expect(etat).toHaveText(['Analyse en cours', /^depuis \d+ s$/]);
  await expect(zone).toHaveText(
    "Pas encore de journal. Il s'affichera ici dès que la session commencera à écrire.",
  );
  await expect(page.getByRole('progressbar')).toHaveCount(0);
  await expect(carte.locator('.etapes, .phases-a, .piste')).toHaveCount(0);
  await expect(carte).not.toContainText('%');
  await expect(panneau).toHaveCount(0);

  const piege = '<img src=x onerror="window.pirate=1">';
  kabiri.transcrire(
    2,
    [
      ...Array.from({ length: 306 }, (_, i) => message(`principal ${i + 1}`)),
      { type: 'system', content: 'ligne technique' },
      message(piege),
      message('x'.repeat(48213)),
      ligne('assistant', { type: 'tool_use', name: 'Read', input: { file_path: 'src/a.js' } }),
      resultat('première ligne\nseconde ligne'),
      resultat('TypeError: null\nat lire.js', true),
      message('dernier message'),
    ],
    { sous: ANALYSES },
  );
  const essais = Array.from({ length: 30 }, (_, i) => message(`essai ${i + 1}`));
  kabiri.transcrire(2, [resultat('vingt pages\nlues'), ...essais], {
    sous: ANALYSES,
    agent: 'a1',
    meta: { agentType: 'Explore', description: 'Chercher les mesures', finished: false },
  });

  // Ouvert sur ses dernières entrées, celles de cette session seulement.
  await expect(entrees).toHaveCount(200);
  await expect(zone).toContainText('112 entrées plus anciennes ne sont pas montrées.');
  await expect(zone).toContainText('Texte coupé : 2 000 caractères montrés sur 48 213.');
  await expect(entrees.last()).toContainText('dernier message');
  await expect
    .poll(() => zone.evaluate((z) => z.scrollHeight - z.scrollTop - z.clientHeight))
    .toBeLessThanOrEqual(1);
  await expect(entrees.last().locator('time')).toHaveAttribute('datetime', '2026-12-25T14:20:51Z');
  await expect(entrees.last().locator('.genre')).toHaveText('Message');
  await expect(entrees.filter({ hasText: 'src/a.js' }).locator('.genre')).toHaveText('Outil · Read');
  const replie = entrees.filter({ hasText: 'première ligne' }).locator('details');
  await expect(replie).toHaveJSProperty('open', false);
  await expect(replie.locator('summary')).toHaveText('Résultat · première ligne');
  const rate = entrees.filter({ hasText: 'TypeError' }).locator('details');
  await expect(rate).toHaveJSProperty('open', true);
  await expect(rate.locator('.genre')).toHaveText('Résultat en erreur');
  await expect(entrees.filter({ hasText: piege })).toHaveCount(1);
  expect(await page.evaluate(() => window.pirate)).toBeUndefined();
  await expect(zone).not.toContainText('ligne technique');
  await expect(carte).not.toContainText('je développe');

  // La liste des journaux, au clavier.
  await expect(agents).toHaveText([
    /^Session principaleEn cours/,
    'ExploreEn coursChercher les mesures',
  ]);
  await expect(agents.nth(0)).toHaveAttribute('aria-current', 'true');
  await agents.nth(1).press('Enter');
  await expect(agents.nth(1)).toHaveAttribute('aria-current', 'true');
  await expect(entrees).toHaveCount(31);
  await agents.nth(0).press('Space');
  await expect(entrees).toHaveCount(200);
  await agents.nth(1).click();
  await expect(entrees).toHaveCount(31);

  // Une mise à jour, une question, des avis et un autre titre : rien ne bouge dans le journal.
  const deplie = entrees.first().locator('details');
  await deplie.locator('summary').click();
  await zone.evaluate((z) => {
    z.scrollTop = 40;
  });
  await deplie.locator('summary').focus();
  await zone.evaluate((z) => {
    z.scrollTop = 40;
  });
  const reponse = kabiri.demander('analyse-3', 'AskUserQuestion', questionDe('Garder les mesures ?'));
  await expect(boutons).toHaveText(['Répondre : Garder les mesures ?', 'Arrêter et remettre à trier']);
  kabiri.demander('analyse-3', 'AskUserQuestion', questionDe('Arrondir ?'));
  kabiri.demander('1', 'AskUserQuestion', questionDe('Quelle source ?'));
  await expect(avis).toHaveText(['#1 te pose une question. Quelle source ?Répondre']);
  const ailleurs = (id, activite, question) => ({
    id,
    activite,
    date: '2026-01-02T12:00:00Z',
    outil: 'AskUserQuestion',
    entree: questionDe(question),
  });
  modifier((kanban) => {
    kanban.questions.push(
      ailleurs('a', 'atelier', 'Quel public ?'),
      ailleurs('c', 'construction', 'Quelle base ?'),
    );
  });
  changer(3, { titre: 'Convertir par personne' });
  kabiri.transcrire(2, [1, 2, 3].map((n) => message(`suite ${n}`)), {
    sous: ANALYSES,
    agent: 'a1',
  });
  await expect(titreCarte).toHaveText('Convertir par personne #3');
  await expect(suite).toHaveText('Voir la suite (3)');
  await expect(deplie.locator('summary')).toBeFocused();
  await expect(deplie).toHaveJSProperty('open', true);
  expect(await zone.evaluate((z) => z.scrollTop)).toBe(40);
  await expect(agents.nth(1)).toHaveAttribute('aria-current', 'true');
  await suite.click();
  await expect(suite).toHaveCount(0);
  await expect(entrees).toHaveCount(34);
  // En tête de la zone : la première des nouvelles, ou la zone est au bout.
  await expect
    .poll(() =>
      zone.evaluate((z) => {
        const premiere = [...z.querySelectorAll('.entree')].at(-3);
        const ecart = premiere.getBoundingClientRect().top - z.getBoundingClientRect().top;
        return Math.abs(ecart) <= 1 || z.scrollHeight - z.scrollTop - z.clientHeight <= 1;
      }),
    )
    .toBe(true);

  // Les questions du ticket analysé sont dans la carte, celles des autres gardent leur avis.
  await expect(avis).toHaveText([
    '#1 te pose une question. Quelle source ?Répondre',
    "L'atelier te pose une question. Quel public ?Répondre",
    'La construction te pose une question. Quelle base ?Répondre',
  ]);
  await expect(boutons).toHaveText([
    'Répondre : Garder les mesures ?',
    'Répondre : Arrondir ?',
    'Arrêter et remettre à trier',
  ]);
  await expect(boutons.nth(0)).toHaveClass('bouton fort');
  await expect(boutons.nth(1)).toHaveClass('bouton');
  const parties = carte.locator(':scope > *');
  await expect(parties).toHaveCount(4);
  expect(await parties.evaluateAll((es) => es.map((e) => `${e.tagName}.${e.className}`))).toEqual([
    'H2.',
    'DIV.rang',
    'DIV.actions',
    'DIV.journal page',
  ]);
  await expect(etat).toHaveText(['Analyse en cours', /^depuis /, 'Attend ta réponse']);
  await page.getByRole('navigation').getByRole('link', { name: 'Kanban', exact: true }).click();
  await expect(avis.filter({ hasText: '#3 te pose une question.' })).toHaveCount(2);
  await page.getByRole('navigation').getByRole('link', { name: 'Analyse', exact: true }).click();

  // Trois minutes plus tard : #3 et son journal, puis #2 et son coût ; #1 n'y est pas.
  await page.clock.fastForward('03:00');
  await expect(etat.nth(1)).toHaveText('depuis 3 min');
  await expect(entrees.last()).toContainText('dernier message');
  await expect(l.liste.locator('.ticket > *')).toHaveText([
    'Copier la liste',
    '#2',
    'Analyse terminée',
    'Analyse : 0,32 €',
    'Attend #1',
  ]);
  await expect(page.locator('.contenu')).not.toContainText('Importer une recette');

  // Répondre : le bouton part, le journal continue, le focus va au titre.
  await bouton(carte, 'Répondre : Garder les mesures ?').click();
  await panneau.getByRole('radio', { name: 'Oui' }).check();
  await bouton(panneau, 'Envoyer la réponse').click();
  expect((await reponse).updatedInput.answers).toEqual({ 'Garder les mesures ?': 'Oui' });
  await expect(panneau).toHaveCount(0);
  await expect(boutons).toHaveText(['Répondre : Arrondir ?', 'Arrêter et remettre à trier']);
  await expect(titreCarte).toBeFocused();
  kabiri.transcrire(2, [message('le journal continue')], { sous: ANALYSES });
  await expect(entrees.last()).toContainText('le journal continue');

  // Fermer le panneau d'un ticket de la liste rend le focus à ce ticket.
  const copier = l.liste.locator('.ticket[data-id="2"]');
  await copier.click();
  await bouton(panneau, 'Fermer').click();
  await expect(panneau).toHaveCount(0);
  await expect(copier).toBeFocused();

  // L'arrêt : la question du panneau ; refuser ne change rien.
  const demandes = [];
  let accepter = false;
  page.on('dialog', (d) => {
    demandes.push(d.message());
    return accepter ? d.accept() : d.dismiss();
  });
  await l.arreter.click();
  expect(demandes).toEqual([confirmationDArret(3)]);
  await expect(l.arreter).toHaveText('Arrêter et remettre à trier');
  await expect(l.arreter).toBeEnabled();
  expect(kabiri.ticket(3).statut).toBe('analyse');
  expect(vivant(2, 'pid')).toBe(true);

  let envoyer;
  const retenu = new Promise((resoudre) => {
    envoyer = resoudre;
  });
  await page.route('**/api/kanban', async (route) => {
    await retenu;
    await route.continue();
  });
  accepter = true;
  await l.arreter.click();
  await expect(l.arreter).toHaveText('Arrêt en cours…');
  await expect(boutons).toHaveCount(2);
  for (const b of await boutons.all()) await expect(b).toBeDisabled();
  // Une mise à jour ne remplace pas le bouton en chargement.
  kabiri.transcrire(2, [message('encore')], { sous: ANALYSES });
  await expect(entrees.last()).toContainText('encore');
  await page.clock.runFor(1500);
  await expect(l.arreter).toHaveText('Arrêt en cours…');
  envoyer();
  await expect(l.texte).toHaveText(AUCUNE_EN_COURS);
  await expect(carte).toHaveCount(0);
  await expect(l.texte).toBeFocused();
  await page.unroute('**/api/kanban');

  // #3 est en tête de « À trier », sa session et ses questions ont disparu, sans pause.
  const arrete = kabiri.ticket(3);
  expect([arrete.statut, arrete.cause]).toEqual(['à-trier', 'arrêté à ta demande']);
  expect(lireKanban().tickets.filter((t) => t.statut === 'à-trier')[0].id).toBe(3);
  expect(lireKanban().questions.filter((q) => q.analyse === 3)).toEqual([]);
  await expect.poll(() => [vivant(2, 'pid'), vivant(2, 'enfant')]).toEqual([false, false]);
  expect(vivant(1, 'pid', 'sessions')).toBe(true);
  expect(kabiri.ticket(1).statut).toBe('en-cours');
  await expect(page.getByText(/En pause\./)).toHaveCount(0);

  // L'analyse suivante démarre ; arrêtée avec une autre qui attend, le focus va à son titre.
  soumettre('Noter une recette');
  await expect(titreCarte).toHaveText('Noter une recette #4');
  soumettre('Imprimer une fiche');
  await l.arreter.click();
  await expect(titreCarte).toHaveText('Imprimer une fiche #5');
  await expect(titreCarte).toBeFocused();
  expect(kabiri.ticket(3).statut).toBe('à-trier');

  // Un ticket de la liste parti pendant que son panneau est ouvert : le focus reste au même endroit.
  // Au clavier : le toast de l'analyse de #5 couvre le ticket.
  await copier.press('Enter');
  await expect(panneau).toBeVisible();
  changer(2, { statut: 'à-trier' });
  await expect(copier).toHaveCount(0);
  await bouton(panneau, 'Fermer').click();
  await expect(panneau).toHaveCount(0);
  await expect(titreCarte).toBeFocused();

  // Le journal du développement ne montre que le sien.
  await page.getByRole('navigation').getByRole('link', { name: 'Kanban', exact: true }).click();
  await page.locator('.ticket[data-id="1"]').click();
  await bouton(panneau, 'Lire le journal').click();
  await expect(panneau.locator('.entree')).toHaveText([/je développe/]);
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);
});

test('REQ081_AC5_AC7_AC12_AC13_AC18 : journal lu dans le seul onglet, analyses qui se suivent, Kabiri arrêté et arrêt refusé', async ({
  page,
  context,
}) => {
  const long = 'Copier-la-liste-de-courses-pour-toute-la-semaine-sans-aucune-coupure-possible';
  kabiri = await lancerTraitement(context, 'Importer une recette');
  const soumettre = (titre) => kabiri.kanban(['soumettre', 'prêt'], titre);
  await occuperLAnalyse(kabiri, () => soumettre(long));
  soumettre('Exporter en PDF');
  kabiri.transcrire(1, [message('première analyse'), message('y'.repeat(400))], { sous: ANALYSES });
  await page.clock.install();
  await page.goto(`${kabiri.adresse}/#/analyse`);
  const l = lieux(page);
  const { carte, titreCarte, boutons, zone, entrees, avis } = l;
  await expect(carte).toBeVisible();
  await expect(entrees).toContainText(['première analyse', 'yyyy']);
  kabiri.demander('analyse-2', 'AskUserQuestion', questionDe(`Garder ${long} ?`));
  await expect(boutons).toHaveCount(2);

  // À 390 px, pas de défilement de côté.
  await page.setViewportSize({ width: 390, height: 844 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  await page.setViewportSize({ width: 1280, height: 720 });

  // Le journal ne se lit que dans l'onglet.
  let lectures = 0;
  page.on('request', (r) => {
    if (r.url().includes('journal.json')) lectures += 1;
  });
  await page.clock.runFor(2500);
  await expect.poll(() => lectures).toBeGreaterThan(0);
  const onglet = (nom) =>
    page.getByRole('navigation').getByRole('link', { name: nom, exact: true }).click();
  await onglet('Kanban');
  await expect(carte).toHaveCount(0);
  const lues = lectures;
  await page.clock.runFor(5000);
  expect(lectures).toBe(lues);
  await onglet('Analyse');
  await expect(entrees).toContainText(['première analyse', 'yyyy']);
  await page.evaluate(() => {
    window.sansRechargement = true;
  });

  // Une lecture échoue : le journal reste, avec son avis, qui part quand la lecture reprend.
  await page.route('**/donnees/journal.json*', (route) => route.abort());
  await page.clock.runFor(1500);
  await expect(carte.locator('.journal > .avis')).toHaveText(PANNE);
  await expect(entrees).toContainText(['première analyse', 'yyyy']);
  await page.unroute('**/donnees/journal.json*');
  await page.clock.runFor(1500);
  await expect(carte.locator('.journal > .avis')).toHaveCount(0);

  // Kabiri arrêté : le journal reste, avec son avis ; rien n'est modifiable.
  await kabiri.couper();
  await expect(avis.filter({ hasText: 'Kabiri est arrêté.' })).toBeVisible();
  await expect(carte.locator('.journal > .avis')).toHaveText(PANNE);
  await expect(entrees).toContainText(['première analyse', 'yyyy']);
  await expect(boutons).toHaveCount(2);
  for (const b of await boutons.all()) await expect(b).toBeDisabled();

  // La nouvelle analyse du même ticket : son journal, sans rien de l'ancien.
  await kabiri.relancer();
  await kabiri.attendreSession(2, ANALYSES);
  kabiri.transcrire(2, [message('deuxième analyse')], { sous: ANALYSES });
  await expect(entrees).toHaveText([/deuxième analyse/]);
  await expect(titreCarte).toContainText('#2');
  await expect(l.arreter).toBeEnabled();

  // Puis celle d'un autre ticket.
  kabiri.finir(2, rendu('Directe.'), ANALYSES);
  await kabiri.attendreSession(3, ANALYSES);
  kabiri.transcrire(3, [message('analyse du PDF')], { sous: ANALYSES });
  await expect(titreCarte).toHaveText('Exporter en PDF #3');
  await expect(entrees).toHaveText([/analyse du PDF/]);
  await expect(zone).not.toContainText('deuxième analyse');
  expect(await page.evaluate(() => window.sansRechargement)).toBe(true);

  // Arrêt refusé : le ticket a quitté « Analyse » avant que l'arrêt arrive.
  let accepter = true;
  page.on('dialog', (d) => (accepter ? d.accept() : d.dismiss()));
  const refuser = async (id) => {
    let envoyer;
    const retenu = new Promise((resoudre) => {
      envoyer = resoudre;
    });
    await page.route('**/api/kanban', async (route) => {
      await retenu;
      await route.continue();
    });
    accepter = true;
    await l.arreter.click();
    changer(id, { statut: 'à-trier' });
    await expect(carte).toHaveCount(0);
    envoyer();
    await expect(page.locator('.contenu').getByRole('alert')).toHaveText(refus(id));
    await page.unroute('**/api/kanban');
  };
  const alerte = page.locator('.contenu').getByRole('alert');
  await refuser(3);
  expect(kabiri.ticket(3).statut).toBe('à-trier');

  // Il reste, au-dessus de la carte suivante, jusqu'au clic suivant sur l'arrêt.
  soumettre('Noter une recette');
  kabiri.finir(3, rendu('Exporter.'), ANALYSES);
  await expect(titreCarte).toHaveText('Noter une recette #4');
  await expect(page.locator('.contenu > .avis[role="alert"] + .analyse-en-cours')).toBeVisible();
  await expect(alerte).toHaveText(refus(3));
  accepter = false;
  await l.arreter.click();
  await expect(alerte).toHaveCount(0);

  // Ou jusqu'à ce que l'onglet soit quitté.
  await refuser(4);
  await onglet('Kanban');
  await onglet('Analyse');
  await expect(l.texte).toBeVisible();
  await expect(alerte).toHaveCount(0);
});
