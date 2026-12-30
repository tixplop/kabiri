// Le journal d'un ticket en cours (V-013), suivi dans un vrai navigateur (P-012).
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import { bouton, boutonsDe, lancerTraitement } from './aides.js';

let kabiri;
test.afterEach(() => kabiri?.arreter());

const TITRE = 'Importer une recette depuis un lien';
const ABSENT =
  "Pas encore de journal. Il s'affichera ici dès que la session commencera à écrire.";
const RAISON = 'Le journal se lit seulement pendant que la session tourne.';
const PANNE = 'Le journal ne se met plus à jour. Kabiri réessaie tout seul.';
const FINIE =
  "La session est terminée. Ce journal reste lisible jusqu'à ce que tu fermes ce panneau. Les autres ne se lisent plus.";

const ligne = (type, bloc) => ({
  type,
  timestamp: '2026-12-25T14:20:51Z',
  message: { content: [bloc] },
});
const message = (text) => ligne('assistant', { type: 'text', text });
const resultat = (content, is_error = false) =>
  ligne('user', { type: 'tool_result', content, is_error });
const messages = (debut, n) => Array.from({ length: n }, (_, i) => message(`${debut} ${i + 1}`));
// Plus haut que la zone des entrées.
const long = (debut) => message(`${debut}\n${'ligne\n'.repeat(40)}`);

const carte = (page, id = 1) =>
  page.getByRole('region', { name: 'Développement', exact: true }).locator(`.ticket[data-id="${id}"]`);

async function lieux(page) {
  const panneau = page.getByRole('dialog');
  return {
    panneau,
    fermer: bouton(panneau, 'Fermer'),
    lire: bouton(panneau, 'Lire le journal'),
    agents: panneau.getByRole('navigation', { name: 'Journaux de la session' }).getByRole('button'),
    zone: panneau.locator('.entrees'),
    entrees: panneau.locator('.entree'),
    suite: panneau.getByRole('button', { name: /^Voir la suite/ }),
    avis: (debut) => panneau.getByRole('status').filter({ hasText: debut }),
  };
}

const defilement = (zone) => zone.evaluate((z) => z.scrollTop);
const enBas = (zone) =>
  expect
    .poll(() => zone.evaluate((z) => z.scrollHeight - z.scrollTop - z.clientHeight))
    .toBeLessThanOrEqual(1);
const ecartEnTete = (zone, entree) =>
  entree.evaluate(
    (e) => e.getBoundingClientRect().top - e.closest('.entrees').getBoundingClientRect().top,
  );

