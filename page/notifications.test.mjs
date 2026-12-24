// REQ-010 : ce qui est annoncé entre deux lectures.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { aAnnoncer } from './notifications.js';

const lu = (tickets = [], questions = [], pause = null) => ({
  kanban: { tickets, questions },
  traitement: { pause, attente: null },
});
const ticket = (statut) => ({ id: 8, statut, titre: 'Copier la liste', type: 'demande' });
const PAUSE = { ticket: 8, genre: 'echec', cause: 'tests rouges.' };
const FAIT = { titre: '#8 est fait', texte: 'Copier la liste' };
const EN_PAUSE = { titre: 'En pause', texte: "#8 n'a pas abouti\u00a0: tests rouges" };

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

test('REQ010_AC1 : une question qui arrive donne le numéro du ticket et le sujet', () => {
  const demande = {
    id: 'a',
    ticket: 7,
    outil: 'AskUserQuestion',
    entree: { questions: [{ header: 'Stack', question: 'Laquelle ?' }, { question: 'Où ?' }] },
  };
  const autorisation = { id: 'b', ticket: 7, outil: 'Bash', entree: { description: 'Lire' } };
  const atelier = { ...demande, id: 'c', ticket: undefined, activite: 'atelier' };
  const annonces = aAnnoncer(lu(), lu([], [demande, autorisation, atelier]));
  assert.deepEqual(
    annonces.map((a) => [a.titre, a.texte, a.question]),
    [
      ['#7 te pose une question', 'Stack · Où ?', demande],
      ['#7 demande une autorisation', 'Bash\u00a0: Lire', autorisation],
      ["L'atelier te pose une question", 'Stack · Où ?', atelier],
    ],
  );
  // Déjà là à la lecture précédente.
  assert.deepEqual(aAnnoncer(lu([], [demande]), lu([], [demande])), []);
});
