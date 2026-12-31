// Le travail gardé d'une demande développée dans la copie : ce que dit la page, « Repartir de
// zéro » et le retour bloqué (V-004, V-010).
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import {
  avis,
  bouton,
  boutonsDe,
  colonne,
  commande as commandePassee,
  contenuKanban,
  COUT,
  git,
  historique,
  lancerKabiri,
  suiviDe,
  ticket,
  choisirTaux,
} from './aides.js';

let kabiri;
test.afterEach(() => kabiri?.arreter());

const TITRE = 'Importer une recette depuis un lien';
const carte = (page, nom, id) => colonne(page, nom).locator(`.ticket[data-id="${id}"]`);
const texte = (element) => element.locator('span').first();
const PASTILLE = 'Fini, pas encore dans le projet';
const GARDE =
  'Son travail est gardé. « Mettre dans Prêt » le reprend là où il en était.';
const FINI =
  'Le travail est fini et gardé. « Mettre dans Prêt » réessaie de l\'amener dans le projet, sans le refaire. Si tu changes la demande, « Repartir de zéro » la refait avec ton nouveau texte.';
const REPARTIR = 'Repartir de zéro';
const confirmationRepartir = (id) =>
  `Repartir de zéro pour le ticket #${id}\u00a0? Son travail gardé sera effacé pour toujours. Le ticket ira dans «\u00a0Prêt\u00a0» et sera refait depuis le projet à jour.`;
const REPRISE =
  'Rien ne démarre avant que tu mettes un ticket dans « Prêt » ou que tu continues.';

// Répond à la prochaine confirmation et rend son texte.
const repondre = (page, accord) =>
  new Promise((resoudre) => {
    page.once('dialog', async (dialogue) => {
      await (accord ? dialogue.accept() : dialogue.dismiss());
      resoudre(dialogue.message());
    });
  });

// Clique sur `cible`, répond à la confirmation et rend son texte.
async function cliquer(page, cible, accord) {
  const question = repondre(page, accord);
  await cible.click();
  return question;
}

const sansDefilement = (element) => element.evaluate((e) => e.scrollWidth - e.clientWidth);

// La session de ce rang commite un fichier dans sa copie.
function coder(copie, nom) {
  writeFileSync(join(copie, nom), `// ${nom}\n`);
  git(copie, 'add', '-A');
  git(copie, 'commit', '-qm', nom);
}