test('REQ045_AC2_AC4_AC9_AC11_AC14_AC16 : suivre le journal d’un ticket et de ses sous-agents jusqu’à la fin de la session (P-012)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, TITRE, 'Copier la liste');
  kabiri.transcrire(1, messages('principal', 40));
  const agent = (id, agentType, description, finished, lignes) =>
    kabiri.transcrire(1, lignes, { agent: id, meta: { agentType, description, finished } });
  const depart = (heure, l) => ({ ...l, timestamp: `2026-12-25T${heure}Z` });
  agent('a1', 'Explore', 'Chercher les recettes', true, [depart('14:11:00', message('trouvé'))]);
  agent('a2', 'factory:architecte', 'Comparer', true, [depart('14:12:00', message('cheerio'))]);
  agent('a3', 'Explore', 'Tester la lecture', false, [
    depart('14:13:00', resultat('vingt pages\nlues')),
    ...messages('essai', 30),
    resultat('TypeError: null\nat lire.js', true),
  ]);
  await page.clock.install();
  await page.goto(kabiri.adresse);
  const lectures = [];
  page.on('request', (r) => r.url().includes('journal.json') && lectures.push(r.url()));
  const { panneau, fermer, lire, agents, zone, entrees, suite, avis } = await lieux(page);

  // Ouvert sur le panneau « Journal du ticket #1 », focus sur « Fermer » ; fermé, le focus va au
  // ticket.
  for (const fermeture of [() => fermer.click(), () => page.keyboard.press('Escape')]) {
    await carte(page).click();
    await lire.click();
    await expect(panneau).toHaveAccessibleName('Journal du ticket #1');
    await expect(fermer).toBeFocused();
    await fermeture();
    await expect(panneau).toHaveCount(0);
    await expect(carte(page)).toBeFocused();
  }
  // Fermé, plus rien n'est lu.
  const lues = lectures.length;
  await page.clock.runFor(3000);
  expect(lectures.length).toBe(lues);

  await carte(page).click();
  await lire.click();
  await expect(panneau).toContainText('Lecture seule : la session continue sans être dérangée.');
  await expect(agents).toHaveText([
    `Session principaleEn cours${TITRE}`,
    'ExploreFiniChercher les recettes',
    'factory:architecteFiniComparer',
    'ExploreEn coursTester la lecture',
  ]);
  await expect(agents.nth(0)).toHaveAttribute('aria-current', 'true');
  await expect(entrees).toHaveCount(40);
  await enBas(zone);

  // Le choix affiche le journal correspondant, sur ses dernières entrées.
  await agents.nth(3).click();
  await expect(panneau.getByRole('region', { name: 'Journal : Explore' })).toBeVisible();
  await expect(entrees).toHaveCount(32);
  await expect(entrees.first()).toContainText('vingt pages');
  await enBas(zone);
  await expect(agents.nth(3)).toHaveAttribute('aria-current', 'true');

  // Remonté, un résultat déplié : rien de tout cela ne change quand le journal grandit.
  const replie = entrees.first().locator('details');
  await replie.locator('summary').click();
  await zone.evaluate((z) => {
    z.scrollTop = 40;
  });
  await agents.nth(2).focus();
  kabiri.transcrire(1, [long('suite A')], { agent: 'a3' });
  await expect(suite).toHaveText('Voir la suite (1)');
  kabiri.transcrire(1, [long('suite B'), long('suite C')], { agent: 'a3' });
  agent('a4', 'Explore', 'Relire', false, [depart('14:30:00', message('relu'))]);
  await expect(suite).toHaveText('Voir la suite (3)');
  await expect(agents).toHaveCount(5);
  await expect(agents.nth(4)).toHaveText('ExploreEn coursRelire');
  await expect(agents.nth(3)).toHaveAttribute('aria-current', 'true');
  await expect(agents.nth(2)).toBeFocused();
  expect(await defilement(zone)).toBe(40);
  await expect(entrees).toHaveCount(35);
  await expect(replie).toHaveAttribute('open');

  // Le clic mène à la première des trois, et le bouton disparaît.
  await suite.click();
  await expect(suite).toHaveCount(0);
  await expect(zone).toBeFocused();
  expect(Math.abs(await ecartEnTete(zone, entrees.nth(32)))).toBeLessThanOrEqual(1);
  await expect(entrees.nth(32)).toContainText('suite A');
  await expect(replie).toHaveAttribute('open');

  // Même en bas, rien ne défile ; atteindre le bas en défilant retire le bouton.
  await zone.evaluate((z) => {
    z.scrollTop = z.scrollHeight;
  });
  const bas = await defilement(zone);
  kabiri.transcrire(1, [long('suite D')], { agent: 'a3' });
  await expect(suite).toHaveText('Voir la suite (1)');
  expect(await defilement(zone)).toBe(bas);
  await zone.evaluate((z) => {
    z.scrollTop = z.scrollHeight;
  });
  await expect(suite).toHaveCount(0);

  // Tout tient sans défiler : le clic fait partir le bouton.
  await agents.nth(2).click();
  await expect(entrees).toHaveText([/cheerio/]);
  kabiri.transcrire(1, [message('linkedom')], { agent: 'a2' });
  await expect(suite).toHaveText('Voir la suite (1)');
  await suite.click();
  await expect(suite).toHaveCount(0);
  await expect(zone).toBeFocused();

  // La session finit pendant que le focus est sur un autre journal ; le ticket suivant démarre.
  await agents.nth(3).click();
  await expect(entrees).toHaveCount(36);
  await replie.locator('summary').click();
  await agents.nth(1).focus();
  kabiri.kanban(['fait', '1']);
  kabiri.finir(1, '{"is_error": false, "result": "fait"}');
  await kabiri.attendreSession(2);
  await page.clock.runFor(1000);
  await expect(avis('La session est terminée.')).toHaveText(FINIE);
  await expect(panneau.locator('.tete .doux')).toHaveText('Lecture seule.');
  await expect(panneau.locator('.agents .pastille-s')).toHaveText(Array(5).fill('Fini'));
  for (const autre of [0, 1, 2, 4]) await expect(agents.nth(autre)).toBeDisabled();
  await expect(agents.nth(3)).toBeEnabled();
  await expect(fermer).toBeFocused();
  const finies = lectures.length;
  await page.clock.runFor(3000);
  expect(lectures.length).toBe(finies);
  await expect(entrees).toHaveCount(36);
  await expect(entrees.first()).toContainText('vingt pages');
  await expect(replie).toHaveAttribute('open');
});

