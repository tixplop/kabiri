// Les avis du kanban (V-004) : pause et attentes des tickets.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';
import {
  AVIS_ILLISIBLE,
  AVIS_MCP_ILLISIBLE,
  avis,
  bouton,
  boutonsDe,
  colonne,
  contenuKanban,
  debordement,
  garderDansPret,
  lancerKabiri,
  lancerTraitement,
  occuperLAnalyse,
  suiviDe,
  ticket,
} from './aides.js';

let kabiri;
test.afterEach(() => kabiri?.arreter());

// Le texte d'un avis, sans son bouton.
const texte = (element) => element.locator('span').first();
const PAUSE =
  "#1 n'a pas abouti : tests rouges sur l'impression. Il est revenu dans « À trier ». Rien ne démarre avant que tu mettes un ticket dans « Prêt » ou que tu continues.";

test('REQ014_AC5 : en pause, l’avis cite le ticket et sa cause, puis « Continuer » (P-002)', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri({ delai: 0 });
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  kabiri.ecrire('factory/plan.md', 'Produit: recettes\n');
  kabiri.kanban(['soumettre', 'prêt'], 'Copier la liste');
  kabiri.kanban(['soumettre', 'prêt'], 'Trier les notes');
  await page.goto(kabiri.adresse);

  await kabiri.attendreSession(1);
  // Le suivant s'analyse pendant ce temps ; en pause, il n'est pas développé.
  await expect.poll(() => kabiri.ticket(2).analyse?.etat).toBe('terminée');
  kabiri.kanban(['bloqué', '1', "tests rouges sur l'impression."]);
  kabiri.finir(1, '{"is_error": false, "result": "bloqué"}');

  const pause = avis(page, 'En pause.');
  await expect(texte(pause)).toHaveText(`En pause. ${PAUSE}`);
  const retour = colonne(page, 'À trier').locator('.ticket', { hasText: 'Copier la liste' });
  await expect(retour).toContainText("Non réalisé : tests rouges sur l'impression");
  expect(kabiri.ticket(2).statut).toBe('analyse');
  expect(existsSync(kabiri.session(2, 'pid'))).toBe(false);

  await pause.getByRole('button', { name: 'Continuer' }).click();
  await expect(pause).toHaveCount(0);
  await kabiri.attendreSession(2);

  // Session coupée : le ticket reste dans « Développement », et l'avis le dit.
  kabiri.finir(2, '{"is_error": true, "result": "limite d’usage atteinte"}');
  await expect(texte(pause)).toHaveText(
    "En pause. La session de #2 s'est coupée : limite d’usage atteinte. Il sera repris en premier quand tu continueras.",
  );
  await expect(colonne(page, 'Développement')).toContainText('Trier les notes');

  // Un refus de « Continuer » s'affiche, et la pause reste.
  await page.route('**/api/kanban', (route) =>
    route.fulfill({ status: 400, json: { erreur: "le kanban n'est pas en pause" } }),
  );
  await pause.getByRole('button', { name: 'Continuer' }).click();
  await expect(page.getByRole('alert')).toHaveText("le kanban n'est pas en pause");
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeEnabled();
  // La pause levée autrement, l'alerte du refus s'en va avec elle.
  await page.route('**/donnees/traitement.json', (route) =>
    route.fulfill({ json: { pauses: [], attente: null } }),
  );
  kabiri.relire();
  await expect(page.getByRole('alert')).toHaveCount(0);

  // Une livraison refusée a aussi sa raison.
  await page.route('**/donnees/traitement.json', (route) =>
    route.fulfill({ json: { pauses: [{ ticket: 3, genre: 'refus', cause: '' }], attente: null } }),
  );
  kabiri.relire();
  await expect(texte(pause)).toHaveText(
    "En pause. #3 n'est pas livré, à ta demande. Il reste dans « Prêt ». Rien ne démarre avant que tu mettes un ticket dans « Prêt » ou que tu continues.",
  );
});

