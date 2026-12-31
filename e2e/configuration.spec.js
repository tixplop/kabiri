// V-014 — l'onglet Configuration : les MCP des sessions, des agents et de la discussion.
import { existsSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { dateEntiere, ecrireTaux, montant, tauxUtilise } from '../page/format.js';
import {
  annonces,
  AVIS_MCP_ILLISIBLE,
  bouton,
  choisirTaux,
  commande,
  espionner,
  historique,
  lancerKabiri,
} from './aides.js';

const MESSAGE = AVIS_MCP_ILLISIBLE.replace('Aucun ticket ne démarre. ', '');
const LECTURE = 'Lecture des MCP dans Claude Code…';
const DESIGNER =
  'Le designer peut toujours utiliser playwright pour ses maquettes, sauf si tu le désactives dans les sessions.';
const mcp = (name, status = 'connected') => ({ name, status });
// Les cinq MCP de P-013, dans le désordre.
const RECETTES = [
  mcp('postgres-recettes', 'failed'),
  mcp('playwright'),
  mcp('claude.ai Notion', 'needs-auth'),
  mcp('plugin:figma:figma'),
  mcp('context7'),
];
const NOMS = ['claude.ai Notion', 'context7', 'playwright', 'plugin:figma:figma', 'postgres-recettes'];

// Les titres des cartes au-dessus des MCP.
const DEVELOPPEMENTS = 'Développements en même temps';
const TAUX = 'Taux de l\'euro';
const CARTES = ['Questions des sessions', DEVELOPPEMENTS, TAUX, 'Modèles de tickets'];
const REGLAGE = 'Accepter automatiquement les recommandations';

let kabiri;
test.beforeEach(async ({ context }) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
});
test.afterEach(() => kabiri?.arreter());

const faux = (nom, contenu = '') => kabiri.ecrire(`faux-mcp/${nom}`, contenu);
const fauxChemin = (nom) => join(kabiri.dossier, '.kabiri/faux-mcp', nom);
const retirer = (chemin) => rmSync(join(kabiri.dossier, '.kabiri', chemin), { force: true });
// Retient la prochaine lecture de la liste, jusqu'à `liberer`.
const retenir = () => {
  retirer('faux-mcp/fin');
  retirer('faux-mcp/pid');
  faux('attendre');
};
const liberer = async () => {
  await expect.poll(() => existsSync(fauxChemin('pid')), { message: 'lecture partie' }).toBe(true);
  retirer('faux-mcp/attendre');
  faux('fin');
};
const lectures = () => readFileSync(fauxChemin('appels'), 'utf8').trim().split('\n').length;

// Retient les envois à `url` : `envoye(rang)` attend celui de ce rang, seul parti, et rend son corps.
async function retenirEnvois(page, url) {
  const retenus = [];
  await page.route(url, (route) => {
    retenus.push(route);
  });
  const envoye = async (rang) => {
    await expect.poll(() => retenus.length).toBe(rang + 1);
    return retenus[rang].request().postDataJSON();
  };
  return { retenus, envoye };
}

const sessions = (page, nom) =>
  page.getByRole('checkbox', { name: `Activer ${nom} dans les sessions`, exact: true });
const agents = (page, nom) =>
  page.getByRole('checkbox', { name: `Rendre ${nom} utilisable par les agents`, exact: true });
const discussion = (page, nom) =>
  page.getByRole('checkbox', { name: `Rendre ${nom} utilisable en discussion`, exact: true });
const onglet = (page, nom) =>
  page.getByRole('navigation', { name: 'Vues' }).getByRole('link', { name: nom, exact: true });
const titre = (page) => page.getByRole('heading', { level: 2, name: 'Configuration du projet' });
const carteQuestions = (page) =>
  page.locator('.contenu .carte').filter({ has: page.getByRole('heading', { name: CARTES[0] }) });
const caseReglage = (page) => page.getByRole('checkbox', { name: REGLAGE, exact: true });
const lignes = (page) => page.locator('table.choix tbody tr');
const nomsDesLignes = (page) =>
  lignes(page).locator('.nom').evaluateAll((l) => l.map((n) => n.firstChild.textContent));
const enregistre = (page, nom) =>
  expect(page.getByRole('status').filter({ hasText: 'Choix enregistré' })).toHaveText(
    `Choix enregistré pour ${nom}.`,
  );
const coches = async (page, nom, dansLesSessions, pourLesAgents, enDiscussion = false) => {
  await expect(sessions(page, nom)).toBeChecked({ checked: dansLesSessions });
  await expect(agents(page, nom)).toBeChecked({ checked: pourLesAgents });
  await expect(discussion(page, nom)).toBeChecked({ checked: enDiscussion });
};

const pastille = (page, nom) =>
  lignes(page)
    .filter({ has: page.getByRole('rowheader').filter({ hasText: nom }) })
    .locator('.pastille-s');

