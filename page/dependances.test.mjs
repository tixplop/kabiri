// REQ-084 : ce qu'un ticket attend, écrit sur sa carte.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  aCocher,
  aDeplacer,
  attendus,
  lignesDAttente,
  phraseDAttente,
  retenue,
} from './dependances.js';

const t = (id, statut, depend_de, etat) => ({
  id,
  statut,
  depend_de,
  analyse: etat ? { etat } : undefined,
});
const analyse = (id, depend_de, etat = 'terminée') => t(id, 'analyse', depend_de, etat);
// La ligne attendue, avec ses espaces insécables.
const A_TRIER = (sujet, pronom) =>
  `${sujet} dans «\u00a0À trier\u00a0»\u00a0: mets-${pronom} dans «\u00a0Prêt\u00a0».`;
const POUR_DEBLOQUER = (numeros) =>
  `Pour débloquer, mets ${numeros} dans «\u00a0Prêt\u00a0», au-dessus de ce ticket.`;

test('REQ084_AC7 : la carte nomme les seuls tickets attendus pas encore faits', () => {
  const tickets = [t(38, 'en-cours'), t(39, 'fait'), t(40, 'prêt')];
  const demande = t(42, 'prêt', [38, 39, 40, 99]);
  assert.deepEqual(
    attendus([...tickets, demande], demande).map((a) => a.id),
    [38, 40],
  );
  for (const montre of [
    t(42, 'à-trier', [40]),
    t(42, 'prêt', [40]),
    analyse(42, [40]),
    analyse(42, [40], 'échouée'),
  ])
    assert.deepEqual(lignesDAttente(tickets, montre), ['Attend #40']);
  // Analyse en cours ou interrompue, demande en développement ou faite : rien.
  for (const muet of [
    analyse(42, [40], 'en-cours'),
    analyse(42, [40], 'interrompue'),
    t(42, 'en-cours', [40]),
    t(42, 'fait', [40]),
    // Plus rien à attendre.
    t(42, 'prêt', [39]),
  ])
    assert.deepEqual(lignesDAttente(tickets, muet), []);
});

test('REQ084_AC10 : « Attend #40, #41 » par numéro croissant, rien si la liste est vide ou absente', () => {
  const tickets = [t(41, 'prêt'), t(40, 'prêt')];
  assert.deepEqual(lignesDAttente(tickets, t(42, 'prêt', [41, 40])), ['Attend #40, #41']);
  for (const liste of [[], undefined])
    assert.deepEqual(lignesDAttente(tickets, t(42, 'prêt', liste)), []);
});

test('REQ084_AC11 : les tickets attendus dans « À trier » sont à mettre dans « Prêt »', () => {
  const tickets = [t(40, 'à-trier'), t(41, 'à-trier'), t(43, 'prêt')];
  assert.equal(aDeplacer([tickets[1], tickets[2]]), A_TRIER('#41 est', 'le'));
  assert.equal(aDeplacer(tickets), A_TRIER('#40, #41 sont', 'les'));
  assert.equal(aDeplacer([tickets[2]]), null);
  assert.deepEqual(lignesDAttente(tickets, t(42, 'prêt', [41, 43])), [
    'Attend #41, #43',
    A_TRIER('#41 est', 'le'),
  ]);
});

test('REQ084_AC8_AC12 : une livraison retenue nomme les tickets de « Analyse » et ce qu’ils attendent', () => {
  const attendu = [t(40, 'à-trier'), t(41, 'prêt')];
  assert.deepEqual(retenue([...attendu, analyse(43, [41]), analyse(42, [40, 41], 'échouée')]), [
    'Attend #43, qui attend #41.',
    'Attend #42, qui attend #40, #41.',
    POUR_DEBLOQUER('#40, #41'),
  ]);
  assert.deepEqual(retenue([...attendu, analyse(42, [41])]), [
    'Attend #42, qui attend #41.',
    POUR_DEBLOQUER('#41'),
  ]);
  // Rien à déplacer, dans une boucle écrite à la main : pas de dernière ligne.
  assert.deepEqual(retenue([analyse(42, [43]), analyse(43, [42])]), [
    'Attend #42, qui attend #43.',
    'Attend #43, qui attend #42.',
  ]);
});

test('REQ077_AC17 REQ084_AC12 : hors de ce cas, la livraison n’est pas dite retenue', () => {
  const attendu = t(41, 'à-trier');
  const bloque = analyse(42, [41]);
  for (const tickets of [
    [attendu],
    // « Développement » occupé.
    [attendu, bloque, t(38, 'en-cours')],
    // Un ticket de « Analyse » n'attend rien, ou n'est pas analysé.
    [attendu, bloque, analyse(43, [])],
    [attendu, bloque, analyse(43, undefined)],
    [attendu, bloque, analyse(43, [41], 'en-cours')],
    [attendu, bloque, analyse(43, [41], 'interrompue')],
  ])
    assert.equal(retenue(tickets), null);
});

const demande = (id, statut, depend_de) => ({ ...t(id, statut, depend_de), type: 'demande' });

test('REQ085_AC7 : une case par demande pas faite ou déjà listée, les cochées en premier', () => {
  const tickets = [
    demande(50, 'à-trier'),
    demande(41, 'à-trier'),
    demande(45, 'prêt'),
    demande(46, 'prêt'),
    demande(44, 'analyse'),
    demande(43, 'en-cours'),
    demande(39, 'fait'),
    demande(38, 'fait'),
    { ...t(47, 'prêt'), type: 'livraison' },
    { ...t(48, 'à-trier'), type: 'revue' },
  ];
  const ouvert = demande(42, 'analyse', [38, 41, 46]);
  assert.deepEqual(
    aCocher([...tickets, ouvert], ouvert).map((c) => [c.ticket.id, c.coche]),
    [
      // Les cochées, dans l'ordre des colonnes, la faite après les autres.
      [46, true],
      [41, true],
      [38, true],
      // Puis « Développement », « Analyse », « Prêt », « À trier », chacune dans son ordre.
      [43, false],
      [44, false],
      [45, false],
      [50, false],
    ],
  );
  // Aucune autre demande à attendre.
  const seul = demande(42, 'prêt');
  assert.deepEqual(aCocher([seul, demande(39, 'fait'), tickets[8]], seul), []);
});

test('REQ079_AC8 : la phrase d’attente du panneau d’un ticket de « Analyse »', () => {
  const tickets = [t(40, 'prêt'), t(41, 'à-trier'), t(39, 'fait')];
  assert.equal(phraseDAttente(tickets, analyse(42, [40])), 'Le ticket attend #40.');
  assert.equal(
    phraseDAttente(tickets, analyse(42, [41, 40], 'échouée')),
    `Le ticket attend #40, #41. ${A_TRIER('#41 est', 'le')}`,
  );
  for (const liste of [[], [39], undefined])
    assert.equal(
      phraseDAttente(tickets, analyse(42, liste)),
      "Le ticket n'attend aucune autre demande.",
    );
});