test('REQ014_AC5_AC21_AC31_AC32_AC33_AC35 REQ097_AC8_AC9_AC10 : une limite d’usage sur le kanban (P-029)', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  await page.clock.setFixedTime(new Date(2026, 11, 30, 18, 10));
  await page.setViewportSize({ width: 390, height: 844 });
  const heure = (h, jour = 30) => new Date(2026, 11, jour, h, 0).toISOString();
  const NOM = 'Limite de 5 h atteinte';
  const limite = (id) => ({ ticket: id, genre: 'limite', cause: NOM, fin: heure(20) });
  const interrompu = (id, titre) => ticket(id, titre, 'en-cours', { cause: NOM });
  let kanban = contenuKanban([
    interrompu(41, 'Convertir les mesures'),
    ticket(43, 'Trier les notes', 'en-cours', { commande: '2026-12-30T17:00:00Z' }),
  ]);
  let traitement = { pauses: [limite(41)], attente: null };
  await page.route('**/donnees/kanban.json', (route) => route.fulfill({ json: kanban }));
  await page.route('**/donnees/traitement.json', (route) => route.fulfill({ json: traitement }));
  await page.goto(`${kabiri.adresse}/#/`);
  const montrer = (pauses, attente = null) => {
    traitement = { pauses, attente };
    kabiri.relire();
  };

  const pause = avis(page, 'En pause.');
  const seule = 'En pause. Limite de 5 h atteinte. #41 reprendra seul à 20:00.';
  await expect(texte(pause)).toHaveText(`${seule} #43 continue pendant la pause.`);
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeEnabled();
  const carte = colonne(page, 'Développement').locator('.ticket[data-id="41"]');
  await expect(carte).toContainText('Interrompu');
  await expect(carte).toContainText(NOM);
  await expect(carte).toContainText('Kabiri le reprendra en premier.');
  expect(await debordement(page)).toBe(0);
  // #43 a fini : sa phrase part.
  kanban = contenuKanban([interrompu(41, 'Convertir les mesures')]);
  kabiri.relire();
  await expect(texte(pause)).toHaveText(seule);

  // Heure inconnue : la pause d'une session coupée.
  montrer([{ ticket: 41, genre: 'coupure', cause: 'limite de 5 h atteinte' }]);
  await expect(texte(pause)).toHaveText(
    "En pause. La session de #41 s'est coupée : limite de 5 h atteinte. Il sera repris en premier quand tu continueras.",
  );

  // Deux causes sans limite, le premier arrêté en haut.
  kanban = contenuKanban([
    ticket(41, 'Convertir les mesures', 'à-trier', {
      cause: 'tests rouges',
      bloque: '2026-12-30T10:00:00Z',
    }),
    interrompu(43, 'Trier les notes'),
  ]);
  const echec = { ticket: 41, genre: 'echec', cause: 'tests rouges' };
  montrer([echec, { ticket: 43, genre: 'coupure', cause: 'erreur' }]);
  const phrases = pause.getByRole('listitem');
  const phraseEchec = "#41 n'a pas abouti : tests rouges. Il est revenu dans « À trier ».";
  const phraseCoupure =
    "La session de #43 s'est coupée : erreur. Il sera repris en premier quand tu continueras.";
  await expect(phrases).toHaveText([phraseEchec, phraseCoupure]);
  // Le texte entier : la phrase d'ouverture, sans espace avant la liste.
  const deux = (ouverture, ...liste) =>
    ['En pause. Deux tickets se sont arrêtés.', ouverture].join('') + liste.join('');
  const geste = ' Rien ne démarre avant que tu mettes un ticket dans « Prêt » ou que tu continues.';
  await expect(texte(pause)).toHaveText(deux(geste, phraseEchec, phraseCoupure));
  await expect(pause.getByRole('button')).toHaveText(['Continuer']);
  await expect(colonne(page, 'À trier').locator('.ticket[data-id="41"]')).toContainText(
    'Non réalisé : tests rouges',
  );

  // L'un des deux arrêté par une limite.
  montrer([echec, limite(43)]);
  const phraseLimite = (id) => `Limite de 5 h atteinte. #${id} reprendra seul à 20:00.`;
  await expect(phrases).toHaveText([phraseEchec, phraseLimite(43)]);
  await expect(texte(pause)).toHaveText(
    deux(' À part #43, rien ne démarre avant que tu continues.', phraseEchec, phraseLimite(43)),
  );
  await expect(pause.getByRole('button')).toHaveText(['Continuer']);
  expect(await debordement(page)).toBe(0);

  // Les deux.
  montrer([limite(41), limite(43)]);
  await expect(phrases).toHaveText([phraseLimite(41), phraseLimite(43)]);
  await expect(texte(pause)).toHaveText(deux('', phraseLimite(41), phraseLimite(43)));
  await expect(pause.getByRole('button')).toHaveText(['Continuer']);

  // Construction, prise en charge et évolution.
  const interruptions = [
    ['interrompue', 'Construction interrompue.', 'Reprendre la construction'],
    ['prise-en-charge-interrompue', 'Prise en charge interrompue.', "Ouvrir l'Atelier"],
  ];
  const fins = [
    [{ nom: NOM, fin: heure(20) }, `${NOM}, fin à 20:00`],
    [
      { nom: 'Limite de la semaine atteinte', fin: new Date(2027, 0, 2, 9, 0).toISOString() },
      'Limite de la semaine atteinte, fin le 2 janv. 2027 à 09:00',
    ],
    [{ nom: NOM, fin: heure(9, 31) }, `${NOM}, fin le 31 déc. à 09:00`],
    [{ nom: NOM }, NOM],
  ];
  for (const [genre, debut, action] of interruptions) {
    for (const [lue, dite] of fins) {
      montrer([], { genre, cause: lue.nom, limite: lue });
      await expect(texte(avis(page, debut))).toHaveText(`${debut} ${dite}. Rien ne reprend sans toi.`);
    }
    await expect(avis(page, debut).getByRole('button')).toHaveText([action]);
    expect(await debordement(page)).toBe(0);
  }
  const evolution = avis(page, 'Évolution inachevée.');
  for (const [lue, dite] of fins) {
    montrer([], { genre: 'evolution', demande: 'Trier par durée', ouverte: false, limite: lue });
    await expect(texte(evolution)).toHaveText(
      `Évolution inachevée. « Trier par durée » n'est pas finie. ${dite}. Les tickets attendent. Rien ne reprend sans toi.`,
    );
  }
  await expect(evolution.getByRole('button')).toHaveText(['Terminer']);
  expect(await debordement(page)).toBe(0);
});