test('REQ087_AC8_AC9_AC10 REQ088_AC5_AC9 REQ090_AC3_AC5 REQ014_AC13 : travail gardé, retour bloqué puis repris de zéro (P-027)', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri({ delai: 0 });
  await kabiri.connecter(context);
  const { dossier } = kabiri;
  mkdirSync(join(dossier, '.kabiri/sessions'), { recursive: true });
  kabiri.ecrire('.gitignore', '*\n');
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  git(dossier, 'init', '--quiet', '--initial-branch=main');
  writeFileSync(join(dossier, 'recettes.js'), '// socle\n');
  git(dossier, 'add', '-A');
  git(dossier, 'commit', '-qm', 'socle');
  kabiri.kanban(['soumettre', 'prêt'], TITRE);
  await kabiri.attendreSession(1);
  const copie = readFileSync(kabiri.session(1, 'courant'), 'utf8').trim();
  expect(copie).not.toBe(dossier);
  writeFileSync(join(copie, 'import.js'), '// en cours\n');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(kabiri.adresse);
  const panneau = page.getByRole('dialog');
  const commande = () => `cd '${copie}' && claude --resume ${kabiri.ticket(1).session}`;

  // En cours dans la copie : la commande dit où la lancer, l'arrêt dit que le travail reste.
  await carte(page, 'Développement', 1).click();
  await expect(panneau.locator('code')).toHaveText(commande());
  const question = repondre(page, true);
  await bouton(panneau, 'Arrêter et remettre à trier').click();
  expect(await question).toBe(
    'Arrêter le ticket #1\u00a0? Il ira dans «\u00a0À trier\u00a0» avec son travail gardé. Remis dans «\u00a0Prêt\u00a0», il reprendra là où il en était. Rien n\'arrive dans le projet.',
  );
  await expect(panneau).toHaveCount(0);

  // Travail gardé, pas fini.
  const aTrier = carte(page, 'À trier', 1);
  await expect(aTrier.locator(':scope > :last-child')).toHaveText('Travail gardé');
  await aTrier.click();
  await expect(panneau.locator('.note', { hasText: 'Son travail est gardé.' })).toHaveText(GARDE);
  await expect(panneau.locator('code')).toHaveText(commande());
  expect(await sansDefilement(panneau)).toBe(0);
  expect(await sansDefilement(page.locator('html'))).toBe(0);

  // Le travail repris se termine avec un fichier non commité dans le projet : il n'entre pas.
  await bouton(panneau, 'Mettre dans Prêt').click();
  await kabiri.attendreSession(2);
  writeFileSync(join(dossier, 'brouillon.txt'), 'x\n');
  expect(readFileSync(join(copie, 'import.js'), 'utf8')).toBe('// en cours\n');
  coder(copie, 'import.js');
  kabiri.kanban(['fait', '1'], '', copie);
  kabiri.finir(2, '{"is_error": false, "result": "fait"}');

  const bloque =
    'des fichiers du projet ne sont pas commités : brouillon.txt. Commite-les, ou mets-les de côté avec git stash -u, puis remets le ticket dans « Prêt »';
  const pause = avis(page, 'En pause.');
  await expect(texte(pause)).toHaveText(
    `En pause. #1 est fini, mais pas encore dans le projet : ${bloque}. ${REPRISE}`,
  );
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeEnabled();
  const annonce = page.locator('.toast', { hasText: 'En pause' });
  await expect(annonce).toContainText(`#1 est fini, mais pas encore dans le projet : ${bloque}`);
  await expect(aTrier.locator('.jeton')).toHaveText(PASTILLE);
  await expect(aTrier).not.toContainText('Non réalisé');
  await expect(aTrier).not.toContainText('Travail gardé');
  await expect(aTrier).not.toContainText('des fichiers du projet');

  await aTrier.click();
  const premier = panneau.locator('.avis, .note').first();
  await expect(premier).toHaveText(`Pas encore dans le projet : ${bloque}.`);
  expect(await premier.textContent()).toContain('Pas encore dans le projet\u00a0:');
  await expect(panneau.locator('.note', { hasText: 'Le travail est fini' })).toHaveText(FINI);
  await expect(panneau.locator('code')).toHaveText(commande());
  await bouton(panneau, 'Enregistrer').focus();
  await page.keyboard.press('Tab');
  const repartir = bouton(panneau, REPARTIR);
  await expect(repartir).toBeFocused();
  await expect(repartir).toBeInViewport({ ratio: 1 });
  expect(await sansDefilement(panneau)).toBe(0);

  // Repris de zéro : une session neuve, depuis le projet à jour, une fois le fichier retiré.
  rmSync(join(dossier, 'brouillon.txt'));
  const confirmation = repondre(page, true);
  await repartir.click();
  expect(await confirmation).toBe(confirmationRepartir(1));
  await expect(panneau).toHaveCount(0);
  await kabiri.attendreSession(3);
  expect(git(copie, 'rev-parse', 'HEAD')).toBe(git(dossier, 'rev-parse', 'HEAD'));
  expect(existsSync(join(copie, 'import.js'))).toBe(false);
  expect(kabiri.ticket(1).travail).toBe('en-cours');

  // Un fichier non commité de nouveau : la même cause ; retiré, le seul retour.
  coder(copie, 'import.js');
  writeFileSync(join(dossier, 'brouillon.txt'), 'x\n');
  kabiri.kanban(['fait', '1'], '', copie);
  kabiri.finir(3, '{"is_error": false, "result": "fait"}');
  // L'avis du premier blocage peut rester affiché : le retour a échoué une fois le ticket revenu.
  await expect.poll(() => kabiri.ticket(1).statut).toBe('à-trier');
  await expect(texte(pause)).toContainText(
    'des fichiers du projet ne sont pas commités : brouillon.txt. Commite-les, ou mets-les de côté avec git stash -u, puis remets le ticket dans « Prêt ».',
  );
  rmSync(join(dossier, 'brouillon.txt'));
  await aTrier.click();
  await bouton(panneau, 'Mettre dans Prêt').click();
  await expect.poll(() => kabiri.ticket(1).statut).toBe('fait');
  expect(existsSync(join(dossier, 'import.js'))).toBe(true);
  expect(existsSync(kabiri.session(4, 'pid'))).toBe(false);
});

const SESSION = '7d1e4b02-5c3a-4f86-9e21-b8a0c6d5f713';
const demande = (id, statut, autres) =>
  ticket(id, `Demande ${id}`, statut, { commande: null, ...autres });

// Kabiri retenu par des choix de MCP illisibles : les tickets écrits par le test restent où il les
// met.
async function lancerRetenu(context, tickets) {
  const lance = await lancerKabiri();
  await lance.connecter(context);
  lance.ecrire('factory/plan.md', 'Produit: recettes\n');
  lance.ecrire('mcp.json', '{');
  lance.ecrire('factory/suivis/kanban.json', contenuKanban(tickets));
  return lance;
}