test('REQ045_AC1_AC10_AC15_AC17 : ouvrir le journal des quatre types de ticket, journal absent, lecture échouée et session coupée', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, TITRE);
  // La lecture suivante du journal, sans attendre sa seconde.
  await page.clock.install();
  const relu = () => page.clock.runFor(1000);
  await page.goto(kabiri.adresse);
  const { panneau, fermer, lire, agents, zone, entrees, avis } = await lieux(page);
  const boutons = [
    'Fermer',
    'Voir la commande en cours',
    'Lire le journal',
    'Arrêter et remettre à trier',
  ];

  await carte(page).click();
  await expect(boutonsDe(panneau)).toHaveText(boutons);
  await expect(lire).toBeEnabled();
  await lire.click();
  await expect(agents).toHaveText([`Session principaleEn cours${TITRE}`]);
  await expect(zone).toHaveText(ABSENT);
  // Les entrées remplacent le texte, seules.
  kabiri.transcrire(1, [message('je commence')]);
  await relu();
  await expect(entrees).toHaveText([/je commence/]);
  await expect(zone).not.toContainText(ABSENT);
  await expect(panneau.getByRole('button', { name: /Voir la suite/ })).toHaveCount(0);

  // La lecture échoue : le journal reste, avec l'avis, qui part quand elle reprend.
  await page.route('**/donnees/journal.json*', (route) =>
    route.fulfill({ status: 500, json: { erreur: 'panne' } }),
  );
  await relu();
  await expect(avis('Le journal')).toHaveText(PANNE);
  await expect(entrees).toHaveText([/je commence/]);
  await page.unroute('**/donnees/journal.json*');
  await relu();
  await expect(avis('Le journal')).toHaveCount(0);

  // La session finie avant la première lecture d'un journal choisi : la zone le dit.
  kabiri.transcrire(1, [message('cherché')], { agent: 'a1' });
  await relu();
  await expect(agents).toHaveCount(2);
  await page.route('**/donnees/journal.json*', (route) => route.fulfill({ status: 404, json: {} }));
  await agents.nth(1).click();
  await expect(zone).toHaveText('La session du ticket #1 est terminée : son journal ne se lit plus.');
  await expect(avis('La session est')).toHaveText('La session est terminée.');
  await page.unroute('**/donnees/journal.json*');
  await fermer.click();

  // Les quatre types, la même session.
  const fichier = join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json');
  for (const autre of [
    { type: 'revue', perimetre: 'tout', nom: 'Revue' },
    { type: 'audit', perimetre: 'tout', nom: 'Audit de sécurité' },
    { type: 'livraison', nom: 'Livraison' },
  ]) {
    const { nom, ...champs } = autre;
    const kanban = JSON.parse(readFileSync(fichier, 'utf8'));
    Object.assign(kanban.tickets[0], { texte: '', titre: null, ...champs });
    kabiri.ecrire('factory/suivis/kanban.json', kanban);
    await expect(carte(page)).toContainText(nom);
    await carte(page).click();
    await lire.click();
    await expect(panneau).toHaveAccessibleName('Journal du ticket #1');
    await expect(entrees).toHaveText([/je commence/]);
    await fermer.click();
  }

  // La session se coupe avant le clic : le panneau du ticket reste, avec le message.
  await carte(page).click();
  await expect(lire).toBeEnabled();
  kabiri.finir(1, '{"is_error": true, "result": "limite d’usage atteinte"}');
  const pause = page.locator('.avis', { hasText: 'En pause.' });
  await expect(pause).toContainText("s'est coupée");
  await lire.click();
  await expect(panneau.getByRole('alert')).toHaveText(
    'La session du ticket #1 est terminée : son journal ne se lit plus.',
  );
  await expect(boutonsDe(panneau)).toHaveText(boutons);
  await fermer.click();

  // Session coupée : désactivé, sa raison sous les boutons.
  await carte(page).click();
  await expect(boutonsDe(panneau)).toHaveText(boutons);
  await expect(lire).toBeDisabled();
  await expect(lire).toHaveAccessibleDescription(RAISON);
  await expect(panneau.locator('.actions ~ .aide')).toHaveText(RAISON);
  await fermer.click();

  // Kabiri arrêté, la session reprise : le journal reste, et le bouton du ticket est désactivé.
  await pause.getByRole('button', { name: 'Continuer' }).click();
  await kabiri.attendreSession(2);
  kabiri.transcrire(2, [message('je reprends')]);
  // La page apprend la nouvelle session après elle, et le panneau garde l'état lu à son
  // ouverture : il est rouvert jusqu'à ce qu'elle la connaisse.
  await expect(async () => {
    await page.keyboard.press('Escape');
    await carte(page).click();
    await expect(lire).toBeEnabled({ timeout: 100 });
  }).toPass({ timeout: 5000 });
  await lire.click();
  await expect(entrees).toHaveText([/je reprends/]);
  // La fin d'une session sans sous-agent : l'avis ne parle pas d'autres journaux.
  await page.route('**/donnees/journal.json*', (route) => route.fulfill({ status: 404, json: {} }));
  await relu();
  await expect(avis('La session est')).toHaveText(
    "La session est terminée. Ce journal reste lisible jusqu'à ce que tu fermes ce panneau.",
  );
  await page.unroute('**/donnees/journal.json*');
  await fermer.click();
  await carte(page).click();
  await lire.click();
  await expect(entrees).toHaveText([/je reprends/]);
  await kabiri.couper();
  await relu();
  await expect(avis('Le journal')).toHaveText(PANNE);
  await expect(entrees).toHaveText([/je reprends/]);
  await fermer.click();
  await expect(page.locator('.avis', { hasText: 'Kabiri est arrêté.' })).toBeVisible();
  await carte(page).click();
  await expect(lire).toBeDisabled();
});
