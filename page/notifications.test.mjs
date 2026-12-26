// REQ-010 : ce qui est annoncé entre deux lectures.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { aAnnoncer } from './notifications.js';

const lu = (tickets = [], questions = [], pause = null, historique = []) => ({
  projet: { import: null },
  kanban: { tickets, questions },
  traitement: { pause, attente: null },
  historique,
});
const ticket = (statut, autres) => ({
  id: 8,
  statut,
  titre: 'Copier la liste',
  type: 'demande',
  ...autres,
});
const PAUSE = { ticket: 8, genre: 'echec', cause: 'tests rouges.' };
const FAIT = { titre: '#8 est fait', texte: 'Copier la liste' };
const EN_PAUSE = {
  titre: 'En pause',
  texte: "#8 n'a pas abouti\u00a0: tests rouges",
  attend: true,
};
// La demande du ticket, livrée ou non.
const commande = (produit) => ({ id: 'c1', commande: 'improve', statut: 'terminé', produit });
const titres = (annonces) => annonces.map((a) => a.titre);

test('REQ010_AC2 : un ticket fait et une mise en pause donnent chacun une notification', () => {
  assert.deepEqual(aAnnoncer(lu([ticket('en-cours')]), lu([ticket('fait')])), [FAIT]);
  assert.deepEqual(aAnnoncer(lu(), lu([], [], PAUSE)), [EN_PAUSE]);
  assert.deepEqual(aAnnoncer(lu([ticket('en-cours')]), lu([ticket('fait')], [], PAUSE)), [
    FAIT,
    EN_PAUSE,
  ]);
  // Rien de neuf, puis la première lecture d'une page : rien à annoncer.
  const etat = lu([ticket('fait')], [], PAUSE);
  assert.deepEqual(aAnnoncer(etat, etat), []);
  assert.deepEqual(aAnnoncer({}, etat), []);
  // Un ticket jamais vu ailleurs que dans « Fait » n'est pas une nouvelle.
  assert.deepEqual(aAnnoncer(lu(), lu([ticket('fait')])), []);
});

test('REQ010_AC2 : chaque colonne est annoncée, « Livré » comprise', () => {
  const colonnes = ['à-trier', 'prêt', 'en-cours', 'fait'];
  const suite = colonnes.map((statut) => lu([ticket(statut)]));
  assert.deepEqual(
    [1, 2, 3, 0].flatMap((i) => titres(aAnnoncer(suite[(i + 3) % 4], suite[i]))),
    ['#8 est prêt', '#8 est en cours', '#8 est fait', '#8 est à trier'],
  );
  const faite = ticket('fait', { commande: 'c1' });
  const avant = lu([faite], [], null, [commande(null)]);
  const apres = lu([faite], [], null, [commande('v0.2.0')]);
  assert.deepEqual(aAnnoncer(avant, apres), [{ titre: '#8 est livré', texte: 'Copier la liste' }]);
  assert.deepEqual(aAnnoncer(apres, apres), []);
  // Passé par deux colonnes entre deux lectures : la dernière seulement.
  assert.deepEqual(titres(aAnnoncer(lu([ticket('en-cours')]), apres)), ['#8 est livré']);
});

test('REQ010_AC2 : le retour d’un échec est tu, la pause l’annonce ; une livraison reportée non', () => {
  const echoue = ticket('à-trier', { bloque: '2026-12-25T10:00:00Z', cause: 'tests rouges' });
  const enCours = lu([ticket('en-cours')]);
  // Le retour arrive avant la pause, ou avec elle.
  assert.deepEqual(aAnnoncer(enCours, lu([echoue])), []);
  assert.deepEqual(aAnnoncer(enCours, lu([echoue], [], PAUSE)), [EN_PAUSE]);
  assert.deepEqual(aAnnoncer(lu([echoue]), lu([echoue], [], PAUSE)), [EN_PAUSE]);
  // Reportée par une revue : aucune pause ne viendra le dire.
  const reportee = { ...echoue, cause: 'Revue : à corriger avant livraison' };
  assert.deepEqual(titres(aAnnoncer(lu([ticket('prêt')]), lu([reportee]))), ['#8 est à trier']);
});