test('REQ014_AC5 REQ104_AC21_AC22_AC23_AC26 REQ077_AC26 : une session bloquée sur la page (P-030)', async ({
  page,
  context,
}) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  await page.setViewportSize({ width: 390, height: 844 });
  const CAUSE = 'aucune activité depuis 15 min, même après une relance';
  // La plus longue erreur, sans un espace où couper la ligne.
  const LONGUE = `erreur de Claude (${'x'.repeat(200)}…), et la session n'a pas pu être reprise`;
  const bloque = (cause) =>
    ticket(41, 'Convertir les mesures', 'en-cours', { cause, commande: '2026-12-30T17:00:00Z' });
  const analyse = (cause) => ({
    ...ticket(45, 'Imprimer une fiche', 'analyse'),
    analyse: { etat: 'échouée', cause, cout: null },
  });
  const blocage = (id, cause) => ({ ticket: id, genre: 'blocage', cause });
  let kanban = contenuKanban([bloque(null), analyse('Aucune activité depuis 15 min')]);
  let traitement = { pauses: [], attente: null };
  let suivi = suiviDe(bloque(null), 40, 'Réalisation', 0.5);
  await page.route('**/donnees/kanban.json', (route) => route.fulfill({ json: kanban }));
  await page.route('**/donnees/traitement.json', (route) => route.fulfill({ json: traitement }));
  await page.route('**/donnees/suivi.json', (route) => route.fulfill({ json: suivi }));
  await page.goto(`${kabiri.adresse}/#/`);
  const montrer = (pauses, attente = null) => {
    traitement = { pauses, attente };
    kabiri.relire();
  };
  const carte = colonne(page, 'Développement').locator('.ticket[data-id="41"]');
  await expect(carte).toBeVisible();

  // Le ticket bloqué malgré sa relance : l'avis, la carte et l'annonce.
  kanban = contenuKanban([bloque(CAUSE), analyse('Aucune activité depuis 15 min')]);
  montrer([blocage(41, CAUSE)]);
  const pause = avis(page, 'En pause.');
  const phrase = (id, cause) =>
    `#${id} est bloqué : ${cause}. Il sera repris en premier quand tu continueras.`;
  await expect(texte(pause)).toHaveText(`En pause. ${phrase(41, CAUSE)}`);
  await expect(pause.getByRole('button')).toHaveText(['Continuer']);
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeEnabled();
  const annonce = page.locator('.toast');
  await expect(annonce).toHaveCount(1);
  await expect(annonce.locator('b')).toHaveText('En pause');
  await expect(annonce).toContainText(`#41 est bloqué : ${CAUSE}`);
  await expect(carte).toContainText('Interrompu');
  await expect(carte).toContainText(CAUSE);
  await expect(carte).toContainText('Kabiri le reprendra en premier.');

  // L'analyse bloquée : sa carte et son panneau, sans parler de relance.
  const analysee = colonne(page, 'Analyse').locator('.ticket[data-id="45"]');
  await expect(analysee).toContainText('Analyse échouée');
  await expect(analysee).toContainText(
    'Aucune activité depuis 15 min. Il sera développé sans cette analyse.',
  );
  await expect(analysee).not.toContainText('relance');
  expect(await debordement(page)).toBe(0);
  const panneau = page.getByRole('dialog');
  const debordementDuPanneau = () => panneau.evaluate((e) => e.scrollWidth - e.clientWidth);
  // Au clavier : à 390 px, l’annonce couvre les cartes tant qu’elle reste.
  await analysee.press('Enter');
  await expect(panneau).toContainText(
    'Analyse échouée. Aucune activité depuis 15 min. Le ticket sera développé sans cette analyse.',
  );
  await expect(panneau.locator('.avis')).not.toContainText('relance');
  await bouton(panneau, 'Fermer').press('Enter');

  // Deux tickets en pause : une phrase chacun.
  kanban = contenuKanban([
    ticket(41, 'Convertir les mesures', 'à-trier', {
      cause: 'tests rouges',
      bloque: '2026-12-30T10:00:00Z',
    }),
    ticket(43, 'Trier les notes', 'en-cours', { cause: CAUSE }),
  ]);
  montrer([{ ticket: 41, genre: 'echec', cause: 'tests rouges' }, blocage(43, CAUSE)]);
  await expect(pause.getByRole('listitem')).toHaveText([
    "#41 n'a pas abouti : tests rouges. Il est revenu dans « À trier ».",
    phrase(43, CAUSE),
  ]);
  await expect(texte(pause)).toContainText(
    'Rien ne démarre avant que tu mettes un ticket dans « Prêt » ou que tu continues.',
  );
  await expect(colonne(page, 'À trier').locator('.ticket[data-id="41"]')).toContainText(
    'Non réalisé : tests rouges',
  );

  // Une longue erreur passe à la ligne : avis, carte, panneaux et messages de « Développement ».
  kanban = contenuKanban([bloque(LONGUE), analyse(`Erreur de Claude (${'x'.repeat(200)}…)`)]);
  suivi = {
    ...suivi,
    compteurs: { info: 0, alerte: 2, erreur: 0 },
    messages: [
      `Session bloquée : ${LONGUE.split(', et')[0]}. Kabiri la relance.`,
      `Session bloquée : ${LONGUE}.`,
    ].map((t) => ({ date: '2026-12-30T17:00:00Z', niveau: 'alerte', texte: t })),
  };
  montrer([blocage(41, LONGUE)]);
  await expect(texte(pause)).toHaveText(`En pause. ${phrase(41, LONGUE)}`);
  await expect(carte).toContainText(LONGUE);
  await expect(analysee).toContainText('Il sera développé sans cette analyse.');
  expect(await debordement(page)).toBe(0);
  for (const ouverte of [carte, analysee]) {
    await ouverte.press('Enter');
    await expect(panneau).toContainText('x'.repeat(200));
    expect(await debordementDuPanneau()).toBe(0);
    await bouton(panneau, 'Fermer').press('Enter');
  }
  await page.goto(`${kabiri.adresse}/#/en-cours`);
  const messages = page.locator('.messages .msg.alerte');
  // Le plus récent en haut.
  await expect(messages).toContainText([
    `Session bloquée : ${LONGUE}.`,
    'Kabiri la relance.',
  ]);
  expect(await debordement(page)).toBe(0);
  await page.goto(`${kabiri.adresse}/#/`);

  // Construction et prise en charge : la cause vient entière du serveur.
  const dite = `La session s'est bloquée : ${LONGUE}`;
  for (const [genre, debut, action] of [
    ['interrompue', 'Construction interrompue.', 'Reprendre la construction'],
    ['prise-en-charge-interrompue', 'Prise en charge interrompue.', "Ouvrir l'Atelier"],
  ]) {
    montrer([], { genre, cause: dite });
    const interrompue = avis(page, debut);
    await expect(texte(interrompue)).toHaveText(`${debut} ${dite}. Rien ne reprend sans toi.`);
    await expect(interrompue.getByRole('button')).toHaveText([action]);
    expect(await debordement(page)).toBe(0);
  }
});

