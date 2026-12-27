// V-014 — l'onglet Configuration : les MCP des sessions et ceux des agents.
import { existsSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { AVIS_MCP_ILLISIBLE, bouton, lancerKabiri } from './aides.js';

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

const sessions = (page, nom) =>
  page.getByRole('checkbox', { name: `Activer ${nom} dans les sessions`, exact: true });
const agents = (page, nom) =>
  page.getByRole('checkbox', { name: `Rendre ${nom} utilisable par les agents`, exact: true });
const onglet = (page, nom) =>
  page.getByRole('navigation', { name: 'Vues' }).getByRole('link', { name: nom, exact: true });
const titre = (page) => page.getByRole('heading', { level: 2, name: 'Configuration du projet' });
const lignes = (page) => page.locator('table.choix tbody tr');
const nomsDesLignes = (page) =>
  lignes(page).locator('.nom').evaluateAll((l) => l.map((n) => n.firstChild.textContent));
const enregistre = (page, nom) =>
  expect(page.getByRole('status').filter({ hasText: 'Choix enregistré' })).toHaveText(
    `Choix enregistré pour ${nom}.`,
  );
const coches = async (page, nom, dansLesSessions, pourLesAgents) => {
  await expect(sessions(page, nom)).toBeChecked({ checked: dansLesSessions });
  await expect(agents(page, nom)).toBeChecked({ checked: pourLesAgents });
};

test('REQ046_AC10_AC11_AC12_AC14_AC15_AC16_REQ047_AC1_AC7_AC8_AC9 : choisir les MCP du projet (P-013)', async ({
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
  const carte = page.locator('.contenu .carte');
  await expect(carte.locator('p').first()).toHaveText(
    'Choisis les MCP chargés dans les sessions de ce projet, et ceux que les agents de la factory peuvent utiliser.',
  );
  await expect(carte).toContainText(
    'Chaque clic est enregistré tout de suite et vaut à partir de la prochaine session. Une session en cours garde ses MCP.',
  );
  await expect(carte.getByText(DESIGNER, { exact: true })).toBeVisible();
  await expect(carte.getByRole('button')).toHaveCount(0);

  // Chaque case s'atteint avec Tab.
  for (const nom of NOMS) {
    for (const boite of [sessions(page, nom), agents(page, nom)]) {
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
  await expect(agents(page, notion)).toHaveAttribute('disabled', '');
  await expect(agents(page, notion)).toHaveAccessibleDescription('Désactivé dans les sessions');
  await expect(lignes(page).first().locator('td .aide')).toHaveText('Désactivé dans les sessions');
  await enregistre(page, notion);
  await expect(sessions(page, notion)).toBeFocused();
  // Réactivé : utilisable, sans être coché.
  await page.keyboard.press('Space');
  await expect(agents(page, notion)).toBeEnabled();
  await coches(page, notion, true, false);
  await expect(agents(page, notion)).not.toHaveAttribute('aria-describedby');
  await page.keyboard.press('Space');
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
  await coches(page, notion, false, false);
  await expect(agents(page, notion)).toBeDisabled();
  await coches(page, 'context7', true, true);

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

test('REQ046_AC13_AC14_AC17_AC18_AC22 : aucun MCP, choix refusé, fichier illisible, téléphone et Kabiri arrêté', async ({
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
  await expect(page.locator('.contenu .carte')).toHaveCount(0);

  const long = 'recettes-'.padEnd(60, 'x');
  faux('liste', [mcp('context7'), mcp('notion'), mcp(long)]);
  await onglet(page, 'Kanban').click();
  await page.setViewportSize({ width: 390, height: 844 });
  await onglet(page, 'Configuration').click();
  await expect(lignes(page)).toHaveCount(3);
  for (const nom of ['context7', 'notion', long]) {
    for (const boite of [sessions(page, nom), agents(page, nom)]) {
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
  await expect(agents(page, 'context7')).toBeEnabled();
  await coches(page, 'notion', true, false);
  await expect(page.getByRole('status').filter({ hasText: 'Choix enregistré' })).toHaveCount(0);
  // L'erreur part au choix suivant sur la ligne.
  retirer('mcp.json');
  await agents(page, 'context7').uncheck();
  await enregistre(page, 'context7');
  await expect(erreur).toHaveText('');

  // Un envoi à la fois : les suivants attendent, avec les deux cases de leur ligne.
  const retenus = [];
  await page.route('**/api/mcp', (route) => {
    retenus.push(route);
  });
  const envoye = async (rang) => {
    await expect.poll(() => retenus.length).toBe(rang + 1);
    return retenus[rang].request().postDataJSON();
  };
  await sessions(page, 'notion').click();
  await agents(page, 'context7').click();
  await sessions(page, 'notion').click();
  // Chaque case montre déjà le nouveau choix.
  await coches(page, 'notion', true, false);
  await coches(page, 'context7', true, true);
  expect(await envoye(0)).toEqual({ nom: 'notion', sessions: false, agents: false });
  await retenus[0].continue();
  expect(await envoye(1)).toEqual({ nom: 'context7', sessions: true, agents: true });
  await retenus[1].continue();
  expect(await envoye(2)).toEqual({ nom: 'notion', sessions: true, agents: false });
  await retenus[2].continue();
  await enregistre(page, 'notion');

  // Échoué : la ligne revient à son dernier choix enregistré, et le choix fait ensuite dessus
  // n'est pas envoyé ; celui d'une autre ligne part.
  await sessions(page, 'notion').click();
  await agents(page, long).click();
  await sessions(page, 'notion').click();
  await sessions(page, 'notion').click();
  await envoye(3);
  await retenus[3].abort();
  expect(await envoye(4)).toEqual({ nom: long, sessions: true, agents: true });
  await retenus[4].continue();
  await enregistre(page, long);
  await coches(page, 'notion', true, false);
  await expect(lignes(page).filter({ hasText: 'notion' }).getByRole('alert')).toHaveText(
    'Choix non enregistré : Kabiri ne répond pas. Réessaie.',
  );
  expect(retenus).toHaveLength(5);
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
  const cases = page.getByRole('checkbox');
  await expect(sessions(page, 'context7')).toBeDisabled();
  await expect(lignes(page)).toHaveCount(3);
  await expect(cases).toHaveCount(6);
  for (const boite of await cases.all()) await expect(boite).toHaveAttribute('disabled', '');
  // Pas encore lue : le titre seul, et la lecture part au retour de Kabiri.
  await onglet(page, 'Kanban').click();
  await onglet(page, 'Configuration').click();
  await expect(titre(page)).toBeVisible();
  await expect(page.locator('.contenu section > *')).toHaveCount(1);
  await kabiri.relancer();
  await expect(lignes(page)).toHaveCount(3);
  await expect(sessions(page, 'context7')).toBeEnabled();
  await expect(agents(page, 'notion')).toBeDisabled();
});