test('REQ010_AC7 : ni ce qui est fait ici, ni ce qui était là, ni un import', () => {
  const avant = lu([ticket('à-trier'), ticket('en-cours', { id: 9 })]);
  const question = { id: 'a', ticket: 9, outil: 'Bash', entree: {} };
  const apres = lu([ticket('prêt'), ticket('fait', { id: 9 })], [question]);
  // Seul le ticket visé ici est tu.
  assert.deepEqual(titres(aAnnoncer(avant, apres, (id) => id === 8)), [
    '#9 est fait',
    '#9 demande une autorisation',
  ]);
  // Tant que l'historique n'a pas été lu, aucune colonne n'est connue.
  const sans = { ...avant, historique: undefined };
  assert.deepEqual(titres(aAnnoncer(sans, apres)), ['#9 demande une autorisation']);
  const propose = { import: { remis: false } };
  assert.deepEqual(aAnnoncer({ ...avant, projet: propose }, apres), []);
  assert.deepEqual(aAnnoncer(avant, { ...apres, projet: propose }), []);
});

test('REQ010_AC1 : une question qui arrive donne le numéro du ticket et le sujet', () => {
  const demande = {
    id: 'a',
    ticket: 7,
    outil: 'AskUserQuestion',
    entree: { questions: [{ header: 'Stack', question: 'Laquelle ?' }, { question: 'Où ?' }] },
  };
  const autorisation = { id: 'b', ticket: 7, outil: 'Bash', entree: { description: 'Lire' } };
  const annonces = aAnnoncer(lu(), lu([], [demande, autorisation]));
  assert.deepEqual(
    annonces.map((a) => [a.question, a.attend]),
    [
      [demande, true],
      [autorisation, true],
    ],
  );
  // Déjà là à la lecture précédente.
  assert.deepEqual(aAnnoncer(lu([], [demande]), lu([], [demande])), []);
});

test('REQ010_AC9 : titres et textes des questions et autorisations', () => {
  const entree = { questions: [{ header: 'Stack', question: 'Laquelle ?' }, { question: 'Où ?' }] };
  const questions = [
    { id: 'a', ticket: 7, outil: 'AskUserQuestion', entree },
    { id: 'b', ticket: 7, outil: 'Bash', entree: { description: 'Lire' } },
    { id: 'c', activite: 'atelier', outil: 'AskUserQuestion', entree },
  ];
  assert.deepEqual(
    aAnnoncer(lu(), lu([], questions)).map((a) => [a.titre, a.texte]),
    [
      ['#7 te pose une question', 'Stack\u00a0: Laquelle ? · Où ?'],
      ['#7 demande une autorisation', 'Bash\u00a0: Lire'],
      ["L'atelier te pose une question", 'Stack\u00a0: Laquelle ? · Où ?'],
    ],
  );
});

test('REQ010_AC11 : tickets, pause puis questions, les trois dernières au plus', () => {
  const question = { id: 'a', ticket: 9, outil: 'Bash', entree: {} };
  const tickets = (statut) => [8, 9].map((id) => ticket(statut, { id }));
  assert.deepEqual(
    titres(aAnnoncer(lu(tickets('en-cours')), lu(tickets('fait'), [question], PAUSE))),
    ['#9 est fait', 'En pause', '#9 demande une autorisation'],
  );
});

test('REQ014_AC18 : un arrêt demandé est tu sur la page qui l’a demandé, annoncé une fois ailleurs', () => {
  const pause = { ticket: 8, genre: 'demande', cause: 'arrêté à ta demande' };
  const retour = ticket('à-trier', { bloque: '2026-12-25T10:00:00Z', cause: pause.cause });
  const avant = lu([ticket('en-cours')]);
  const apres = lu([retour], [], pause);
  assert.deepEqual(aAnnoncer(avant, apres, (id) => id === 8), []);
  assert.deepEqual(aAnnoncer(avant, apres), [
    { titre: 'En pause', texte: '#8 est arrêté à ta demande', attend: true },
  ]);
  // Les autres pauses restent dites sur la page qui vise leur ticket.
  assert.deepEqual(aAnnoncer(lu(), lu([], [], PAUSE), (id) => id === 8), [EN_PAUSE]);
});

test('REQ040_AC5_AC7 : une question de la prise en charge est annoncée sous son nom', () => {
  const entree = { questions: [{ question: 'Quelle version de départ ?' }] };
  const questions = [
    { id: 'a', activite: 'prise-en-charge', outil: 'AskUserQuestion', entree },
    { id: 'b', activite: 'prise-en-charge', outil: 'Bash', entree: { description: 'Tester' } },
  ];
  assert.deepEqual(titres(aAnnoncer(lu(), lu([], questions))), [
    'La prise en charge te pose une question',
    'La prise en charge demande une autorisation',
  ]);
});