test('REQ015_AC4_AC9_AC10 : les avis d’attente des tickets et leurs débuts', async ({ page, context }) => {
  kabiri = await lancerKabiri();
  await kabiri.connecter(context);
  mkdirSync(join(kabiri.dossier, '.kabiri/sessions'), { recursive: true });
  const plan = (statut) =>
    kabiri.ecrire(
      'factory/plan.md',
      `Produit: recettes\n\n### T-001 — tri\nStatut: ${statut}\n`,
    );
  const suivi = (commande, statut) =>
    kabiri.ecrire('factory/suivis/suivi.json', {
      commande,
      statut,
      arguments: commande === 'improve' ? 'Trier par durée' : '',
      debut: '2026-01-02T10:00:00Z',
      progression: 0,
    });
  plan('à-faire');
  suivi('improve', 'échec');
  await page.goto(kabiri.adresse);

  // « Prêt » vide : l'évolution inachevée se dit quand même.
  const evolution = avis(page, 'Évolution inachevée.');
  await expect(texte(evolution)).toHaveText(
    "Évolution inachevée. « Trier par durée » n'est pas finie. Les tickets attendent.",
  );
  await expect(evolution.getByRole('button', { name: 'Terminer' })).toBeEnabled();

  // Les autres attentes ne se disent que si un ticket attend.
  plan('fait');
  suivi('ideate', 'en-cours');
  await expect(evolution).toHaveCount(0);
  await expect(colonne(page, 'Développement')).toContainText('Lancé sans ticket');
  await expect(avis(page, 'Atelier en cours.')).toHaveCount(0);

  // « Prêt » vide : une analyse en cours, seule, n'affiche rien ; finie ou coupée, son ticket
  // attend.
  suivi('ideate', 'terminé');
  const aAnalyser = {
    id: 1,
    type: 'demande',
    titre: 'Noter les plats',
    texte: 'Noter les plats',
    statut: 'analyse',
    version: null,
    local: false,
    cree: '2026-01-02T10:00:00Z',
    pret: null,
    analyse: { etat: 'interrompue', cause: null, cout: null },
  };
  await occuperLAnalyse(kabiri, () =>
    kabiri.ecrire('factory/suivis/kanban.json', contenuKanban([aAnalyser])),
  );
  suivi('ideate', 'en-cours');
  await expect(colonne(page, 'Développement')).toContainText('Lancé sans ticket');
  await expect(colonne(page, 'Analyse')).toContainText('Analyse en cours');
  await expect(avis(page, 'Atelier en cours.')).toHaveCount(0);
  for (const etat of ['terminée', 'interrompue']) {
    const analyse = { etat, cause: null, cout: null };
    kabiri.ecrire(
      'factory/suivis/kanban.json',
      contenuKanban([{ ...aAnalyser, analyse }]),
    );
    await expect(texte(avis(page, 'Atelier en cours.'))).toHaveText(
      'Atelier en cours. Les tickets attendent sa fin ou son arrêt.',
    );
    kabiri.ecrire('factory/suivis/kanban.json', contenuKanban());
    await expect(avis(page, 'Atelier en cours.')).toHaveCount(0);
  }
  kabiri.kanban(['soumettre', 'prêt'], 'Copier la liste');
  await expect(texte(avis(page, 'Atelier en cours.'))).toHaveText(
    'Atelier en cours. Les tickets attendent sa fin ou son arrêt.',
  );
  suivi('build', 'en-cours');
  await expect(texte(avis(page, 'Construction en cours.'))).toHaveText(
    'Construction en cours. Les tickets attendent sa fin.',
  );

  suivi('review', 'en-cours');
  const commande = avis(page, 'Commande en cours.');
  await expect(texte(commande)).toHaveText(
    /^Commande en cours\. «\sRevue\s» a été lancée hors du kanban, 2 janvier à \d{2}:00\. Les tickets attendent sa fin\.$/,
  );
  await expect(commande.getByRole('button')).toHaveCount(0);

  suivi('review', 'terminé');
  execFileSync('git', ['init', '--quiet'], { cwd: kabiri.dossier });
  const ecrireFichiers = (combien) => {
    for (let i = 1; i <= combien; i++) kabiri.ecrire(`../f${String(i).padStart(2, '0')}.txt`, 'x');
  };
  const fichiers = avis(page, 'Fichiers non commités.');
  ecrireFichiers(5);
  await expect(fichiers.locator('li')).toHaveText([1, 2, 3, 4, 5].map((i) => `f0${i}.txt`));
  await expect(texte(fichiers)).toContainText(
    'Fichiers non commités. Commite-les : le prochain ticket démarrera seul.',
  );
  ecrireFichiers(6);
  await expect(fichiers.locator('li').last()).toHaveText('et 1 autre');
  ecrireFichiers(7);
  await expect(fichiers.locator('li')).toHaveText([
    ...[1, 2, 3, 4, 5].map((i) => `f0${i}.txt`),
    'et 2 autres',
  ]);
  await expect(fichiers.getByRole('button')).toHaveCount(0);

  // Commande encore ouverte : elle tourne peut-être dans un terminal.
  plan('à-faire');
  suivi('improve', 'en-cours');
  await expect(texte(evolution)).toHaveText(
    "Évolution inachevée. « Trier par durée » n'est pas finie. Les tickets attendent. Si elle tourne encore dans un terminal, attends sa fin.",
  );
  await expect(evolution.getByRole('button', { name: 'Terminer' })).toBeEnabled();
  suivi('improve', 'échec');
  await expect(texte(evolution)).toHaveText(
    "Évolution inachevée. « Trier par durée » n'est pas finie. Les tickets attendent.",
  );

  // « Terminer » lance la session, et l'avis s'en va.
  plan('à-faire');
  await evolution.getByRole('button', { name: 'Terminer' }).click();
  await expect(evolution).toHaveCount(0);
  await kabiri.attendreSession(1);
  expect(readFileSync(kabiri.session(1, 'entree'), 'utf8')).toBe('/factory:improve');

  // La question de cette session s'affiche, et sa réponse lui arrive.
  const decision = kabiri.demander('evolution', 'AskUserQuestion', {
    questions: [{ header: 'Tri', question: 'Trier dans quel ordre ?', options: [] }],
  });
  const question = avis(page, "L'évolution te pose une question.");
  await expect(texte(question)).toHaveText(
    "L'évolution te pose une question. Trier dans quel ordre ?",
  );
  await question.getByRole('button', { name: 'Répondre' }).click();
  const panneau = page.getByRole('dialog', { name: 'Question' });
  await expect(panneau).toContainText('Évolution · recettes');
  await panneau.getByRole('textbox').fill('Les plus courtes en premier');
  await panneau.getByRole('button', { name: 'Envoyer la réponse' }).click();
  await expect(panneau).toHaveCount(0);
  await expect(question).toHaveCount(0);
  expect((await decision).updatedInput.answers).toEqual({
    'Trier dans quel ordre ?': 'Les plus courtes en premier',
  });

  // Un ticket tout juste pris, sans sa commande, ne laisse pas paraître une seconde carte.
  suivi('improve', 'en-cours');
  await expect(colonne(page, 'Développement')).toContainText('Lancé sans ticket');
  const kanban = JSON.parse(
    readFileSync(join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json'), 'utf8'),
  );
  kanban.tickets[0].statut = 'en-cours';
  kabiri.ecrire('factory/suivis/kanban.json', kanban);
  await expect(colonne(page, 'Développement')).toContainText('Copier la liste');
  await expect(colonne(page, 'Développement').locator('.ticket')).toHaveCount(1);
});

const TITRE = 'Importer une recette depuis un lien';
const ARRETER = 'Arrêter et remettre à trier';
const CONFIRMATION =
  'Arrêter le ticket #1 ? Il ira dans «\u00a0À trier\u00a0» et ne reprendra pas là où il en était. Les commits et les fichiers déjà modifiés restent.';

test('REQ014_AC11_AC12_AC13_AC14_AC15_AC18 : arrêter un ticket en cours depuis son panneau (P-008)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, TITRE);
  kabiri.demander('1', 'AskUserQuestion', {
    questions: [{ header: 'Stack', question: 'Quelle bibliothèque ?', options: [] }],
  });
  await page.goto(kabiri.adresse);
  await expect(avis(page, '#1 te pose une question.')).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });

  const carte = colonne(page, 'Développement').locator('.ticket[data-id="1"]');
  await carte.click();
  const panneau = page.getByRole('dialog');
  const arreter = bouton(panneau, ARRETER);
  await expect(boutonsDe(panneau)).toHaveText([
    'Fermer',
    'Répondre : Quelle bibliothèque ?',
    'Voir la commande en cours',
    'Lire le journal',
    ARRETER,
  ]);
  await expect(arreter).not.toHaveClass(/fort/);
  for (let i = 0; i < 4; i++) await page.keyboard.press('Tab');
  await expect(arreter).toBeFocused();
  await expect(arreter).toBeInViewport({ ratio: 1 });
  expect(await panneau.evaluate((e) => e.scrollWidth - e.clientWidth)).toBe(0);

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
  const questions = [];
  const repondre = (accord) => async (dialogue) => {
    questions.push(dialogue.message());
    await (accord ? dialogue.accept() : dialogue.dismiss());
  };
  page.once('dialog', repondre(false));
  await arreter.click();
  expect(questions).toEqual([CONFIRMATION]);
  await expect(panneau).toBeVisible();
  await expect(arreter).toBeEnabled();
  expect(envois).toEqual([]);

  page.once('dialog', repondre(true));
  await arreter.click();
  const pendant = bouton(panneau, 'Arrêt en cours…');
  await expect(pendant).toHaveAttribute('aria-busy', 'true');
  for (const b of await boutonsDe(panneau).all()) await expect(b).toBeDisabled();
  relacher();

  await expect(panneau).toHaveCount(0);
  expect(envois).toEqual([{ action: 'arreter-le-ticket', id: 1 }]);
  const retour = colonne(page, 'À trier').locator('.ticket[data-id="1"]');
  await expect(retour).toBeFocused();
  await expect(retour).toContainText('Non réalisé : arrêté à ta demande');
  const pause = avis(page, 'En pause.');
  await expect(texte(pause)).toHaveText(
    'En pause. #1 est arrêté à ta demande. Il est revenu dans «\u00a0À trier\u00a0». Rien ne démarre avant que tu mettes un ticket dans «\u00a0Prêt\u00a0» ou que tu continues.',
  );
  await expect(pause.getByRole('button', { name: 'Continuer' })).toBeEnabled();
  await expect(page.locator('.toast')).toHaveCount(0);

  // Les trois autres types de ticket en cours ont le même dernier bouton.
  const fichier = join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json');
  const kanban = JSON.parse(readFileSync(fichier, 'utf8'));
  const autres = [
    { id: 2, type: 'revue', perimetre: 'tout' },
    { id: 3, type: 'audit', perimetre: 'tout' },
    { id: 4, type: 'livraison' },
  ];
  for (const autre of autres) {
    kanban.tickets.push({ ...kanban.tickets[0], texte: '', titre: null, ...autre, statut: 'en-cours' });
  }
  kabiri.ecrire('factory/suivis/kanban.json', { ...kanban, suivant: 5 });
  for (const { id } of autres) {
    await colonne(page, 'Développement').locator(`.ticket[data-id="${id}"]`).click();
    await expect(boutonsDe(panneau).last()).toHaveText(ARRETER);
    await bouton(panneau, 'Fermer').click();
  }
});