test('REQ088_AC10_AC11_AC12_AC13_AC14_AC15 REQ088_AC9 REQ090_AC5 : « Repartir de zéro », ses refus, la suppression et la lecture seule', async ({
  page,
  context,
}) => {
  const tickets = [
    demande(1, 'à-trier', { travail: 'gardé', session: SESSION, cause: 'arrêté à ta demande' }),
    demande(2, 'à-trier', { travail: 'gardé' }),
    demande(3, 'à-trier', { session: SESSION, cause: 'tests rouges' }),
    demande(4, 'prêt', { travail: 'gardé' }),
    demande(5, 'à-trier', { travail: 'fini', cause: 'le projet a bougé.' }),
  ];
  kabiri = await lancerRetenu(context, tickets);
  // Une apostrophe dans le chemin reste valide dans un shell.
  await page.route('**/donnees/projet.json', async (route) => {
    const reponse = await route.fetch();
    await route.fulfill({ json: { ...(await reponse.json()), copies: { 1: "/tmp/l'été/code" } } });
  });
  await page.goto(kabiri.adresse);
  const panneau = page.getByRole('dialog');
  const fermer = () => bouton(panneau, 'Fermer').click();
  const ouvrir = (nom, id) => carte(page, nom, id).click();
  const repartir = bouton(panneau, REPARTIR);
  const phrase = panneau.locator('.note', { hasText: 'Son travail est gardé.' });

  // Sans travail gardé : ni mention, ni phrase, ni bouton, et la commande d'avant.
  await expect(carte(page, 'À trier', 3)).toContainText('Non réalisé : tests rouges');
  await expect(carte(page, 'À trier', 3)).not.toContainText('Travail gardé');
  await ouvrir('À trier', 3);
  await expect(panneau.locator('code')).toHaveText(`claude --resume ${SESSION}`);
  await expect(boutonsDe(panneau)).toHaveText(['Fermer', 'Mettre dans Prêt', 'Enregistrer', 'Supprimer']);
  await expect(panneau).not.toContainText('travail');
  expect(await cliquer(page, bouton(panneau, 'Supprimer'), false)).toBe('Supprimer le ticket #3 ?');
  await fermer();
  await ouvrir('À trier', 1);
  await expect(panneau.locator('code')).toHaveText(`cd '/tmp/l'\\''été/code' && claude --resume ${SESSION}`);
  await fermer();

  // Sans cause, le travail gardé se dit quand même.
  await expect(carte(page, 'À trier', 2).locator(':scope > :last-child')).toHaveText('Travail gardé');
  await expect(carte(page, 'À trier', 5).locator('.jeton')).toHaveText(PASTILLE);
  await ouvrir('À trier', 2);
  await expect(phrase).toHaveText(GARDE);
  await expect(panneau.locator('.avis')).toHaveCount(0);
  const titre = await panneau.getByLabel('Titre').boundingBox();
  expect((await phrase.boundingBox()).y).toBeLessThan(titre.y);
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Mettre dans Prêt',
    'Enregistrer',
    REPARTIR,
    'Supprimer',
  ]);
  await expect(repartir).not.toHaveClass(/fort/);

  // « Annuler » n'envoie rien.
  const envois = [];
  let relacher;
  const retenue = new Promise((resoudre) => {
    relacher = resoudre;
  });
  await page.route('**/api/kanban', async (route) => {
    envois.push(route.request().postDataJSON());
    await retenue;
    await route.continue();
  });
  expect(await cliquer(page, repartir, false)).toBe(confirmationRepartir(2));
  await expect(panneau).toBeVisible();
  await expect(repartir).toBeEnabled();
  expect(envois).toEqual([]);

  await panneau.getByLabel('Titre').fill('Importer');
  await panneau.getByLabel('Demande', { exact: true }).fill('Importer depuis un lien');
  await panneau.getByRole('checkbox', { name: /#3/ }).check();
  await cliquer(page, repartir, true);
  const pendant = bouton(panneau, 'Effacement…');
  await expect(pendant).toHaveAttribute('aria-busy', 'true');
  for (const b of await boutonsDe(panneau).all()) await expect(b).toBeDisabled();
  relacher();
  await expect(panneau).toHaveCount(0);
  expect(envois).toEqual([
    { action: 'repartir', id: 2, titre: 'Importer', texte: 'Importer depuis un lien', depend_de: [3] },
  ]);
  await expect(carte(page, 'Prêt', 2)).toBeFocused();
  expect(kabiri.ticket(2).travail).toBeUndefined();
  await page.unroute('**/api/kanban');

  // Dans « Prêt » : la suppression le dit, sans « Repartir de zéro ».
  await ouvrir('Prêt', 4);
  await expect(repartir).toHaveCount(0);
  await expect(phrase).toHaveCount(0);
  expect(await cliquer(page, bouton(panneau, 'Supprimer'), false)).toBe(
    'Supprimer le ticket #4\u00a0? Son travail gardé sera effacé avec lui.',
  );
  await fermer();

  // Les refus, le panneau resté ouvert.
  await ouvrir('À trier', 1);
  expect(await cliquer(page, bouton(panneau, 'Supprimer'), false)).toBe(
    'Supprimer le ticket #1\u00a0? Son travail gardé sera effacé avec lui.',
  );
  const changer = (change) =>
    kabiri.ecrire(
      'factory/suivis/kanban.json',
      contenuKanban(tickets.map((t) => (t.id === 1 ? { ...t, ...change } : t))),
    );
  changer({ statut: 'prêt', pret: '2026-12-29T12:00:00Z' });
  await cliquer(page, repartir, true);
  const refus = panneau.getByRole('alert');
  await expect(refus).toHaveText(
    "Le ticket #1 n'est plus dans « À trier » : rien n'a changé. Ferme ce panneau pour voir où il en est.",
  );
  changer({ travail: undefined });
  await cliquer(page, repartir, true);
  await expect(refus).toHaveText(
    "Le ticket #1 n'a plus de travail gardé : rien n'a changé. Clique sur « Mettre dans Prêt » pour le développer.",
  );
  await expect(panneau).toBeVisible();
  await fermer();

  // Kabiri arrêté : lecture seule. La page a d'abord lu le ticket sans travail : sinon une
  // lecture en route pouvait revenir après la remise du travail, et rester affichée.
  await page.unroute('**/donnees/projet.json');
  await expect(carte(page, 'À trier', 1)).not.toContainText('Travail gardé');
  changer({});
  await expect(carte(page, 'À trier', 1)).toContainText('Travail gardé');
  await kabiri.couper();
  await expect(avis(page, 'Kabiri est arrêté.')).toBeVisible();
  await ouvrir('À trier', 1);
  await expect(panneau).toContainText('Bloqué : arrêté à ta demande');
  await expect(phrase).toHaveText('Son travail est gardé.');
  await expect(repartir).toHaveCount(0);
  await fermer();
  await ouvrir('À trier', 5);
  await expect(panneau).toContainText('Pas encore dans le projet : le projet a bougé.');
  await expect(panneau.locator('.note')).toHaveText('Le travail est fini et gardé.');
  await expect(repartir).toHaveCount(0);
});