test('REQ046_AC10_AC11_AC12_AC14_AC15_AC16_AC26_AC27_REQ047_AC1_AC7_AC8_AC9_REQ073_AC9_AC10 : choisir les MCP du projet (P-013)', async ({
  page,
}) => {
  faux('liste', RECETTES);
  faux('erreur');
  await page.goto(`${kabiri.adresse}/#/`);
  await onglet(page, 'Configuration').click();
  await expect(page).toHaveURL(/#\/configuration$/);
  await expect(onglet(page, 'Configuration')).toHaveAttribute('aria-current', 'page');
  await expect(titre(page)).toBeVisible();

  // Liste impossible à lire : l'avis, sa cause, « Réessayer », aucun tableau.
  const alerte = page.getByRole('alert').filter({ hasText: 'MCP' });
  await expect(alerte.locator('span')).toHaveText(
    "La liste des MCP n'a pas pu être lue. Claude Code a rendu une erreur. Tes choix enregistrés n'ont pas changé.",
  );
  await expect(page.getByRole('table')).toHaveCount(0);
  retirer('faux-mcp/erreur');
  retenir();
  await bouton(page, 'Réessayer').click();
  await expect(page.getByRole('status').filter({ hasText: LECTURE })).toBeVisible();
  await expect(titre(page)).toBeFocused();
  await expect(alerte).toHaveCount(0);
  await expect(page.getByRole('table')).toHaveCount(0);
  await liberer();

  await expect(page.getByRole('columnheader')).toHaveText([
    'MCP',
    'Actif dans les sessions',
    'Utilisable par les agents',
    'Utilisable en discussion',
  ]);
  expect(await nomsDesLignes(page)).toEqual(NOMS);
  await expect(lignes(page).locator('.pastille-s')).toHaveText([
    'À connecter',
    'Connecté',
    'Connecté',
    'Connecté',
    'En échec',
  ]);
  // Sans choix : tout est actif dans les sessions, rien pour les agents.
  for (const nom of NOMS) await coches(page, nom, true, false);
  const carte = page.locator('.contenu .carte').filter({ has: page.getByRole('table') });
  await expect(carte.locator('p').first()).toHaveText(
    'Choisis les MCP chargés dans les sessions de ce projet, ceux que les agents de la factory peuvent utiliser, et ceux de la discussion.',
  );
  // L'aide, puis, juste au-dessus du tableau, ce que permet un MCP coché en discussion.
  await expect(carte.locator('table').locator('xpath=preceding-sibling::*[2]')).toHaveText(
    'Chaque clic est enregistré tout de suite. Il vaut à partir de la prochaine session, et dès le message suivant dans la discussion. Une session en cours garde ses MCP.',
  );
  await expect(carte.locator('table').locator('xpath=preceding-sibling::*[1]')).toHaveText(
    "Un MCP coché en discussion s'utilise sans te demander. Il peut aussi modifier ou envoyer des données, si ses outils le permettent.",
  );
  await expect(carte.getByText(DESIGNER, { exact: true })).toBeVisible();
  await expect(carte.getByRole('button')).toHaveCount(0);

  // Chaque case s'atteint avec Tab, après les deux réglages et le bouton des modèles.
  await page.keyboard.press('Tab');
  await expect(caseReglage(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('radio', { name: '2 développements', exact: true })).toBeFocused();
  // La carte du taux : « Revenir au taux de Kabiri », désactivé, n'est pas sur le chemin.
  await page.keyboard.press('Tab');
  await expect(carteTaux(page).champ).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(carteTaux(page).enregistrer).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(bouton(page, 'Nouveau modèle')).toBeFocused();
  for (const nom of NOMS) {
    for (const boite of [sessions(page, nom), agents(page, nom), discussion(page, nom)]) {
      await page.keyboard.press('Tab');
      await expect(boite).toBeFocused();
    }
  }

  // Espace change la case, enregistre aussitôt et garde le focus.
  const notion = 'claude.ai Notion';
  await agents(page, notion).focus();
  await page.keyboard.press('Space');
  await enregistre(page, notion);
  await expect(agents(page, notion)).toBeFocused();
  await coches(page, notion, true, true);
  // Désactivé dans les sessions : retiré aux agents, avec sa raison.
  await sessions(page, notion).focus();
  await page.keyboard.press('Space');
  await coches(page, notion, false, false);
  await expect(pastille(page, notion)).toHaveText('Désactivé');
  await expect(agents(page, notion)).toHaveAttribute('disabled', '');
  await expect(agents(page, notion)).toHaveAccessibleDescription('Désactivé dans les sessions');
  await expect(lignes(page).first().locator('td .aide')).toHaveText('Désactivé dans les sessions');
  await enregistre(page, notion);
  await expect(sessions(page, notion)).toBeFocused();
  // Réactivé : utilisable, sans être coché.
  await page.keyboard.press('Space');
  // Il retrouve l'état lu à l'ouverture, avec la confirmation habituelle.
  await expect(pastille(page, notion)).toHaveText('À connecter');
  await enregistre(page, notion);
  await expect(agents(page, notion)).toBeEnabled();
  await coches(page, notion, true, false);
  await expect(agents(page, notion)).not.toHaveAttribute('aria-describedby');
  await page.keyboard.press('Space');
  // La discussion est à part : la case reste utilisable, et aucune des deux autres ne la change.
  await coches(page, notion, false, false);
  await discussion(page, notion).focus();
  await page.keyboard.press('Space');
  await enregistre(page, notion);
  await expect(discussion(page, notion)).toBeFocused();
  await coches(page, notion, false, false, true);
  await sessions(page, notion).check();
  await coches(page, notion, true, false, true);
  await sessions(page, notion).uncheck();
  await coches(page, notion, false, false, true);
  await expect(discussion(page, notion)).toBeEnabled();
  await agents(page, 'context7').focus();
  await page.keyboard.press('Space');
  await enregistre(page, 'context7');
  await expect(agents(page, 'context7')).toBeFocused();
  await expect(agents(page, notion)).toBeDisabled();

  // Une mise à jour de la page ne relit pas la liste.
  const avant = lectures();
  kabiri.demander('atelier', 'AskUserQuestion', { questions: [{ question: 'Quelle base ?' }] });
  await expect(page.getByText("L'atelier te pose une question.")).toBeVisible();
  expect(lectures()).toBe(avant);
  await expect(agents(page, 'context7')).toBeFocused();

  // Les choix restent après un redémarrage.
  await kabiri.couper();
  await kabiri.relancer();
  await page.reload();
  await coches(page, notion, false, false, true);
  await expect(agents(page, notion)).toBeDisabled();
  await coches(page, 'context7', true, true);
  // Désactivé à l'ouverture : Kabiri ne le démarre pas, son état n'est pas connu.
  await expect(pastille(page, notion)).toHaveText('Désactivé');
  await sessions(page, notion).check();
  await expect(pastille(page, notion)).toHaveText('État inconnu');
  await expect(page.getByRole('status').filter({ hasText: 'Choix enregistré' })).toHaveText(
    `Choix enregistré pour ${notion}. Rouvre cet onglet pour voir son état.`,
  );

  // L'onglet rouvert relit la liste : les autres états en mots, l'ordre sans tenir compte des
  // majuscules, et sans playwright pas de phrase sur le designer.
  await onglet(page, 'Kanban').click();
  faux('liste', [
    mcp('Zulip', 'pending'),
    mcp('beta', 'disabled'),
    mcp('alpha', 'autre-chose'),
    mcp('toString', 'toString'),
  ]);
  await onglet(page, 'Configuration').click();
  await expect(lignes(page)).toHaveCount(4);
  expect(await nomsDesLignes(page)).toEqual(['alpha', 'beta', 'toString', 'Zulip']);
  await expect(lignes(page).locator('.pastille-s')).toHaveText([
    'État inconnu',
    'Désactivé dans Claude Code',
    'État inconnu',
    'Connexion en cours',
  ]);
  await expect(page.getByText(DESIGNER)).toHaveCount(0);
});

test('REQ046_AC13_AC14_AC17_AC18_AC22_REQ073_AC9 : aucun MCP, choix refusé, fichier illisible, téléphone et Kabiri arrêté', async ({
  page,
}) => {
  faux('liste', []);
  await page.goto(`${kabiri.adresse}/#/configuration`);
  await expect(
    page.getByText('Aucun MCP dans ce projet. Ajoute-en un dans Claude Code, puis rouvre cet onglet.', {
      exact: true,
    }),
  ).toBeVisible();
  await expect(page.getByRole('table')).toHaveCount(0);
  // Les seules cartes sont celles des réglages et des modèles.
  await expect(page.locator('.contenu .carte h3')).toHaveText(CARTES);
  await expect(page.locator('.contenu .carte')).toHaveCount(4);

  const long = 'recettes-'.padEnd(60, 'x');
  faux('liste', [mcp('context7'), mcp('notion'), mcp(long)]);
  await onglet(page, 'Kanban').click();
  await page.setViewportSize({ width: 390, height: 844 });
  await onglet(page, 'Configuration').click();
  await expect(lignes(page)).toHaveCount(3);
  for (const nom of ['context7', 'notion', long]) {
    for (const boite of [sessions(page, nom), agents(page, nom), discussion(page, nom)]) {
      await boite.scrollIntoViewIfNeeded();
      await expect(boite).toBeInViewport({ ratio: 1 });
    }
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  await page.setViewportSize({ width: 1280, height: 720 });

  // Refusé : les cases de la ligne reviennent, la cause sous le nom, sans double point.
  await agents(page, 'context7').check();
  await enregistre(page, 'context7');
  kabiri.ecrire('mcp.json', 'abîmé');
  await sessions(page, 'context7').click();
  const erreur = lignes(page).filter({ hasText: 'context7' }).locator('th .erreur[role=alert]');
  await expect(erreur).toHaveText(`Choix non enregistré : ${MESSAGE} Réessaie.`);
  await coches(page, 'context7', true, true);
  await expect(pastille(page, 'context7')).toHaveText('Connecté');
  await discussion(page, 'context7').click();
  await expect(erreur).toHaveText(`Choix non enregistré : ${MESSAGE} Réessaie.`);
  await coches(page, 'context7', true, true);
  await expect(agents(page, 'context7')).toBeEnabled();
  await coches(page, 'notion', true, false);
  await expect(page.getByRole('status').filter({ hasText: 'Choix enregistré' })).toHaveCount(0);
  // L'erreur part au choix suivant sur la ligne.
  retirer('mcp.json');
  await agents(page, 'context7').uncheck();
  await enregistre(page, 'context7');
  await expect(erreur).toHaveText('');

  // Un envoi à la fois : les suivants attendent, avec les trois cases de leur ligne.
  const { retenus, envoye } = await retenirEnvois(page, '**/api/mcp');
  await sessions(page, 'notion').click();
  // Avant toute réponse de Kabiri.
  await expect(pastille(page, 'notion')).toHaveText('Désactivé');
  await agents(page, 'context7').click();
  await sessions(page, 'notion').click();
  // Chaque case montre déjà le nouveau choix.
  await coches(page, 'notion', true, false);
  await coches(page, 'context7', true, true);
  expect(await envoye(0)).toEqual({ nom: 'notion', sessions: false, agents: false, discussion: false });
  await retenus[0].continue();
  expect(await envoye(1)).toEqual({ nom: 'context7', sessions: true, agents: true, discussion: false });
  await retenus[1].continue();
  expect(await envoye(2)).toEqual({ nom: 'notion', sessions: true, agents: false, discussion: false });
  await retenus[2].continue();
  await enregistre(page, 'notion');

  // Échoué : la ligne revient à son dernier choix enregistré, et le choix fait ensuite dessus
  // n'est pas envoyé ; celui d'une autre ligne part.
  await sessions(page, 'notion').click();
  await agents(page, long).click();
  await sessions(page, 'notion').click();
  await sessions(page, 'notion').click();
  await envoye(3);
  await expect(pastille(page, 'notion')).toHaveText('Désactivé');
  await retenus[3].abort();
  // Échoué : l'état d'avant revient.
  await expect(pastille(page, 'notion')).toHaveText('Connecté');
  expect(await envoye(4)).toEqual({ nom: long, sessions: true, agents: true, discussion: false });
  await retenus[4].continue();
  await enregistre(page, long);
  // Une case de la discussion échoue comme les autres.
  await discussion(page, 'context7').click();
  await coches(page, 'context7', true, true, true);
  expect(await envoye(5)).toEqual({
    nom: 'context7',
    sessions: true,
    agents: true,
    discussion: true,
  });
  await retenus[5].abort();
  await coches(page, 'context7', true, true);
  await expect(erreur).toHaveText('Choix non enregistré : Kabiri ne répond pas. Réessaie.');
  await coches(page, 'notion', true, false);
  await expect(lignes(page).filter({ hasText: 'notion' }).getByRole('alert')).toHaveText(
    'Choix non enregistré : Kabiri ne répond pas. Réessaie.',
  );
  expect(retenus).toHaveLength(6);
  await page.unroute('**/api/mcp');

  // Fichier illisible : l'avis et « Réessayer », sans tableau.
  kabiri.ecrire('mcp.json', 'abîmé');
  await onglet(page, 'Kanban').click();
  await onglet(page, 'Configuration').click();
  const illisible = page.getByRole('alert').filter({ hasText: 'Aucune session' });
  await expect(illisible.locator('span')).toHaveText(`Aucune session ne démarre. ${MESSAGE}`);
  await expect(page.getByRole('table')).toHaveCount(0);
  await expect(page.getByText("Tes choix enregistrés n'ont pas changé.")).toHaveCount(0);
  retirer('mcp.json');
  await illisible.getByRole('button', { name: 'Réessayer', exact: true }).click();
  await expect(lignes(page)).toHaveCount(3);
  await expect(illisible).toHaveCount(0);

  // Une réponse arrivée après un changement d'onglet ne dessine rien.
  await onglet(page, 'Kanban').click();
  retenir();
  await onglet(page, 'Configuration').click();
  await expect(page.getByText(LECTURE)).toBeVisible();
  await onglet(page, 'Kanban').click();
  const reponse = page.waitForResponse('**/donnees/mcp.json');
  await liberer();
  await (await reponse).finished();
  await expect(bouton(page, 'Nouveau ticket')).toBeVisible();
  await expect(titre(page)).toHaveCount(0);
  await expect(page.getByRole('table')).toHaveCount(0);

  // Kabiri arrêté : la liste reste, toutes les cases désactivées.
  await onglet(page, 'Configuration').click();
  await expect(lignes(page)).toHaveCount(3);
  await sessions(page, 'notion').uncheck();
  await enregistre(page, 'notion');
  await kabiri.couper();
  const cases = page.getByRole('table').getByRole('checkbox');
  await expect(sessions(page, 'context7')).toBeDisabled();
  await expect(lignes(page)).toHaveCount(3);
  await expect(cases).toHaveCount(9);
  for (const boite of await cases.all()) await expect(boite).toHaveAttribute('disabled', '');
  // Pas encore lue : le titre seul, et la lecture part au retour de Kabiri.
  await onglet(page, 'Kanban').click();
  await onglet(page, 'Configuration').click();
  await expect(titre(page)).toBeVisible();
  // Le titre et les trois cartes, rien des MCP : leur partie, sous les cartes, est vide.
  await expect(page.locator('.contenu section > .pile > :not(.carte)')).toBeEmpty();
  await kabiri.relancer();
  await expect(lignes(page)).toHaveCount(3);
  await expect(sessions(page, 'context7')).toBeEnabled();
  await expect(agents(page, 'notion')).toBeDisabled();
});

// Les modèles (REQ-048).
const FICHIER = 'modeles.json';
const modele = (nom, parametres = {}, { titre = '' } = {}) => ({
  nom,
  titre,
  texte: ['Demande', ...Object.keys(parametres).map((p) => `\${${p}}`)].join(' '),
  parametres: Object.entries(parametres).map(([p, type]) => ({ nom: p, type })),
});
const poserModeles = (...modeles) => kabiri.ecrire(FICHIER, JSON.stringify({ modeles }));
const modelesEcrits = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri', FICHIER), 'utf8')).modeles;

const carteModeles = (page) =>
  page.locator('.contenu .carte.modeles');
const elements = (page) => carteModeles(page).getByRole('listitem');
const modifier = (page, nom) => bouton(page, `Modifier le modèle ${nom}`);
const confirmation = (page) => carteModeles(page).getByRole('status');
const panneauModele = (page) => page.getByRole('dialog');
const saisies = (page) => {
  const p = panneauModele(page);
  return {
    nom: p.getByRole('textbox', { name: 'Nom du modèle', exact: true }),
    titre: p.getByRole('textbox', { name: 'Titre du ticket (facultatif)', exact: true }),
    demande: p.getByRole('textbox', { name: 'Demande', exact: true }),
    // La pile des toasts est aussi un `status`.
    trouves: p.locator('p[role="status"]'),
    enregistrer: p.getByRole('button', { name: 'Enregistrer le modèle', exact: true }),
    supprimer: p.getByRole('button', { name: 'Supprimer le modèle', exact: true }),
    type: (nom) => p.getByRole('combobox', { name: `Type de ${nom}`, exact: true }),
    noms: p.locator('ul.elements code'),
  };
};
// Clique « Supprimer le modèle », répond à la confirmation et rend sa question.
const supprimerModele = async (page, accepter) => {
  const ouverte = page.waitForEvent('dialog');
  const clic = saisies(page).supprimer.click();
  const dialogue = await ouverte;
  const question = dialogue.message();
  await (accepter ? dialogue.accept() : dialogue.dismiss());
  await clic;
  return question;
};
const questionSuppression = (nom) =>
  `Supprimer le modèle «\u00a0${nom}\u00a0» ? C'est définitif. Les tickets déjà créés ne changent pas.`;
const enErreur = async (saisie, message) => {
  await expect(saisie).toHaveAttribute('aria-invalid', 'true');
  await expect(saisie.locator('..').getByRole('alert')).toHaveText(message);
};
const malEcrit = (passage) =>
  `« ${passage} » est mal écrit. Utilise des lettres sans accent, des chiffres et _, sans commencer par un chiffre.`;

test('REQ048_AC1_AC4_AC11_AC12_AC13_AC14_AC15 : créer puis modifier un modèle (P-014)', async ({
  page,
}) => {
  poserModeles(
    modele('Nettoyer', { quoi: 'court' }),
    modele('mettre à jour les bibliothèques'),
    modele('Corriger un bug', { ecran: 'court', effet: 'long', date: 'date' }),
  );
  faux('liste', [mcp('context7')]);
  retenir();
  await page.goto(`${kabiri.adresse}/#/configuration`);

  // La carte est là avant que les MCP soient lus, puis au-dessus d'eux, sous celle des questions.
  const carte = carteModeles(page);
  await expect(page.getByText(LECTURE)).toBeVisible();
  await expect(carte.getByRole('heading', { level: 3 })).toHaveText('Modèles de tickets');
  await expect(carte).toContainText(
    'Un modèle garde une demande que tu fais souvent. Tu le choisis dans « Nouveau ticket ».',
  );
  await expect(elements(page).locator('span')).toHaveText([
    'Corriger un bug3 paramètres',
    'mettre à jour les bibliothèquesAucun paramètre',
    'Nettoyer1 paramètre',
  ]);
  for (const nom of ['Corriger un bug', 'mettre à jour les bibliothèques', 'Nettoyer']) {
    await expect(modifier(page, nom)).toHaveText('Modifier');
  }
  await expect(carte.getByRole('button').last()).toHaveText('Nouveau modèle');
  await liberer();
  await expect(lignes(page)).toHaveCount(1);
  await expect(page.locator('.contenu .carte h3')).toHaveText(CARTES);

  // Le panneau d'un nouveau modèle.
  await bouton(page, 'Nouveau modèle').click();
  const p = panneauModele(page);
  const s = saisies(page);
  await expect(p.getByRole('heading', { level: 1 })).toHaveText('Nouveau modèle');
  await expect(s.nom).toBeFocused();
  await expect(p.getByRole('heading', { level: 2 })).toHaveText('Paramètres');
  await expect(s.trouves).toHaveText('Aucun paramètre.');
  await expect(s.noms).toHaveCount(0);
  await expect(s.enregistrer).toBeEnabled();
  await expect(s.titre).toHaveAttribute(
    'placeholder',
    "Trouvé d'après la demande si tu le laisses vide",
  );
  await expect(s.demande).toHaveAccessibleDescription(
    "Écris ${nom_du_parametre} à la place de ce qui change d'un ticket à l'autre. Le nom prend des lettres sans accent, des chiffres et _.",
  );

  // Les paramètres suivent la saisie, le titre d'abord, sans prendre le focus.
  await s.demande.fill('Importe ');
  await s.demande.pressSequentially('${max}');
  await expect(s.demande).toBeFocused();
  await expect(s.trouves).toHaveText('1 paramètre trouvé. Choisis son type.');
  await expect(s.type('max')).toHaveValue('court');
  await expect(s.type('max').getByRole('option')).toHaveText([
    'Texte court',
    'Texte long',
    'Nombre',
    'Date',
  ]);
  await s.type('max').selectOption({ label: 'Nombre' });
  await s.titre.fill('Importer les recettes de ${site}');
  await expect(s.titre).toBeFocused();
  await expect(s.noms).toHaveText(['site', 'max']);
  await expect(s.trouves).toHaveText('2 paramètres trouvés. Choisis le type de chacun.');
  await expect(s.type('max')).toHaveValue('nombre');
  // Retiré puis réécrit, il retrouve son type.
  await s.demande.fill('Importe ');
  await expect(s.noms).toHaveText(['site']);
  await s.demande.fill('Importe ${max} avant le ${date limite}.');
  await expect(s.type('max')).toHaveValue('nombre');
  await expect(s.noms).toHaveText(['site', 'max']);

  // Refusé : chaque champ en faute a son message, le focus va au premier, rien n'est écrit.
  const avant = modelesEcrits();
  await s.nom.fill('corriger un bug');
  await s.enregistrer.click();
  await enErreur(s.nom, 'Ce nom est déjà pris. Choisis-en un autre.');
  await enErreur(s.demande, malEcrit('${date limite}'));
  await expect(s.titre).not.toHaveAttribute('aria-invalid');
  await expect(s.nom).toBeFocused();
  await expect(s.nom).toHaveValue('corriger un bug');
  await expect(s.demande).toHaveValue('Importe ${max} avant le ${date limite}.');
  // Trop long : le texte reste entier.
  const long = { nom: 'n'.repeat(81), titre: 't'.repeat(81), demande: 'd'.repeat(4001) };
  for (const [champ, texte] of Object.entries(long)) {
    await s[champ].fill('');
    await s[champ].focus();
    await page.keyboard.insertText(texte);
    await expect(s[champ]).toHaveValue(texte);
  }
  await s.enregistrer.click();
  await enErreur(s.nom, 'Nom trop long : 80 caractères au plus.');
  await enErreur(s.titre, 'Titre trop long : 80 caractères au plus.');
  await enErreur(s.demande, 'Demande trop longue : 4 000 caractères au plus.');
  await s.nom.fill('Importer un site');
  await s.titre.fill('');
  await s.demande.fill(' ');
  await s.enregistrer.click();
  await enErreur(s.demande, 'Écris la demande du modèle.');
  await expect(s.demande).toBeFocused();
  await expect(s.nom).not.toHaveAttribute('aria-invalid');
  await expect(s.titre).not.toHaveAttribute('aria-invalid');
  await s.nom.fill('');
  await s.enregistrer.click();
  await enErreur(s.nom, 'Donne un nom au modèle.');
  expect(modelesEcrits()).toEqual(avant);

  // Corrigé : le modèle est enregistré avec ses types, sans le paramètre retiré.
  await s.nom.fill('Importer un site');
  await s.titre.fill('Importer les recettes de ${site}');
  const texte = 'Au plus ${recettes_max}, avant le ${date_limite}. ${remarques}';
  await s.demande.fill(texte);
  await s.type('recettes_max').selectOption({ label: 'Nombre' });
  await s.type('date_limite').selectOption({ label: 'Date' });
  await s.type('remarques').selectOption({ label: 'Texte long' });
  await expect(s.trouves).toHaveText('4 paramètres trouvés. Choisis le type de chacun.');
  await s.enregistrer.click();
  await expect(p).toHaveCount(0);
  await expect(confirmation(page)).toHaveText('Modèle « Importer un site » enregistré.');
  await expect(bouton(page, 'Nouveau modèle')).toBeFocused();
  await expect(elements(page).filter({ hasText: 'Importer un site' }).locator('small')).toHaveText(
    '4 paramètres',
  );
  const site = {
    nom: 'Importer un site',
    titre: 'Importer les recettes de ${site}',
    texte,
    parametres: [
      { nom: 'site', type: 'court' },
      { nom: 'recettes_max', type: 'nombre' },
      { nom: 'date_limite', type: 'date' },
      { nom: 'remarques', type: 'long' },
    ],
  };
  expect(modelesEcrits()).toEqual([...avant, site]);

  // Modifier : le panneau est rempli ; fermé, rien ne change et le focus revient.
  await modifier(page, 'Importer un site').click();
  await expect(p.getByRole('heading', { level: 1 })).toHaveText('Modifier le modèle');
  await expect(s.nom).toBeFocused();
  await expect(s.nom).toHaveValue('Importer un site');
  await expect(s.titre).toHaveValue(site.titre);
  await expect(s.demande).toHaveValue(texte);
  await expect(s.noms).toHaveText(['site', 'recettes_max', 'date_limite', 'remarques']);
  await expect(s.type('date_limite')).toHaveValue('date');
  await expect(s.type('remarques')).toHaveValue('long');
  await s.nom.fill('Autre chose');
  await bouton(page, 'Fermer').click();
  await expect(modifier(page, 'Importer un site')).toBeFocused();
  expect(modelesEcrits()).toEqual([...avant, site]);

  // Renommé : le focus va à son bouton « Modifier », sous son nouveau nom.
  await modifier(page, 'Importer un site').click();
  await s.nom.fill('  Zéro import ');
  await s.enregistrer.click();
  await expect(p).toHaveCount(0);
  await expect(confirmation(page)).toHaveText('Modèle « Zéro import » enregistré.');
  await expect(modifier(page, 'Zéro import')).toBeFocused();
  await expect(elements(page)).toHaveCount(4);
  expect(modelesEcrits()).toEqual([...avant, { ...site, nom: 'Zéro import' }]);

  // Enregistré depuis un autre appareil : la liste suit, le focus reste.
  poserModeles(...modelesEcrits(), modele('Ailleurs'));
  await expect(elements(page)).toHaveCount(5);
  await expect(modifier(page, 'Zéro import')).toBeFocused();
});

test('REQ048_AC16_AC17_AC18_AC24 : fichier illisible, Kabiri arrêté et téléphone', async ({ page }) => {
  kabiri.ecrire(FICHIER, 'abîmé');
  faux('liste', [mcp('context7')]);
  await page.goto(`${kabiri.adresse}/#/configuration`);
  const carte = carteModeles(page);
  const nouveau = bouton(page, 'Nouveau modèle');
  const illisible = carte.getByRole('alert');
  await expect(illisible).toHaveText(
    "Les modèles de tickets ne peuvent pas être lus. Le fichier .kabiri/modeles.json est illisible. Kabiri n'y touche pas : répare-le ou supprime-le. Tes tickets se créent et se traitent comme avant.",
  );
  await expect(nouveau).toHaveAttribute('disabled', '');
  await expect(nouveau).toHaveAccessibleDescription(
    "Répare ou supprime d'abord le fichier des modèles.",
  );
  await expect(lignes(page)).toHaveCount(1);
  await expect(sessions(page, 'context7')).toBeEnabled();
  // Supprimé : l'avis part sans recharger.
  retirer(FICHIER);
  await expect(illisible).toHaveCount(0);
  await expect(carte.getByText("Aucun modèle pour l'instant.", { exact: true })).toBeVisible();
  await expect(nouveau).toBeEnabled();

  // Devenu illisible panneau ouvert : le refus de Kabiri, et la saisie reste.
  await nouveau.click();
  const p = panneauModele(page);
  const s = saisies(page);
  await s.nom.fill('Site');
  await s.demande.fill('Importer ${site}');
  kabiri.ecrire(FICHIER, 'abîmé');
  await s.enregistrer.click();
  const refus = p.getByRole('alert').filter({ hasText: 'Modèle non enregistré' });
  await expect(refus).toHaveText(
    'Modèle non enregistré : le fichier .kabiri/modeles.json est illisible. Répare-le ou supprime-le, puis réessaie.',
  );
  await expect(s.nom).toHaveValue('Site');
  await expect(s.demande).toHaveValue('Importer ${site}');
  retirer(FICHIER);
  await expect(illisible).toHaveCount(0);

  // Kabiri ne répond pas.
  await page.route('**/api/modeles', (route) => route.abort());
  await s.enregistrer.click();
  await expect(refus).toHaveText('Modèle non enregistré : Kabiri ne répond pas. Réessaie.');
  await page.unroute('**/api/modeles');

  // Kabiri arrêté, panneau ouvert : le bouton suit l'arrêt et le retour.
  await kabiri.couper();
  await expect(s.enregistrer).toHaveAttribute('disabled', '');
  await expect(s.demande).toHaveValue('Importer ${site}');
  await kabiri.relancer();
  await expect(s.enregistrer).toBeEnabled();
  await s.enregistrer.click();
  await expect(p).toHaveCount(0);

  // La suppression refusée ou sans réponse : le panneau reste, avec la saisie.
  await modifier(page, 'Site').click();
  await s.demande.fill('Saisie gardée');
  const nonSupprime = p.getByRole('alert').filter({ hasText: 'Modèle non supprimé' });
  kabiri.ecrire(FICHIER, 'abîmé');
  await supprimerModele(page, true);
  await expect(nonSupprime).toHaveText(
    'Modèle non supprimé : le fichier .kabiri/modeles.json est illisible. Répare-le ou supprime-le, puis réessaie.',
  );
  await expect(s.demande).toHaveValue('Saisie gardée');
  expect(readFileSync(join(kabiri.dossier, '.kabiri', FICHIER), 'utf8')).toBe('abîmé');
  // Réparé autrement qu'avant : remis à l'identique sans que la surveillance l'ait vu abîmé, il
  // ne serait pas annoncé à une page qui l'a lu ainsi.
  poserModeles(modele('Site', { site: 'court' }, { titre: 'Réparé' }));
  await expect(illisible).toHaveCount(0);
  await page.route('**/api/modeles/supprimer', (route) => route.abort());
  await supprimerModele(page, true);
  await expect(nonSupprime).toHaveText('Modèle non supprimé : Kabiri ne répond pas. Réessaie.');
  await expect(s.demande).toHaveValue('Saisie gardée');
  await page.unroute('**/api/modeles/supprimer');
  await kabiri.couper();
  await expect(s.supprimer).toHaveAttribute('disabled', '');
  await expect(s.enregistrer).toHaveAttribute('disabled', '');
  await kabiri.relancer();
  await expect(s.supprimer).toBeEnabled();
  await bouton(page, 'Fermer').click();

  // Kabiri arrêté : la liste reste, plus rien à actionner.
  await kabiri.couper();
  await expect(nouveau).toHaveAttribute('disabled', '');
  await expect(modifier(page, 'Site')).toHaveAttribute('disabled', '');
  await expect(elements(page)).toHaveCount(1);
  await kabiri.relancer();
  await expect(nouveau).toBeEnabled();
  await expect(modifier(page, 'Site')).toBeEnabled();

  // Sur téléphone, avec des noms longs sans espace.
  const nom = 'n'.repeat(80);
  const parametre = 'p'.repeat(60);
  poserModeles(modele(nom, { [parametre]: 'court' }), modele('Site', { site: 'date' }));
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(modifier(page, nom)).toBeVisible();
  const sansDefiler = async () =>
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  const entier = async (element) => {
    await element.scrollIntoViewIfNeeded();
    await expect(element).toBeInViewport({ ratio: 1 });
  };
  await sansDefiler();
  for (const n of [nom, 'Site']) await entier(modifier(page, n));
  await modifier(page, nom).click();
  await entier(s.type(parametre));
  await entier(s.supprimer);
  expect(await p.evaluate((d) => d.scrollWidth - d.clientWidth)).toBe(0);
  // La confirmation cite le nom long.
  await s.enregistrer.click();
  await expect(confirmation(page)).toHaveText(`Modèle « ${nom} » enregistré.`);
  await sansDefiler();
});

test('REQ048_AC12_AC19_AC22_AC23_AC24_AC25 : supprimer un modèle (P-016)', async ({ page }) => {
  const site = modele('Importer un site', { site: 'court' });
  const bug = modele('Corriger un bug', { effet: 'long' });
  const biblio = modele('Mettre à jour les bibliothèques');
  poserModeles(site, bug, biblio);
  faux('liste', [mcp('context7')]);
  const envois = [];
  page.on('request', (r) => r.url().endsWith('/api/modeles/supprimer') && envois.push(r));
  await page.goto(`${kabiri.adresse}/#/configuration`);
  const p = panneauModele(page);
  const s = saisies(page);

  // « Nouveau modèle » ne propose pas de supprimer.
  await bouton(page, 'Nouveau modèle').click();
  await expect(s.enregistrer).toBeVisible();
  await expect(s.supprimer).toHaveCount(0);
  await bouton(page, 'Fermer').click();
  // Un message précédent, que celui de la suppression remplacera.
  await modifier(page, 'Corriger un bug').click();
  await s.enregistrer.click();
  await expect(confirmation(page)).toHaveText('Modèle « Corriger un bug » enregistré.');

  // La confirmation cite le nom enregistré ; refusée, rien n'est envoyé et la saisie reste.
  await modifier(page, 'Importer un site').click();
  await expect(p.getByRole('button').filter({ hasText: 'le modèle' })).toHaveText([
    'Enregistrer le modèle',
    'Supprimer le modèle',
  ]);
  await s.nom.fill('Autre nom');
  await s.demande.fill(' ');
  await s.enregistrer.click();
  await enErreur(s.demande, 'Écris la demande du modèle.');
  expect(await supprimerModele(page, false)).toBe(questionSuppression('Importer un site'));
  await expect(p).toBeVisible();
  await expect(s.nom).toHaveValue('Autre nom');
  await expect(s.demande).toHaveValue(' ');
  expect(envois).toEqual([]);
  expect(modelesEcrits()).toEqual([site, bug, biblio]);

  // Acceptée, malgré le champ en faute.
  expect(await supprimerModele(page, true)).toBe(questionSuppression('Importer un site'));
  await expect(p).toHaveCount(0);
  await expect(confirmation(page)).toHaveText('Modèle « Importer un site » supprimé.');
  await expect(bouton(page, 'Nouveau modèle')).toBeFocused();
  await expect(elements(page).locator('span')).toHaveText([
    'Corriger un bug1 paramètre',
    'Mettre à jour les bibliothèquesAucun paramètre',
  ]);
  expect(modelesEcrits()).toEqual([bug, biblio]);

  // Il n'est plus proposé dans « Nouveau ticket ».
  await page.goto(`${kabiri.adresse}/#/`);
  await bouton(page, 'Nouveau ticket').click();
  await expect(p.getByRole('combobox', { name: 'Modèle', exact: true }).locator('option')).toHaveText(
    ['Sans modèle', 'Corriger un bug', 'Mettre à jour les bibliothèques'],
  );
  await bouton(page, 'Fermer').click();
  await page.goto(`${kabiri.adresse}/#/configuration`);

  // Retiré ailleurs pendant que son panneau est ouvert : deux refus, rien n'est créé.
  await modifier(page, 'Corriger un bug').click();
  await s.demande.fill('Ma phrase ${effet} ${neuf}');
  await s.type('neuf').selectOption({ label: 'Date' });
  poserModeles(biblio);
  await expect(elements(page)).toHaveCount(1);
  // Rien ne bouge avant une action.
  await expect(p.getByRole('alert')).toHaveCount(0);
  await supprimerModele(page, true);
  const refus = p.getByRole('alert').filter({ hasText: 'Modèle non' });
  await expect(refus).toHaveText(
    'Modèle non supprimé : « Corriger un bug » a déjà été supprimé ou renommé ailleurs. Ferme ce panneau pour voir la liste à jour.',
  );
  // Le message est au-dessus des boutons.
  expect((await refus.boundingBox()).y).toBeLessThan((await s.supprimer.boundingBox()).y);
  await s.enregistrer.click();
  await expect(refus).toHaveText(
    'Modèle non enregistré : « Corriger un bug » a été supprimé ou renommé ailleurs. Ta saisie reste ici : copie-la dans un nouveau modèle pour la garder.',
  );
  await expect(s.nom).toHaveValue('Corriger un bug');
  await expect(s.demande).toHaveValue('Ma phrase ${effet} ${neuf}');
  await expect(s.type('effet')).toHaveValue('long');
  await expect(s.type('neuf')).toHaveValue('date');
  expect(modelesEcrits()).toEqual([biblio]);
  await bouton(page, 'Fermer').click();

  // Le dernier modèle.
  await modifier(page, 'Mettre à jour les bibliothèques').click();
  await supprimerModele(page, true);
  await expect(p).toHaveCount(0);
  await expect(carteModeles(page)).toContainText("Aucun modèle pour l'instant.");
  await expect(bouton(page, 'Nouveau modèle')).toBeFocused();
  expect(modelesEcrits()).toEqual([]);
});

// Le réglage des recommandations (REQ-050).
const REGLAGES = 'reglages.json';
const ACTIVE = 'Réglage activé. Kabiri suit les recommandations dès la prochaine question.';
const DESACTIVE = 'Réglage désactivé. Kabiri te pose toutes les prochaines questions.';
const ILLISIBLE =
  'Le fichier de ce réglage est illisible : toutes les questions te sont posées. Coche la case pour activer de nouveau le réglage : le fichier sera remplacé.';
const poserReglage = (accepterRecommandations) =>
  kabiri.ecrire(REGLAGES, { accepterRecommandations });
const reglageEcrit = () =>
  JSON.parse(readFileSync(join(kabiri.dossier, '.kabiri', REGLAGES), 'utf8'));

test('REQ050_AC1_AC2_AC5_AC10_AC11_AC12_AC15 : accepter les recommandations (P-017)', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['notifications'], { origin: kabiri.adresse });
  await page.addInitScript(espionner);
  faux('liste', [mcp('context7')]);
  retenir();
  await page.goto(`${kabiri.adresse}/#/configuration`);
  const carte = carteQuestions(page);
  const boite = caseReglage(page);
  const confirmation = carte.getByRole('status');

  // La première carte, avant que les MCP soient lus.
  await expect(page.getByText(LECTURE)).toBeVisible();
  await expect(page.locator('.contenu .carte h3')).toHaveText(CARTES);
  await expect(boite).toHaveAccessibleName(REGLAGE);
  await expect(boite).not.toBeChecked();
  await expect(boite).toBeEnabled();
  await expect(boite).toHaveAccessibleDescription(
    'Kabiri choisit pour toi la réponse marquée « (Recommandé) », sans te montrer la question. Cela vaut aussi pour les choix techniques et les maquettes.',
  );
  await expect(carte.locator('p.aide:not([role])')).toHaveText([
    "Ce choix vaut pour toutes les sessions du projet. Il est enregistré tout de suite et s'applique dès la prochaine question, même dans une session en cours.",
    "Les questions sans recommandation claire et les demandes d'autorisation te sont toujours posées.",
  ]);
  await expect(confirmation).toHaveText('');
  await expect(carte.getByRole('alert')).toHaveCount(0);
  await expect(carte.getByRole('button')).toHaveCount(0);
  await liberer();
  await expect(lignes(page)).toHaveCount(1);
  await expect(page.locator('.contenu .carte h3')).toHaveText(CARTES);

  // Un clic sur le texte, puis sur la case : enregistré aussitôt.
  await carte.getByText(REGLAGE, { exact: true }).click();
  await expect(boite).toBeChecked();
  await expect(confirmation).toHaveText(ACTIVE);
  expect(reglageEcrit()).toEqual({ accepterRecommandations: true });
  await boite.click();
  await expect(boite).not.toBeChecked();
  await expect(confirmation).toHaveText(DESACTIVE);
  expect(reglageEcrit()).toEqual({ accepterRecommandations: false });

  // Au clavier : Tab, Espace, et le focus reste.
  await titre(page).focus();
  await page.keyboard.press('Tab');
  await expect(boite).toBeFocused();
  await page.keyboard.press('Space');
  await expect(confirmation).toHaveText(ACTIVE);
  await expect(boite).toBeChecked();
  await expect(boite).toBeFocused();

  // Quitter l'onglet retire la confirmation, pas le choix.
  await onglet(page, 'Kanban').click();
  await onglet(page, 'Configuration').click();
  await expect(boite).toBeChecked();
  await expect(confirmation).toHaveText('');

  // Le choix reste après un redémarrage.
  await kabiri.couper();
  await kabiri.relancer();
  await page.reload();
  await expect(boite).toBeChecked();

  // La question recommandée est répondue sans la page ; l'autorisation s'y affiche.
  const question = {
    question: 'Quelle bibliothèque pour lire les pages ?',
    header: 'Bibliothèque',
    options: [{ label: 'scraper (Recommandé)' }, { label: 'select' }],
  };
  const reponse = await kabiri.demander('7', 'AskUserQuestion', { questions: [question] });
  expect(reponse.updatedInput.answers).toEqual({ [question.question]: 'scraper (Recommandé)' });
  kabiri.demander('7', 'Bash', { command: 'curl https://exemple.fr' });
  const avis = page.getByRole('status').filter({ hasText: '#7' });
  await expect(avis).toContainText('#7 demande une autorisation. Bash');
  await expect(avis).toHaveCount(1);
  await expect(page.getByText(question.question)).toHaveCount(0);
  // Une seule notification, celle de l'autorisation.
  await expect.poll(async () => (await annonces(page)).length).toBe(1);
  expect((await annonces(page))[0].join(' ')).toContain('autorisation');
});

test('REQ050_AC8_AC13_AC14_AC15_AC16 : choix refusé, fichier illisible, Kabiri arrêté, autre appareil et téléphone', async ({
  page,
}) => {
  faux('liste', [mcp('context7')]);
  await page.goto(`${kabiri.adresse}/#/configuration`);
  const carte = carteQuestions(page);
  const boite = caseReglage(page);
  const confirmation = carte.getByRole('status');
  const alerte = carte.getByRole('alert');
  await expect(lignes(page)).toHaveCount(1);

  // Un envoi à la fois : les clics attendent.
  const { retenus, envoye } = await retenirEnvois(page, '**/api/reglages');

  // Refusé : la case revient, le clic en attente est abandonné.
  await boite.click();
  await boite.click();
  await boite.click();
  // Une mise à jour de la page pendant l'envoi ne remet pas la case en arrière.
  poserModeles(modele('Ailleurs'));
  await expect(elements(page)).toHaveCount(1);
  await expect(boite).toBeChecked();
  expect(await envoye(0)).toEqual({ accepterRecommandations: true });
  await retenus[0].fulfill({ status: 500, json: { erreur: 'disque plein.' } });
  await expect(alerte).toHaveText('Choix non enregistré : disque plein. Réessaie.');
  await expect(boite).not.toBeChecked();
  await expect(confirmation).toHaveText('');

  // Le message part au choix suivant ; deux clics, deux envois, l'un après l'autre.
  await boite.click();
  await expect(alerte).toHaveCount(0);
  await boite.click();
  expect(await envoye(1)).toEqual({ accepterRecommandations: true });
  expect(retenus).toHaveLength(2);
  await retenus[1].continue();
  expect(await envoye(2)).toEqual({ accepterRecommandations: false });
  await retenus[2].continue();
  await expect(confirmation).toHaveText(DESACTIVE);
  await expect(boite).not.toBeChecked();

  // Sans réponse.
  await boite.click();
  await envoye(3);
  await retenus[3].abort();
  await expect(alerte).toHaveText('Choix non enregistré : Kabiri ne répond pas. Réessaie.');
  await expect(boite).not.toBeChecked();
  await expect(confirmation).toHaveText('');
  await page.unroute('**/api/reglages');
  await boite.click();
  await expect(confirmation).toHaveText(ACTIVE);
  await expect(alerte).toHaveCount(0);

  // Changé sur un autre appareil : la case suit, la confirmation devenue fausse part. La
  // surveillance doit d'abord avoir vu le choix fait ici : un autre changement l'atteste.
  poserModeles(modele('Ailleurs'), modele('Encore'));
  await expect(elements(page)).toHaveCount(2);
  await expect(confirmation).toHaveText(ACTIVE);
  poserReglage(false);
  await expect(boite).not.toBeChecked();
  await expect(confirmation).toHaveText('');
  poserReglage(true);
  await expect(boite).toBeChecked();
  await expect(confirmation).toHaveText('');

  // Fichier illisible : décochée, utilisable ; le message part une fois le fichier supprimé…
  kabiri.ecrire(REGLAGES, 'abîmé');
  await expect(alerte).toHaveText(ILLISIBLE);
  await expect(boite).not.toBeChecked();
  await expect(boite).toBeEnabled();
  retirer(REGLAGES);
  await expect(alerte).toHaveCount(0);
  // … ou réparé…
  kabiri.ecrire(REGLAGES, 'abîmé');
  await expect(alerte).toHaveText(ILLISIBLE);
  poserReglage(true);
  await expect(alerte).toHaveCount(0);
  await expect(boite).toBeChecked();
  // … ou après un choix réussi, qui le remplace. Refusé, seul l'échec s'affiche.
  kabiri.ecrire(REGLAGES, 'abîmé');
  await expect(alerte).toHaveText(ILLISIBLE);
  await page.route('**/api/reglages', (route) => route.abort());
  await boite.click();
  await expect(alerte).toHaveText('Choix non enregistré : Kabiri ne répond pas. Réessaie.');
  await expect(boite).not.toBeChecked();
  await page.unroute('**/api/reglages');
  await boite.click();
  await expect(confirmation).toHaveText(ACTIVE);
  await expect(alerte).toHaveCount(0);
  await expect(boite).toBeChecked();
  expect(reglageEcrit()).toEqual({ accepterRecommandations: true });

  // La carte reste quand les modèles et les MCP ne peuvent pas être lus.
  kabiri.ecrire(FICHIER, 'abîmé');
  kabiri.ecrire('mcp.json', 'abîmé');
  await onglet(page, 'Kanban').click();
  await onglet(page, 'Configuration').click();
  await expect(page.getByRole('alert').filter({ hasText: 'Aucune session' })).toBeVisible();
  await expect(carteModeles(page).getByRole('alert')).toBeVisible();
  await expect(page.locator('.contenu .carte h3')).toHaveText(CARTES);
  await expect(boite).toBeChecked();

  // Kabiri arrêté : la case garde son état, désactivée.
  await kabiri.couper();
  await expect(boite).toHaveAttribute('disabled', '');
  await expect(boite).toBeChecked();
  await kabiri.relancer();
  await expect(boite).toBeEnabled();

  // Sur téléphone.
  await page.setViewportSize({ width: 390, height: 844 });
  await carte.scrollIntoViewIfNeeded();
  await expect(carte).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
});

// Le nombre de développements en même temps (REQ-099).
const DEV_ILLISIBLE =
  'Le fichier de ce réglage est illisible : un seul développement à la fois. Choisis 1 ou 2 : le fichier sera remplacé.';
const UN = 'Choix enregistré : 1 développement à la fois.';
const DEUX = 'Choix enregistré : 2 développements en même temps.';

test('REQ099_AC1_AC8_AC9_AC10 : régler le nombre de développements en même temps', async ({ page }) => {
  faux('liste', [mcp('context7')]);
  await page.goto(`${kabiri.adresse}/#/configuration`);
  // Juste sous « Questions des sessions ».
  await expect(page.locator('.contenu .carte h3')).toHaveText(CARTES);
  const groupe = page.getByRole('radiogroup', { name: DEVELOPPEMENTS, exact: true });
  await expect(groupe).toBeVisible();
  const un = groupe.getByRole('radio', { name: '1 développement', exact: true });
  const deux = groupe.getByRole('radio', { name: '2 développements', exact: true });
  const confirmation = groupe.getByRole('status');
  const alerte = groupe.getByRole('alert');

  // Sans choix enregistré : 2, rien d'écrit, sans message.
  await expect(groupe.getByRole('radio')).toHaveCount(2);
  await expect(deux).toBeChecked();
  await expect(un).not.toBeChecked();
  await expect(un).toHaveAccessibleDescription("Les demandes sont développées l'une après l'autre.");
  await expect(deux).toHaveAccessibleDescription(
    "Deux demandes avancent ensemble si aucune n'attend l'autre. Le budget Claude part plus vite.",
  );
  await expect(groupe.locator('p.aide:not([role])')).toHaveText([
    "Ce choix vaut pour ce projet. Il est enregistré tout de suite et s'applique au prochain départ. Les tickets en cours vont jusqu'au bout.",
    "Sans dépôt git, sans commit ou avec des sous-modules, Kabiri n'en développe qu'une, quel que soit ton choix.",
  ]);
  await expect(confirmation).toHaveText('');
  await expect(alerte).toHaveCount(0);
  await expect(groupe.getByRole('button')).toHaveCount(0);
  expect(existsSync(join(kabiri.dossier, '.kabiri', REGLAGES))).toBe(false);

  // Au clavier : Tab entre dans le groupe, les flèches changent le choix, seul envoyé.
  const { retenus, envoye } = await retenirEnvois(page, '**/api/reglages');
  await caseReglage(page).focus();
  await page.keyboard.press('Tab');
  await expect(deux).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(un).toBeFocused();
  await expect(un).toBeChecked();
  expect(await envoye(0)).toEqual({ developpements: 1 });
  await retenus[0].continue();
  await expect(confirmation).toHaveText(UN);
  await expect(un).toBeFocused();
  expect(reglageEcrit()).toEqual({ accepterRecommandations: false, developpements: 1 });
  await page.keyboard.press('ArrowDown');
  await expect(deux).toBeFocused();
  expect(await envoye(1)).toEqual({ developpements: 2 });
  await retenus[1].continue();
  await expect(confirmation).toHaveText(DEUX);
  expect(reglageEcrit()).toEqual({ accepterRecommandations: false, developpements: 2 });

  // Refusé, puis sans réponse : le choix d'avant est de nouveau coché.
  await un.click();
  await envoye(2);
  await retenus[2].fulfill({ status: 500, json: { erreur: 'disque plein.' } });
  await expect(alerte).toHaveText('Choix non enregistré : disque plein. Réessaie.');
  await expect(deux).toBeChecked();
  await expect(un).not.toBeChecked();
  await expect(confirmation).toHaveText('');
  await un.click();
  await expect(alerte).toHaveCount(0);
  await envoye(3);
  await retenus[3].abort();
  await expect(alerte).toHaveText('Choix non enregistré : Kabiri ne répond pas. Réessaie.');
  await expect(deux).toBeChecked();
  await page.unroute('**/api/reglages');
  await un.click();
  await expect(confirmation).toHaveText(UN);
  await expect(alerte).toHaveCount(0);

  // Kabiri arrêté : désactivés. Le choix reste après un redémarrage.
  await kabiri.couper();
  await expect(un).toHaveAttribute('disabled', '');
  await expect(deux).toHaveAttribute('disabled', '');
  await expect(un).toBeChecked();
  await kabiri.relancer();
  await page.reload();
  await expect(un).toBeChecked();
  await expect(un).toBeEnabled();
  await expect(deux).toBeEnabled();

  // Changé ailleurs : suivi, sans message.
  await un.click();
  await deux.click();
  await expect(confirmation).toHaveText(DEUX);
  kabiri.ecrire(REGLAGES, { accepterRecommandations: false, developpements: 1 });
  await expect(un).toBeChecked();
  await expect(confirmation).toHaveText('');

  // Fichier illisible : aucun coché, utilisables ; les messages des deux cartes partent ensemble.
  const questions = carteQuestions(page).getByRole('alert');
  const illisible = async () => {
    kabiri.ecrire(REGLAGES, 'abîmé');
    await expect(alerte).toHaveText(DEV_ILLISIBLE);
    await expect(questions).toHaveText(ILLISIBLE);
    for (const radio of [un, deux]) {
      await expect(radio).not.toBeChecked();
      await expect(radio).toBeEnabled();
    }
  };
  const repare = async () => {
    await expect(alerte).toHaveCount(0);
    await expect(questions).toHaveCount(0);
  };
  await illisible();
  await un.click();
  await expect(confirmation).toHaveText(UN);
  await repare();
  expect(reglageEcrit()).toEqual({ accepterRecommandations: false, developpements: 1 });
  await illisible();
  await caseReglage(page).click();
  await repare();
  await expect(deux).toBeChecked();
  // Ou le fichier réparé, puis supprimé, sans recharger la page.
  await illisible();
  kabiri.ecrire(REGLAGES, { accepterRecommandations: false, developpements: 1 });
  await repare();
  await expect(un).toBeChecked();
  await illisible();
  retirer(REGLAGES);
  await repare();
  await expect(deux).toBeChecked();
});

// Le taux de l'euro (REQ-109).
const NOUVEAU_TAUX = 'Nouveau taux, en euros pour 1 dollar';
const SAISIE_REFUSEE = 'Écris un nombre plus grand que 0, par exemple 0,92.';
const ENREGISTRE = 'Taux enregistré. Tous les coûts sont à jour.';
const RETABLI = 'Taux de Kabiri rétabli. Tous les coûts sont à jour.';
const DEJA = 'Le taux de Kabiri est déjà utilisé.';
const TAUX_ILLISIBLE =
  'Le fichier de ce réglage est illisible : Kabiri utilise son propre taux. Enregistre un taux : le fichier sera remplacé.';
// Sans choix dans ce processus : le taux de Kabiri.
const KABIRI = tauxUtilise();
const DE_KABIRI = `Taux utilisé : ${ecrireTaux(KABIRI.valeur)} € pour 1 dollar, relevé le ${dateEntiere(KABIRI.date)} par la Banque centrale européenne.`;
const choisiLe = (valeur, date) =>
  `Taux utilisé : ${valeur} € pour 1 dollar, choisi le ${dateEntiere(date)}.`;

const carteTaux = (page) => {
  const carte = page
    .locator('.contenu .carte')
    .filter({ has: page.getByRole('heading', { name: TAUX, exact: true }) });
  return {
    carte,
    utilise: carte.locator('p.taux'),
    champ: carte.getByLabel(NOUVEAU_TAUX, { exact: true }),
    enregistrer: bouton(carte, 'Enregistrer le taux'),
    revenir: bouton(carte, 'Revenir au taux de Kabiri'),
    confirmation: carte.getByRole('status'),
    alerte: carte.getByRole('alert'),
  };
};

test('REQ109_AC2_AC5_AC6_AC11_AC12_AC13_AC14_AC15 : choisir son taux (P-031)', async ({
  page,
  context,
}) => {
  const demande = commande('08', 'improve', {
    version: 'v0.1.0',
    agents: [{ agent: 'developer', modele: 'claude-opus-5-6', appels: 1, usd: 10 }],
  });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.ecrire('factory/suivis/historique.js', historique([demande]));
  faux('liste', [mcp('context7')]);
  await page.goto(`${kabiri.adresse}/#/configuration`);
  const ici = carteTaux(page);

  // La carte, au taux de Kabiri.
  await expect(page.locator('.contenu .carte h3')).toHaveText(CARTES);
  await expect(ici.carte.locator('p.aide:not([role])').first()).toHaveText(
    'Claude donne les coûts en dollars. Kabiri les montre en euros, avec ce taux. Un nouveau taux change tout de suite tous les coûts du projet, même les anciens.',
  );
  await expect(ici.utilise).toHaveText(DE_KABIRI);
  await expect(ici.utilise.locator('b')).toHaveText(
    `${ecrireTaux(KABIRI.valeur)} € pour 1 dollar`,
  );
  await expect(ici.champ).toHaveValue('');
  await expect(ici.champ).toHaveAttribute('placeholder', 'Par exemple 0,92');
  await expect(ici.champ).toHaveAttribute('inputmode', 'decimal');
  await expect(ici.champ).toHaveAttribute('type', 'text');
  await expect(ici.enregistrer).toBeEnabled();
  await expect(ici.revenir).toHaveAttribute('disabled', '');
  await expect(ici.revenir).toHaveAccessibleDescription(DEJA);
  await expect(ici.carte.getByText(DEJA)).toBeVisible();

  // Une saisie invalide ne part pas.
  const { retenus, envoye } = await retenirEnvois(page, '**/api/reglages');
  for (const saisie of ['zéro', '', '1e3']) {
    await ici.champ.fill(saisie);
    await ici.champ.press('Enter');
    await expect(ici.alerte).toHaveText(SAISIE_REFUSEE);
    await expect(ici.champ).toHaveValue(saisie);
    await expect(ici.champ).toHaveAttribute('aria-invalid', 'true');
    await expect(ici.champ).toHaveAccessibleDescription(SAISIE_REFUSEE);
    await expect(ici.champ).toBeFocused();
    await expect(ici.confirmation).toHaveText('');
  }
  expect(retenus).toHaveLength(0);

  // Une seconde page reste ouverte sur un coût.
  const autre = await context.newPage();
  await autre.goto(`${kabiri.adresse}/#/`);
  const livree = autre.locator('.col-k .ticket', { hasText: 'v0.1.0' });
  await expect(livree).toContainText(montant(10));
  // À l'arrière-plan, chaque clic attendrait le dessin suivant pendant une seconde.
  await page.bringToFront();

  // « Enregistrer le taux » : les deux boutons attendent la réponse.
  await ici.champ.fill('0,90');
  await ici.enregistrer.click();
  expect(await envoye(0)).toEqual({ taux: 0.9 });
  const envoi = bouton(ici.carte, 'Envoi…');
  await expect(envoi).toHaveAttribute('type', 'submit');
  await expect(envoi).toBeDisabled();
  await expect(ici.revenir).toBeDisabled();
  await expect(ici.alerte).toHaveCount(0);
  await expect(ici.champ).not.toHaveAttribute('aria-invalid');
  await retenus[0].continue();
  await expect(ici.confirmation).toHaveText(ENREGISTRE);
  const { date } = reglageEcrit().taux;
  await expect(ici.utilise).toHaveText(choisiLe('0,90', date));
  await expect(ici.champ).toHaveValue('');
  await expect(ici.champ).toBeFocused();
  await expect(ici.enregistrer).toBeEnabled();
  await expect(ici.revenir).toBeEnabled();
  await expect(ici.revenir).toHaveAccessibleDescription('');
  await expect(ici.carte.getByText(DEJA)).toBeHidden();
  await expect(livree).toContainText('9,00 €');
  await page.unroute('**/api/reglages');

  // Quitter l'onglet retire la confirmation, pas le choix.
  await onglet(page, 'Kanban').click();
  await onglet(page, 'Configuration').click();
  await expect(ici.utilise).toHaveText(choisiLe('0,90', date));
  await expect(ici.confirmation).toHaveText('');
  // Entrée enregistre aussi.
  await ici.champ.fill('0.85');
  await ici.champ.press('Enter');
  await expect(ici.confirmation).toHaveText(ENREGISTRE);
  await expect(ici.champ).toBeFocused();

  // Changé sur l'autre page : le taux suit et la confirmation part.
  await onglet(autre, 'Configuration').click();
  const ailleurs = carteTaux(autre);
  await ailleurs.champ.fill('0,8');
  await ailleurs.champ.press('Enter');
  await expect(ailleurs.confirmation).toHaveText(ENREGISTRE);
  await expect(ici.utilise).toHaveText(choisiLe('0,80', reglageEcrit().taux.date));
  await expect(ici.confirmation).toHaveText('');

  // Une saisie en cours sur l'autre page : rien ne la touche.
  await ailleurs.champ.fill('0,75');
  await ailleurs.champ.evaluate((saisie) => saisie.setSelectionRange(1, 1));
  await autre.setViewportSize({ width: 1280, height: 400 });
  await autre.evaluate(() => window.scrollTo(0, 250));
  const defilement = () => autre.evaluate(() => window.scrollY);
  expect(await defilement()).toBe(250);
  await page.bringToFront();
  await ici.revenir.click();
  await expect(ici.confirmation).toHaveText(RETABLI);
  await expect(ici.utilise).toHaveText(DE_KABIRI);
  await expect(ici.champ).toBeFocused();
  await expect(ici.revenir).toHaveAttribute('disabled', '');
  await expect(ici.revenir).toHaveAccessibleDescription(DEJA);
  expect(reglageEcrit()).not.toHaveProperty('taux');
  await expect(ailleurs.utilise).toHaveText(DE_KABIRI);
  await expect(ailleurs.confirmation).toHaveText('');
  await expect(ailleurs.champ).toHaveValue('0,75');
  await expect(ailleurs.champ).toBeFocused();
  expect(await ailleurs.champ.evaluate((saisie) => saisie.selectionStart)).toBe(1);
  expect(await defilement()).toBe(250);
  await autre.close();

  // Sur téléphone, dans les deux thèmes.
  await page.setViewportSize({ width: 390, height: 844 });
  for (const theme of ['Passer au thème clair', 'Passer au thème sombre']) {
    await bouton(page, theme).click();
    await ici.carte.scrollIntoViewIfNeeded();
    await expect(ici.carte).toBeInViewport({ ratio: 1 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  }
});

test('REQ109_AC7_AC16 : échec, fichier de réglages illisible et Kabiri arrêté', async ({ page }) => {
  choisirTaux(kabiri);
  faux('liste', [mcp('context7')]);
  await page.goto(`${kabiri.adresse}/#/configuration`);
  const { carte, utilise, champ, enregistrer, revenir, confirmation, alerte } = carteTaux(page);
  const choisi = choisiLe('0,90', '2026-12-31');
  await expect(utilise).toHaveText(choisi);

  // Échec : la saisie et le taux restent, le focus revient au bouton.
  await page.route('**/api/reglages', (route) =>
    route.fulfill({ status: 500, json: { erreur: 'disque plein.' } }),
  );
  await champ.fill('0,8');
  await enregistrer.click();
  await expect(alerte).toHaveText('Taux non enregistré : disque plein. Réessaie.');
  await expect(champ).toHaveValue('0,8');
  await expect(champ).not.toHaveAttribute('aria-invalid');
  await expect(utilise).toHaveText(choisi);
  await expect(enregistrer).toBeFocused();
  await expect(confirmation).toHaveText('');
  await page.unroute('**/api/reglages');
  await page.route('**/api/reglages', (route) => route.abort());
  await revenir.click();
  await expect(alerte).toHaveText('Taux non enregistré : Kabiri ne répond pas. Réessaie.');
  await expect(champ).toHaveValue('0,8');
  await expect(utilise).toHaveText(choisi);
  await expect(revenir).toBeFocused();
  await page.unroute('**/api/reglages');

  // Fichier illisible : le taux de Kabiri sert, et la carte le dit.
  await champ.fill('');
  await revenir.click();
  await expect(confirmation).toHaveText(RETABLI);
  kabiri.ecrire(REGLAGES, 'abîmé');
  await expect(alerte).toHaveText(TAUX_ILLISIBLE);
  await expect(utilise).toHaveText(DE_KABIRI);
  await expect(confirmation).toHaveText('');
  // Le choix suivant remplace le fichier.
  await champ.fill('0,9');
  await champ.press('Enter');
  await expect(confirmation).toHaveText(ENREGISTRE);
  await expect(alerte).toHaveCount(0);
  expect(reglageEcrit().taux.valeur).toBe(0.9);
  // Un choix sur une autre carte retire aussi l'erreur.
  kabiri.ecrire(REGLAGES, 'abîmé');
  await expect(alerte).toHaveText(TAUX_ILLISIBLE);
  await page.getByRole('radio', { name: '1 développement', exact: true }).check();
  await expect(alerte).toHaveCount(0);

  // Kabiri arrêté : les boutons sont désactivés, le champ reste modifiable.
  choisirTaux(kabiri);
  await expect(utilise).toHaveText(choisi);
  await kabiri.couper();
  await expect(enregistrer).toHaveAttribute('disabled', '');
  await expect(revenir).toHaveAttribute('disabled', '');
  await expect(carte.getByText(DEJA)).toBeHidden();
  await expect(champ).toBeEditable();
  await champ.fill('0,7');
  await champ.press('Enter');
  await expect(champ).toHaveValue('0,7');
  await expect(confirmation).toHaveText('');
  await kabiri.relancer();
  await expect(enregistrer).toBeEnabled();
  await expect(revenir).toBeEnabled();
  await expect(champ).toHaveValue('0,7');
});