test('REQ014_AC16_AC17 : arrêt refusé si le ticket a fini ; bouton inactif quand Kabiri est arrêté (P-008)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, TITRE, 'Copier la liste');
  await page.goto(kabiri.adresse);
  const panneau = page.getByRole('dialog');
  const arreter = bouton(panneau, ARRETER);
  await colonne(page, 'Développement').locator('.ticket[data-id="1"]').click();

  page.once('dialog', async (dialogue) => {
    kabiri.kanban(['fait', '1']);
    await dialogue.accept();
  });
  await arreter.click();
  await expect(panneau.getByRole('alert')).toHaveText(
    "Le ticket #1 n'est plus en cours : rien n'a changé. Ferme ce panneau pour voir où il en est.",
  );
  await expect(arreter).toBeEnabled();
  await expect(bouton(panneau, 'Fermer')).toBeEnabled();
  await bouton(panneau, 'Fermer').click();

  // La session du suivant se coupe : le bouton est là aussi.
  kabiri.finir(1, '{"is_error": false, "result": "fait"}');
  await kabiri.attendreSession(2);
  kabiri.finir(2, '{"is_error": true, "result": "limite d’usage atteinte"}');
  await expect(avis(page, 'En pause.')).toContainText("s'est coupée");
  await colonne(page, 'Développement').locator('.ticket[data-id="2"]').click();
  await expect(panneau).toContainText('limite d’usage atteinte');
  await expect(arreter).toBeEnabled();

  await kabiri.couper();
  await expect(arreter).toBeDisabled();
  await expect(arreter).toBeVisible();
  await kabiri.relancer();
  await expect(arreter).toBeEnabled();
});