const FUSIONNE = 'Fusionné avec les changements du projet';
const CHEMIN = `src/${'composants-de-la-liste-des-recettes/'.repeat(3)}liste.css`;
const TESTS_ROUGES =
  'des tests échouent encore après la fusion et deux corrections : trie par durée, importe une photo. Remets le ticket dans « Prêt » : Kabiri essaiera encore, deux fois au plus.';
test('REQ095_AC2_AC5_AC7_AC8 REQ015_AC3 REQ087_AC8_AC9 REQ093_AC9 REQ014_AC5 : la fusion sur la page, puis les tickets retenus (P-027)', async ({
  page,
  context,
}) => {
  const faite = (id, jour, conflits, autres) => {
    const passee = commandePassee(jour, 'improve', { arguments: `Demande ${id}`, ...autres });
    const fusion = conflits && { conflits };
    return {
      passee,
      ticket: demande(id, 'fait', { commande: passee.debut, fini: passee.fin, fusion }),
    };
  };
  const faites = [
    faite(1, '03', []),
    faite(2, '04', ['src/liste.css', 'REQ-009'], { arguments: 'Trier les recettes' }),
    faite(3, '05', [CHEMIN, 'b.js', 'c.js', 'd.js', 'e.js', 'REQ-009']),
    faite(4, '06', null),
    faite(5, '01', [], {
      etapes: [{ id: 'fusion', usd: 1, actif: 60 }],
      usd: 1,
    }),
  ];
  faites[4].ticket.constat = {
    rapport: 'revue.md',
    id: 'C-1',
    severite: 'majeure',
    bloquant: false,
  };
  const tickets = faites.map((f) => f.ticket);
  kabiri = await lancerRetenu(context, tickets);
  kabiri.ecrire(
    'factory/suivis/historique.js',
    historique([
      ...faites.map((f) => f.passee),
      commandePassee('02', 'release', { version: 'v0.2.0' }),
    ]),
  );
  kabiri.ecrire(
    'reviews/revue.md',
    '# Revue — Tout\n\nVerdict : livrable avec réserves\n\n## Constats\n\n### Majeure\n\n| ID | Problème |\n| --- | --- |\n| C-1 | Lent |\n',
  );
  let traitement = { pauses: [], attente: null };
  await page.route('**/donnees/traitement.json', (route) => route.fulfill({ json: traitement }));
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(kabiri.adresse);
  const panneau = page.getByRole('dialog');
  const fermer = () => bouton(panneau, 'Fermer').click();
  const note = panneau.locator('.note', { hasText: FUSIONNE });
  const hauteur = async (element) => (await element.boundingBox()).y;
  const fait = (id) => colonne(page, 'Fait').locator('.ticket', { hasText: `Demande ${id}` });
  await expect(colonne(page, 'Fait').locator('.ticket')).toHaveCount(4);

  // Le ticket fait dit sa fusion, avec ou sans conflit ; sans fusion, rien.
  await fait(1).click();
  await expect(note).toHaveText(`${FUSIONNE}, sans conflit.`);
  await fermer();
  await fait(2).click();
  await expect(note).toHaveText(`${FUSIONNE}. Conflit résolu : src/liste.css, REQ-009.`);
  expect(await hauteur(note)).toBeGreaterThan(await hauteur(panneau.locator('.demande')));
  expect(await hauteur(note)).toBeLessThan(await hauteur(panneau.locator('.chiffres')));
  await fermer();
  await fait(3).click();
  await expect(note).toHaveText(
    `${FUSIONNE}. Conflit résolu : ${CHEMIN}, b.js, c.js, d.js, e.js et 1 autre.`,
  );
  expect(await sansDefilement(panneau)).toBe(0);
  expect(await sansDefilement(page.locator('html'))).toBe(0);
  await fermer();
  await fait(4).click();
  await expect(panneau.locator('.chiffres')).toBeVisible();
  await expect(panneau).not.toContainText('Fusionné');
  await fermer();

  // Livré : le même panneau, ouvert depuis le constat de son ticket.
  await page.goto(`${kabiri.adresse}/#/revues/revue.md`);
  await page.getByRole('article').getByRole('link', { name: /Ticket #5/ }).click();
  await expect(panneau).toContainText('livré dans la v0.2.0');
  await expect(note).toHaveText(`${FUSIONNE}, sans conflit.`);
  await fermer();

  // Le détail de la demande : le coût de l'étape s'appelle « Fusion ».
  await page.goto(`${kabiri.adresse}/#/d/${faites[4].passee.debut}`);
  await expect(
    page.locator('h2:text-is("Où passe le coût") + .carte .rep > span:not([class])'),
  ).toHaveText(['Fusion']);

  // « Développement » : l'étape, son détail à chaque moment, son coût.
  const suivre = (statut, detail) =>
    kabiri.ecrire('factory/suivis/suivi.json', {
      commande: 'improve',
      arguments: 'Demande 6',
      statut: 'en-cours',
      debut: '2026-12-10T10:00:00Z',
      mise_a_jour: '2026-12-10T10:00:00Z',
      fin: null,
      progression: 90,
      etape_courante: 'fusion',
      activite: null,
      compteurs: { info: 0, alerte: 0, erreur: 0 },
      cout: COUT,
      etapes: [{ id: 'fusion', titre: 'Fusion', statut, detail, cout: COUT }],
      taches: [],
      modeles: [],
      messages: [],
    });
  suivre('en-cours', 'Conflit résolu : src/liste.css, REQ-009 · suite complète en cours');
  await page.goto(`${kabiri.adresse}/#/en-cours`);
  const etape = page.locator('.etape', { has: page.locator('.titre', { hasText: /^Fusion$/ }) });
  for (const [statut, detail] of [
    ['en-cours', 'Conflit résolu : src/liste.css, REQ-009 · suite complète en cours'],
    ['en-cours', 'Sans conflit · correction 1 sur 2'],
    ['en-cours', 'Attend la fin de la fusion de #41'],
    ['fait', 'Conflit résolu : src/liste.css, REQ-009'],
    ['fait', 'Sans conflit'],
    ['ignorée', "Le projet n'a pas changé"],
    ['échec', 'Pas encore dans le projet'],
  ]) {
    suivre(statut, detail);
    await expect(etape.locator('.detail')).toHaveText(detail);
    await expect(etape).toHaveClass(`etape ${statut}`);
  }
  await expect(page.locator('td', { hasText: /^Fusion$/ })).toHaveCount(1);

  // Fichiers non commités : le même avis, qu'un travail soit gardé ou non.
  await page.goto(`${kabiri.adresse}/#/kanban`);
  const attente = avis(page, 'Fichiers non commités.');
  traitement = {
    pauses: [],
    attente: { genre: 'fichiers', fichiers: ['app.js', 'notes.md'] },
  };
  for (const [id, travail] of [
    [7, 'gardé'],
    [8, 'fini'],
  ]) {
    kabiri.ecrire(
      'factory/suivis/kanban.json',
      contenuKanban([demande(id, 'prêt', { travail })]),
    );
    await expect(carte(page, 'Prêt', id)).toBeVisible();
    await expect(texte(attente)).toHaveText(
      'Fichiers non commités. Commite-les : le prochain ticket démarrera seul.app.jsnotes.md',
    );
    await expect(attente).not.toContainText('stash');
  }

  // Des tests encore rouges après la fusion : la pastille, la pause et le panneau le disent.
  traitement = { pauses: [{ ticket: 9, genre: 'retour', cause: TESTS_ROUGES }], attente: null };
  kabiri.ecrire(
    'factory/suivis/kanban.json',
    contenuKanban([demande(9, 'à-trier', { travail: 'fini', cause: TESTS_ROUGES })]),
  );
  const pause = avis(page, 'En pause.');
  await expect(texte(pause)).toHaveText(
    `En pause. #9 est fini, mais pas encore dans le projet : ${TESTS_ROUGES} ${REPRISE}`,
  );
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeVisible();
  await expect(carte(page, 'À trier', 9).locator('.jeton')).toHaveText(PASTILLE);
  await expect(carte(page, 'À trier', 9)).not.toContainText('Non réalisé');
  await carte(page, 'À trier', 9).click();
  await expect(panneau.locator('.avis, .note').first()).toHaveText(
    `Pas encore dans le projet : ${TESTS_ROUGES}`,
  );
  await expect(panneau.locator('.note', { hasText: 'Le travail est fini' })).toHaveText(FINI);
});

test('REQ101_AC2_AC3_AC4_AC8_AC9_AC10_AC11_AC12 REQ098_AC9 REQ107_AC1_AC3_AC4_AC14 : suivre un des deux tickets dans « Développement » (P-028)', async ({
  page,
  context,
}) => {
  const developpe = (id, titre, autres) =>
    ticket(id, titre, 'en-cours', {
      pris: '2026-12-10T09:00:00Z',
      commande: `2026-12-10T10:00:${id}Z`,
      ...autres,
    });
  const premier = developpe(41, 'Convertir les mesures');
  const second = developpe(43, 'Écrire une note');
  const s41 = suiviDe(premier, 46, 'Réalisation des tâches', 0.4);
  let s43 = suiviDe(second, 62, 'Relecture', 0.9);
  // 0,81 € et 980 k tokens, dont 0,05 € et 60 k hors étapes ; un modèle sans aucun tarif.
  const compte = (usd, cache_lecture, plus) => ({
    ...COUT,
    usd,
    entree: 10_000,
    cache_ecriture: 60_000,
    cache_lecture,
    sortie: 10_000,
    ...plus,
  });
  s43.cout = compte(0.9, 900_000);
  s43.etapes[0].cout = compte(0.84, 840_000);
  s43.modeles = [
    { modele: 'claude-neuf', cout: compte(0, 1_120_000, { sans_tarif: 1 }) },
  ];
  const fonds = { statut: 'en-cours', phase: 'relecture', progression: 50 };
  s43.taches.push({ id: 'T-9', titre: 'En route', ...fonds, cout: compte(0.9, 900_000) });
  s43.taches[0].cout = compte(0.9, 900_000);
  const question = {
    id: 'a',
    ticket: 43,
    date: '2026-12-10T11:00:00Z',
    outil: 'AskUserQuestion',
    entree: { questions: [{ question: 'Quelle police ?' }] },
  };
  kabiri = await lancerRetenu(context, [premier]);
  choisirTaux(kabiri);
  let suivis = { 41: { suivi: s41, attend_tests: null } };
  await page.route('**/donnees/suivis.json', (route) => route.fulfill({ json: suivis }));
  // Le suivi que Kabiri reporte dans le projet à chaque fin, tant que `suivi.json` sert l'autre.
  let duProjet = null;
  await page.route('**/donnees/suivi-projet.json', (route) =>
    route.fulfill(duProjet ? { json: duProjet } : { status: 204 }),
  );
  const ecrire = (tickets, questions, suivi = s41) => {
    kabiri.ecrire('factory/suivis/suivi.json', suivi);
    kabiri.ecrire('factory/suivis/kanban.json', contenuKanban(tickets, questions));
    kabiri.relire();
  };
  ecrire([premier]);
  await page.setViewportSize({ width: 1280, height: 500 });
  await page.goto(`${kabiri.adresse}/#/en-cours`);
  const choix = page.getByRole('navigation', { name: 'Tickets en développement' });
  const liens = choix.getByRole('link');
  const lien = (id) => choix.locator(`a[href="#/en-cours/${id}"]`);
  const lignes = (id) => lien(id).locator(':scope > *');
  const titre = page.locator('#direct .entete h1');
  const pct = page.locator('#direct .pct');
  const attente = page.locator('#direct .attente');

  // Un seul ticket : l'onglet comme avant.
  await expect(titre).toHaveText('Évolution · recettes');
  await expect(choix).toHaveCount(0);

  // Un second démarre : le choix apparaît, le ticket affiché reste.
  suivis = {
    41: { suivi: s41, attend_tests: null },
    43: { suivi: s43, attend_tests: 41 },
  };
  ecrire([premier, second], [question]);
  await expect(liens).toHaveCount(2);
  await expect(liens.locator('.t')).toHaveText([premier.titre, second.titre]);
  await expect(lignes(41)).toHaveText([premier.titre, '#41', '', '46 % · Réalisation des tâches']);
  await expect(lignes(43)).toHaveText([
    second.titre,
    '#43',
    'Attend ta réponse',
    '',
    '62 % · Attend la fin des tests de #41',
  ]);
  await expect(lien(43).getByRole('progressbar')).toHaveAttribute('aria-valuenow', '62');
  await expect(lien(41)).toHaveAttribute('aria-current', 'true');
  await expect(lien(43)).not.toHaveAttribute('aria-current');
  await expect(titre).toHaveText('Évolution · #41');
  await expect(attente).toHaveCount(0);
  await expect(page.locator('nav a[aria-current="page"]')).toHaveText('Développement');

  // Le filtre des messages et « tâches faites » du premier.
  const alertes = page.getByRole('button', { name: 'Alertes (0)' });
  const tout = page.getByRole('button', { name: 'Tout' });
  const faites = page.locator('details.faites');
  await alertes.click();
  await faites.locator('summary').click();
  await expect(faites).toHaveAttribute('open');

  // Au clic, tout est celui de #43 ; le focus reste sur son lien et la page en haut.
  await lien(43).click();
  await expect(page).toHaveURL(/#\/en-cours\/43$/);
  await expect(titre).toHaveText('Évolution · #43');
  await expect(lien(43)).toBeFocused();
  await expect(lien(43)).toHaveAttribute('aria-current', 'true');
  await expect(lien(41)).not.toHaveAttribute('aria-current');
  expect(await page.evaluate(() => scrollY)).toBe(0);
  await expect(pct).toHaveText('62 %');
  // Chaque coût réel avec ses tokens ; la projection aussi.
  await expect(page.locator('#direct .global .doux')).toContainText('environ 0,81 € · 980 k tokens');
  const info = (nom) => page.locator('.infos div', { hasText: nom }).locator('dd');
  await expect(info('Coût estimé à ce jour')).toHaveText('0,81 € · 980 k tokens');
  await expect(info('Projection à la fin')).toHaveText('environ 1,31 € · 1,6 M tokens');
  await expect(page.locator('.tache-active .droite')).toHaveText('50 % · 0,81 € · 980 k tokens');
  await expect(page.locator('details.faites .droite')).toHaveText('faite · 0,81 € · 980 k tokens');
  // Le tableau « Coûts » : le total des tokens avant le prix, à toutes les largeurs, le détail
  // gardé sur un écran large.
  const couts = page.locator('table.couts');
  const entetes = couts.locator('thead th:visible');
  const cellules = (nom) => couts.getByRole('row', { name: nom }).locator('td:visible');
  await expect(entetes).toHaveText([
    '',
    'Appels',
    'Entrée',
    'Cache écrit',
    'Cache lu',
    'Sortie',
    'Tokens',
    'Prix',
  ]);
  await expect(cellules(/Total de la commande/)).toHaveText([
    'Total de la commande',
    '1',
    '10 k',
    '60 k',
    '900 k',
    '10 k',
    '980 k',
    '0,81 €',
  ]);
  await expect(cellules(/claude-neuf/).nth(6)).toHaveText('1,2 M');
  await expect(cellules(/claude-neuf/).nth(7)).toHaveText('tarif manquant · 1,2 M tokens');
  await expect(page.locator('#direct .note')).toContainText('(0,05 € · 60 k tokens hors étapes)');
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(entetes).toHaveText(['', 'Appels', 'Tokens', 'Prix']);
  await expect(cellules(/Total de la commande/)).toHaveText([
    'Total de la commande',
    '1',
    '980 k',
    '0,81 €',
  ]);
  await cellules(/Total de la commande/).last().scrollIntoViewIfNeeded();
  await expect(cellules(/Total de la commande/).last()).toBeInViewport({ ratio: 1 });
  expect(await sansDefilement(page.locator('.carte.tableau'))).toBe(0);
  expect(await sansDefilement(page.locator('html'))).toBe(0);
  await page.setViewportSize({ width: 1280, height: 500 });
  await expect(page.locator('.etape .titre')).toHaveText(['Relecture']);
  await expect(tout).toHaveAttribute('aria-pressed', 'true');
  await expect(faites).not.toHaveAttribute('open');
  await expect(faites).toContainText('Tâche de Écrire une note');
  await expect(page.locator('.messages .texte')).toHaveText(['Message de Écrire une note']);

  // L'attente des tests de l'autre, sous la barre du résumé, jusqu'à ce que les siens commencent.
  await expect(attente).toHaveText('Attend la fin des tests de #41.');
  await expect(attente).toHaveAttribute('role', 'status');
  const bas = await page.locator('#direct .barre.grande').boundingBox();
  expect((await attente.boundingBox()).y).toBeGreaterThanOrEqual(bas.y + bas.height);
  suivis[43].attend_tests = null;
  kabiri.relire();
  await expect(attente).toHaveCount(0);
  await expect(lignes(43).last()).toHaveText('62 % · Relecture');

  // Une mise à jour ne change ni le choix, ni le focus, ni le défilement, ni le filtre.
  await alertes.click();
  await lien(43).focus();
  await page.evaluate(() => scrollTo(0, 120));
  s43 = { ...s43, progression: 70 };
  suivis[43].suivi = s43;
  kabiri.relire();
  await expect(pct).toHaveText('70 %');
  await expect(lien(43)).toBeFocused();
  await expect(lien(43)).toHaveAttribute('aria-current', 'true');
  await expect(alertes).toHaveAttribute('aria-pressed', 'true');
  expect(await page.evaluate(() => scrollY)).toBe(120);
  // Son suivi illisible un instant : le dernier lu reste, à la même place.
  suivis[43] = { suivi: null, attend_tests: 41 };
  kabiri.relire();
  await expect(attente).toBeVisible();
  await expect(pct).toHaveText('70 %');
  expect(await page.evaluate(() => scrollY)).toBe(120);
  suivis[43] = { suivi: s43, attend_tests: null };
  kabiri.relire();
  await expect(attente).toHaveCount(0);

  // Le retour du navigateur revient au ticket d'avant ; Entrée garde aussi le focus.
  await page.goBack();
  await expect(titre).toHaveText('Évolution · #41');
  await expect(lien(41)).toHaveAttribute('aria-current', 'true');
  await lien(43).focus();
  await page.keyboard.press('Enter');
  await expect(titre).toHaveText('Évolution · #43');
  await expect(lien(43)).toBeFocused();

  // Un numéro qui n'est pas en développement : comme « #/en-cours », sans erreur.
  await page.goto(`${kabiri.adresse}/#/en-cours/99`);
  await expect(titre).toHaveText('Évolution · #41');
  await expect(page.locator('.avis').filter({ hasText: '99' })).toHaveCount(0);

  // Une session coupée.
  ecrire([{ ...premier, cause: 'limite atteinte' }, second]);
  await expect(lignes(41)).toHaveText([premier.titre, '#41', 'Interrompu']);
  await expect(lien(41).getByRole('progressbar')).toHaveCount(0);

  // À 390 px, l'un sous l'autre, en pleine largeur.
  await page.setViewportSize({ width: 390, height: 844 });
  const cadre = await choix.boundingBox();
  const haut = await lien(41).boundingBox();
  const dessous = await lien(43).boundingBox();
  expect(dessous.y).toBeGreaterThanOrEqual(haut.y + haut.height);
  for (const boite of [haut, dessous]) expect(boite.width).toBeCloseTo(cadre.width, 0);
  expect(cadre.width).toBe(358);
  expect(await sansDefilement(page.locator('html'))).toBe(0);
  await page.setViewportSize({ width: 1280, height: 720 });

  // Le ticket suivi finit : son lien et son résultat restent.
  const fini = { ...second, statut: 'fait', fini: '2026-12-10T12:00:00Z' };
  ecrire([premier, second]);
  await lien(43).click();
  await expect(titre).toHaveText('Évolution · #43');
  delete suivis[43];
  ecrire([premier, fini]);
  await expect(lignes(43)).toHaveText([second.titre, '#43', 'Terminé']);
  await expect(lien(43).locator('.pastille-s')).toHaveText('Terminé');
  await expect(lien(43)).toHaveAttribute('aria-current', 'true');
  await expect(titre).toHaveText('Évolution · #43');
  await expect(page.locator('#direct .entete')).toContainText('Terminé');
  await expect(pct).toHaveText('70 %');
  await expect(page.locator('.etape .titre')).toHaveText(['Relecture']);
  // Sans autre ticket en développement, seul le résultat reste.
  delete suivis[41];
  const acheve = { ...premier, statut: 'fait', fini: '2026-12-10T12:30:00Z' };
  ecrire([acheve, fini], [], { ...s41, statut: 'terminé', fin: acheve.fini });
  await expect(choix).toHaveCount(0);
  await expect(titre).toHaveText('Évolution · recettes');
  await expect(pct).toHaveText('70 %');

  // Son résultat vient de `suivi.json` quand il porte la même heure de départ.
  ecrire([fini], [], { ...s43, statut: 'terminé', fin: fini.fini, progression: 100 });
  await expect(pct).toHaveText('100 %');

  // Une commande sans ticket démarre : l'onglet la montre, comme avant.
  const debut = '2026-12-10T13:00:00Z';
  ecrire([acheve, fini], [], { ...s41, commande: 'ideate', debut, progression: 10 });
  await expect(titre).toHaveText('Atelier · recettes');
  await expect(pct).toHaveText('10 %');
  await expect(choix).toHaveCount(0);

  // Les deux de nouveau en développement, l'onglet quitté puis ouvert à cette adresse.
  const lesDeux = async (adresse) => {
    await page.goto(`${kabiri.adresse}/#/kanban`);
    duProjet = null;
    suivis = {
      41: { suivi: s41, attend_tests: null },
      43: { suivi: s43, attend_tests: null },
    };
    ecrire([premier, second]);
    await expect(carte(page, 'Développement', 43)).toBeVisible();
    await page.goto(`${kabiri.adresse}/#${adresse}`);
  };

  // Échec ou arrêt, d'après le ticket ; le lien part quand un autre est choisi.
  for (const [cause, resultat] of [
    ['un test échoue', 'Échec'],
    ['arrêté à ta demande', 'Arrêté'],
  ]) {
    await lesDeux('/en-cours/43');
    await expect(titre).toHaveText('Évolution · #43');
    delete suivis[43];
    // Comme Kabiri le renvoie : sans son heure de départ.
    const renvoye = { ...second, statut: 'à-trier', cause, pris: null, commande: null };
    ecrire([premier, renvoye]);
    await expect(lien(43).locator('.pastille-s')).toHaveText(resultat);
    await expect(page.locator('#direct .entete')).toContainText(resultat);
    await expect(pct).toHaveText('70 %');
    // Son suivi final, reporté dans le projet, remplace le dernier suivi lu, et reste ensuite ;
    // `suivi.json` est toujours celui de #41.
    const etape = { id: 'e', titre: 'Fusion', statut: 'échec', detail: 'Pas encore dans le projet' };
    const statut = resultat.toLowerCase();
    const fin = '2026-12-10T12:00:00Z';
    duProjet = { ...s43, statut, fin, progression: 85, etapes: [etape] };
    kabiri.relire();
    await expect(pct).toHaveText('85 %');
    await expect(page.locator('.etape')).toHaveClass('etape échec');
    await expect(page.locator('.etape .detail')).toHaveText('Pas encore dans le projet');
    duProjet = { ...s41, statut: 'terminé', fin };
    kabiri.relire();
    await expect(lien(43).locator('.pastille-s')).toHaveText(resultat);
    await expect(pct).toHaveText('85 %');
    await lien(41).click();
    await expect(choix).toHaveCount(0);
    await expect(titre).toHaveText('Évolution · recettes');
    await expect(pct).toHaveText('46 %');
  }

  // Quitter l'onglet oublie le résultat gardé.
  await lesDeux('/en-cours/43');
  await expect(titre).toHaveText('Évolution · #43');
  delete suivis[43];
  ecrire([premier, fini]);
  await expect(lien(43).locator('.pastille-s')).toHaveText('Terminé');
  await page.goto(`${kabiri.adresse}/#/kanban`);
  await page.goto(`${kabiri.adresse}/#/en-cours`);
  await expect(titre).toHaveText('Évolution · recettes');
  await expect(choix).toHaveCount(0);

  // Depuis le panneau d'un ticket, l'onglet s'ouvre sur lui.
  await lesDeux('/kanban');
  await carte(page, 'Développement', 43).click();
  await bouton(page.getByRole('dialog'), 'Voir la commande en cours').click();
  await expect(page).toHaveURL(/#\/en-cours\/43$/);
  await expect(titre).toHaveText('Évolution · #43');
});