test('REQ015_AC5_AC6_AC7_AC8 REQ046_AC23 : un kanban.json ou des choix de MCP illisibles se disent sur la page jusqu’à leur réparation (P-009)', async ({
  page,
  context,
}) => {
  kabiri = await lancerTraitement(context, 'Copier la liste');
  await garderDansPret(kabiri, 'Trier les notes');
  kabiri.kanban(['bloqué', '1', 'tests rouges.']);
  kabiri.finir(1, '{"is_error": false, "result": "bloqué"}');
  const pause = avis(page, 'En pause.');
  const alertes = page.getByRole('alert');
  const tous = page.locator('.avis');
  const pret = colonne(page, 'Prêt').locator('.ticket');
  const toastPause = page.locator('.toast').filter({ hasText: 'En pause' });
  await page.goto(kabiri.adresse);
  await expect(pause).toBeVisible();
  const fichier = join(kabiri.dossier, '.kabiri/factory/suivis/kanban.json');
  let intact = readFileSync(fichier, 'utf8');
  const abimer = () => kabiri.ecrire('factory/suivis/kanban.json', '{');
  const reparer = () => kabiri.ecrire('factory/suivis/kanban.json', intact);

  // Page ouverte : l'avis remplace la pause, les derniers tickets connus restent.
  abimer();
  await expect(alertes).toHaveText(AVIS_ILLISIBLE);
  await expect(tous).toHaveCount(1);
  await expect(alertes.getByRole('button')).toHaveCount(0);
  await expect(pause).toHaveCount(0);
  await expect(pret).toContainText(['Trier les notes']);
  await expect(colonne(page, 'À trier')).toContainText('Copier la liste');
  reparer();
  await expect(pause).toBeVisible();
  await expect(alertes).toHaveCount(0);
  await expect(toastPause).toHaveCount(0);

  abimer();
  await expect(alertes).toHaveText(AVIS_ILLISIBLE);
  await page.getByRole('link', { name: 'Revues', exact: true }).click();
  await expect(tous).toHaveCount(0);

  // Premier chargement : le même avis, les colonnes restent vides.
  await page.goto(`${kabiri.adresse}/#/`);
  await page.reload();
  await expect(alertes).toHaveText(AVIS_ILLISIBLE);
  await expect(colonne(page, 'Prêt')).toBeVisible();
  await expect(pret).toHaveCount(0);
  reparer();
  await expect(alertes).toHaveCount(0);
  await expect(pret).toContainText(['Trier les notes']);
  await expect(pause).toBeVisible();
  await expect(toastPause).toHaveCount(0);

  // Après les questions ; l'échec d'un bouton d'avis n'ajoute pas un second avis, ni après.
  kabiri.demander('evolution', 'AskUserQuestion', {
    questions: [{ header: 'Tri', question: 'Trier dans quel ordre ?', options: [] }],
  });
  await expect(avis(page, "L'évolution te pose une question.")).toBeVisible();
  // La réparation doit garder la question.
  intact = readFileSync(fichier, 'utf8');
  await page.route('**/api/kanban', (route) =>
    route.fulfill({ status: 400, json: { erreur: 'refusé' } }),
  );
  await pause.getByRole('button', { name: 'Continuer' }).click();
  await expect(alertes).toHaveText('refusé');
  abimer();
  await expect(alertes).toHaveText(AVIS_ILLISIBLE);
  await expect(tous).toHaveText([/te pose une question/, /^Aucun ticket ne démarre\./]);
  reparer();
  await expect(pause).toBeVisible();
  await expect(alertes).toHaveCount(0);

  // Il remplace aussi l'attente et la construction interrompue ; « Kabiri est arrêté. » le suit.
  for (const attente of [{ genre: 'atelier' }, { genre: 'interrompue', cause: 'coupée' }]) {
    const debut = attente.genre === 'atelier' ? 'Atelier en cours.' : 'Construction interrompue.';
    await page.route('**/donnees/traitement.json', (route) =>
      route.fulfill({ json: { pauses: [], attente } }),
    );
    kabiri.relire();
    await expect(avis(page, debut)).toBeVisible();
    await page.route('**/donnees/traitement.json', (route) =>
      route.fulfill({ status: 400, json: { erreur: 'cause' } }),
    );
    kabiri.relire();
    await expect(alertes).toHaveText('Aucun ticket ne démarre. cause');
    await expect(avis(page, debut)).toHaveCount(0);
  }
  await page.unroute('**/donnees/traitement.json');
  kabiri.relire();
  await expect(pause).toBeVisible();

  // Choix de MCP illisibles, « Prêt » vide : l'avis sans bouton, la pause reste.
  intact = readFileSync(fichier, 'utf8');
  kabiri.ecrire('factory/suivis/kanban.json', contenuKanban());
  await expect(pret).toHaveCount(0);
  kabiri.ecrire('mcp.json', '{');
  await expect(alertes).toHaveText(AVIS_MCP_ILLISIBLE);
  await expect(alertes.getByRole('button')).toHaveCount(0);
  await expect(pause).toBeVisible();
  // Sans recharger la page, il part avec le fichier.
  rmSync(join(kabiri.dossier, '.kabiri/mcp.json'));
  await expect(alertes).toHaveCount(0);
  reparer();
  await expect(pret).toContainText(['Trier les notes']);

  // Une autre cause : le message de Kabiri.
  writeFileSync(join(kabiri.dossier, '.git'), 'sans valeur\n');
  kabiri.relire();
  await expect(alertes).toHaveText(/^Aucun ticket ne démarre\. .*git/);
  await expect(alertes).not.toContainText('kanban.json');
  await expect(pause).toHaveCount(0);
  await kabiri.couper();
  await expect(tous).toHaveText([
    /te pose une question/,
    /^Aucun ticket ne démarre\./,
    /^Kabiri est arrêté\./,
  ]);
});
