// REQ-010 : ce qui est annoncé entre deux lectures.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { aAnnoncer, notifier } from './notifications.js';

const lu = (tickets = [], questions = [], pause = null, historique = []) => ({
  projet: { import: null },
  kanban: { tickets, questions },
  traitement: { pauses: pause ? [pause] : [], attente: null },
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

test('REQ010_AC2_AC9 : chaque colonne est annoncée, « Analyse » et « Livré » comprises', () => {
  const colonnes = ['à-trier', 'prêt', 'analyse', 'en-cours', 'fait'];
  const suite = colonnes.map((statut) => lu([ticket(statut)]));
  assert.deepEqual(
    [1, 2, 3, 4, 0].flatMap((i) => titres(aAnnoncer(suite[(i + 4) % 5], suite[i]))),
    ['#8 est prêt', '#8 est en analyse', '#8 est en cours', '#8 est fait', '#8 est à trier'],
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

test('REQ010_AC30 : un arrêt depuis « Analyse » s’annonce ailleurs, sans pause', () => {
  const retour = (cause) => ticket('à-trier', { id: 39, bloque: '2026-12-30T10:00:00Z', cause });
  const avant = lu([ticket('analyse', { id: 39 })]);
  const arrete = lu([retour('arrêté à ta demande')]);
  assert.deepEqual(aAnnoncer(avant, arrete), [
    { titre: '#39 est à trier', texte: 'Copier la liste' },
  ]);
  // Rien sur la page qui a demandé l'arrêt.
  assert.deepEqual(aAnnoncer(avant, arrete, (id) => id === 39), []);
  // Un échec avant sa session met en pause : la pause seule.
  const pause = { ticket: 39, genre: 'echec', cause: 'git en échec' };
  assert.deepEqual(titres(aAnnoncer(avant, lu([retour(pause.cause)], [], pause))), ['En pause']);
});

test('REQ010_AC9 : la question d’une analyse dit le numéro de son ticket', () => {
  const question = { id: 'a', analyse: 41, outil: 'Bash', entree: {} };
  assert.deepEqual(titres(aAnnoncer(lu(), lu([], [question]))), ['#41 demande une autorisation']);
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

test('REQ101_AC7 : une seconde pause s’annonce sous son numéro, sans répéter la première', () => {
  const seconde = { ticket: 9, genre: 'coupure', cause: 'limite d’usage atteinte' };
  const causes = (...pauses) => ({ ...lu(), traitement: { pauses, attente: null } });
  const coupee = {
    titre: 'En pause',
    texte: "La session de #9 s'est coupée\u00a0: limite d’usage atteinte",
    attend: true,
  };
  assert.deepEqual(aAnnoncer(causes(PAUSE), causes(PAUSE, seconde)), [coupee]);
  assert.deepEqual(aAnnoncer(causes(), causes(PAUSE, seconde)), [EN_PAUSE, coupee]);
  assert.deepEqual(aAnnoncer(causes(PAUSE, seconde), causes(PAUSE, seconde)), []);
  // La première levée de la liste, celle qui reste ne se redit pas.
  assert.deepEqual(aAnnoncer(causes(PAUSE, seconde), causes(seconde)), []);
  // L'arrêt demandé ici reste muet à côté d'une autre cause.
  const demande = { ticket: 9, genre: 'demande', cause: 'arrêté à ta demande' };
  assert.deepEqual(aAnnoncer(causes(), causes(PAUSE, demande), (id) => id === 9), [EN_PAUSE]);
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

// La liste des discussions, comme la rend `discussions.json`.
const liste = (...discussions) => ({ ...lu(), discussions: { produit: true, discussions } });
// La ligne d'une discussion, d'après ses messages puis sa proposition.
const ligne = (id, messages, proposee = null) => {
  const dernier = messages.at(-1);
  const attendue = messages.flatMap((m) => m.questions).find((q) => q.attend);
  return {
    id,
    illisible: false,
    dernier: { id: dernier.id, etat: dernier.etat, texte: dernier.texte },
    question: attendue ? { id: attendue.id, questions: attendue.questions } : null,
    proposition: proposee && {
      id: proposee.id,
      titres: proposee.demandes.map((d) => d.titre),
      creee: proposee.tickets !== null,
    },
  };
};
const ILLISIBLE = { id: 'd1', illisible: true, dernier: null, question: null, proposition: null };
// Une seule discussion, `d1` ; sans message, elle n'est pas dans la liste.
const fil = (messages = [], proposee = null) =>
  liste(...(messages.length ? [ligne('d1', messages, proposee)] : []));
const message = (etat, autres) => ({
  id: 'm1',
  texte: 'Partager une recette ?',
  etat,
  questions: [],
  ...autres,
});
const QUESTIONS = [{ header: 'Durée', question: 'Combien de temps ?' }];
const posee = (attend = true) => ({ id: 'q1', questions: QUESTIONS, attend });
const proposition = (titresProposes, autres) => ({
  id: 'p1',
  message: 'm1',
  demandes: titresProposes.map((titre) => ({ titre, texte: 'But.' })),
  tickets: null,
  ...autres,
});
const REPONDU = {
  titre: "L'agent t'a répondu",
  texte: 'Partager une recette ?',
  discussion: 'd1',
};
const PROPOSE = {
  titre: "L'agent propose 3 tickets",
  texte: 'Créer · Ouvrir · Retirer',
  discussion: 'd1',
};
const DEMANDE = {
  titre: "L'agent te pose une question",
  texte: 'Durée\u00a0: Combien de temps ?',
  attend: true,
  discussion: 'd1',
  question: {
    id: 'q1',
    activite: 'discussion',
    outil: 'AskUserQuestion',
    entree: { questions: QUESTIONS },
  },
};
const enCours = fil([message('en-cours')]);
const demandee = fil([message('en-cours', { questions: [posee()] })]);
const troisProposes = proposition(['Créer', 'Ouvrir', 'Retirer']);

test('REQ010_AC9 : titres et textes des annonces de la discussion', () => {
  assert.deepEqual(aAnnoncer(enCours, fil([message('repondu')])), [REPONDU]);
  assert.deepEqual(aAnnoncer(enCours, demandee), [DEMANDE]);
  assert.deepEqual(aAnnoncer(enCours, fil([message('en-cours')], troisProposes)), [PROPOSE]);
  assert.deepEqual(
    titres(aAnnoncer(enCours, fil([message('en-cours')], proposition(['Seul'])))),
    ["L'agent propose 1 ticket"],
  );
  // Sans sujet, la question seule ; plusieurs, séparées par « · ».
  const deux = { ...posee(), questions: [{ question: 'Où ?' }, { question: 'Quand ?' }] };
  assert.equal(
    aAnnoncer(enCours, fil([message('en-cours', { questions: [deux] })]))[0].texte,
    'Où ? · Quand ?',
  );
});

test('REQ010_AC26 : une réponse, une question ou une proposition qui arrive est annoncée', () => {
  // Message envoyé et répondu entre deux lectures.
  assert.deepEqual(aAnnoncer(fil(), fil([message('repondu')])), [REPONDU]);
  const repondue = fil([message('repondu')]);
  assert.deepEqual(aAnnoncer(repondue, repondue), []);
  assert.deepEqual(aAnnoncer(demandee, demandee), []);
  // La question déjà répondue à la première lecture qui la montre n'attend plus.
  const finie = fil([message('en-cours', { questions: [posee(false)] })]);
  assert.deepEqual(aAnnoncer(enCours, finie), []);
  const propose = fil([message('en-cours')], troisProposes);
  assert.deepEqual(aAnnoncer(propose, propose), []);
  // Une proposition qui en remplace une autre est neuve.
  const autre = fil([message('en-cours')], proposition(['Autre'], { id: 'p2' }));
  assert.deepEqual(titres(aAnnoncer(propose, autre)), ["L'agent propose 1 ticket"]);
  // Un message suivant, répondu entre deux lectures.
  const suivante = fil([message('repondu', { id: 'm2', texte: 'Et les images ?' })]);
  assert.deepEqual(aAnnoncer(repondue, suivante), [{ ...REPONDU, texte: 'Et les images ?' }]);
  // Une discussion absente de la liste précédente : tout y est neuf.
  const neuve = ligne('d2', [message('en-cours', { questions: [posee()] })], troisProposes);
  assert.deepEqual(aAnnoncer(repondue, liste(neuve, ...repondue.discussions.discussions)), [
    { ...PROPOSE, discussion: 'd2' },
    { ...DEMANDE, discussion: 'd2' },
  ]);
  // Liste pas encore lue, ligne illisible avant ou après : rien.
  const apres = fil([message('repondu', { questions: [posee()] })], troisProposes);
  const illisible = liste(ILLISIBLE);
  assert.deepEqual(aAnnoncer(lu(), apres), []);
  assert.deepEqual(aAnnoncer({}, apres), []);
  assert.deepEqual(aAnnoncer(illisible, apres), []);
  assert.deepEqual(aAnnoncer(apres, illisible), []);
  assert.deepEqual(aAnnoncer(apres, lu()), []);
});

test('REQ010_AC27 : la discussion affichée tait ses annonces, et elles seules', () => {
  const question = { id: 'a', ticket: 9, outil: 'Bash', entree: {} };
  const apres = {
    ...fil([message('repondu', { questions: [posee()] })], troisProposes),
    ...{ kanban: { tickets: [ticket('fait')], questions: [question] } },
    traitement: { pauses: [PAUSE], attente: null },
  };
  const avant = { ...enCours, kanban: { tickets: [ticket('en-cours')], questions: [] } };
  const tickets = ['#8 est fait', 'En pause', '#9 demande une autorisation'];
  assert.deepEqual(titres(aAnnoncer(avant, apres, undefined, 'd1')), tickets);
  // Autre onglet ou page masquée : elles partent.
  assert.equal(aAnnoncer(enCours, demandee, undefined, null).length, 1);
  assert.deepEqual(aAnnoncer(enCours, demandee, undefined, 'd1'), []);
  // Deux discussions, dont une affichée : seule l'autre est annoncée.
  const deux = (...etats) => liste(...etats.map(([id, etat]) => ligne(id, [message(etat)])));
  const enAttente = deux(['d1', 'en-cours'], ['d2', 'en-cours']);
  const repondues = deux(['d2', 'repondu'], ['d1', 'repondu']);
  assert.deepEqual(aAnnoncer(enAttente, repondues, undefined, 'd1'), [
    { ...REPONDU, discussion: 'd2' },
  ]);
  assert.deepEqual(aAnnoncer(enAttente, repondues, undefined, 'd2'), [REPONDU]);
});

test('REQ010_AC26_AC27 : une question de la discussion sous les yeux ne donne que le son', (t) => {
  // Du navigateur, ce que `notifier` en touche : la visibilité, les notifications et les sons.
  const notifiees = [];
  let sons = 0;
  Object.assign(globalThis, {
    document: { hidden: false },
    Notification: class {
      static permission = 'granted';
      constructor(titre) {
        notifiees.push(titre);
      }
      close() {}
    },
    AudioContext: class {
      state = 'suspended';
      constructor() {
        sons += 1;
      }
      async resume() {}
      close() {}
    },
  });
  t.after(() => {
    for (const nom of ['document', 'Notification', 'AudioContext']) delete globalThis[nom];
  });
  // Ce que donne la lecture de `etat`, la discussion `affichee` à l'écran.
  const lire = (etat, affichee = 'd1') => {
    notifiees.length = 0;
    sons = 0;
    notifier(etat, affichee);
    return { sons, notifiees: [...notifiees] };
  };
  const autre = (id) => fil([message('en-cours', { questions: [{ ...posee(), id }] })]);

  lire(enCours);
  assert.deepEqual(lire(demandee), { sons: 1, notifiees: [] });
  // Une seule fois.
  assert.deepEqual(lire(demandee), { sons: 0, notifiees: [] });
  // Avec d'autres annonces : un seul son, et les trois places restent aux autres.
  const autorisation = { id: 'a', ticket: 9, outil: 'Bash', entree: {} };
  lire({ ...enCours, kanban: { tickets: [ticket('en-cours')], questions: [] } });
  const ensemble = lire({
    ...autre('q2'),
    kanban: { tickets: [ticket('fait')], questions: [autorisation] },
    traitement: { pauses: [PAUSE], attente: null },
  });
  assert.deepEqual(ensemble, {
    sons: 1,
    notifiees: ['#8 est fait', 'En pause', '#9 demande une autorisation'],
  });
  // Page masquée, puis une autre discussion affichée : l'annonce entière.
  globalThis.document.hidden = true;
  assert.deepEqual(lire(autre('q3')), { sons: 1, notifiees: [DEMANDE.titre] });
  globalThis.document.hidden = false;
  assert.deepEqual(lire(autre('q4'), 'd2'), { sons: 1, notifiees: [DEMANDE.titre] });
  // Déjà là à l'ouverture de la page : rien.
  lire({});
  assert.deepEqual(lire(demandee), { sons: 0, notifiees: [] });

  // La liste ne donne que la première demande d'une discussion : le fil affiché les a toutes. Sa
  // table est modifiée sur place, comme dans la page.
  const fils = new Map();
  const demande = (id, attend = true) => ({ ...posee(attend), id });
  const liste1 = (...questions) => fil([message('en-cours', { questions })]);
  const leFil = (...questions) => {
    fils.set('d1', { illisible: false, messages: [message('en-cours', { questions })] });
  };
  const sonsDe = (deLaListe, duFil) => {
    leFil(...duFil);
    return lire({ ...liste1(...deLaListe), fils }).sons;
  };
  // Un fil lu pour la première fois ne sonne pas.
  lire({ ...liste1(demande('a')), fils: new Map() });
  assert.equal(sonsDe([demande('a')], [demande('a'), demande('b')]), 0);
  // Une seconde demande pendant la première sonne à son arrivée, pas quand la première est
  // répondue.
  const deux = [demande('a'), demande('c')];
  assert.equal(sonsDe(deux, [demande('a'), demande('b'), demande('c')]), 1);
  const reste = [demande('a', false), demande('b', false), demande('c')];
  assert.equal(sonsDe(reste, reste), 0);
  // La liste et le fil, lus à part, peuvent être en avance l'un sur l'autre : un seul son.
  assert.equal(sonsDe([demande('d')], reste), 1);
  assert.equal(sonsDe([demande('d')], [demande('d')]), 0);
  assert.equal(sonsDe([demande('d')], [demande('d'), demande('e')]), 1);
  assert.equal(sonsDe([demande('e')], [demande('d', false), demande('e')]), 0);
});

test('REQ010_AC11 : tickets, proposition, réponse, pause puis questions, discussion comprise', () => {
  const question = { id: 'a', ticket: 9, outil: 'Bash', entree: {} };
  const avant = { ...enCours, kanban: { tickets: [ticket('en-cours')], questions: [] } };
  const repondue = ligne('d1', [message('repondu')], troisProposes);
  const interrogee = ligne('d2', [message('en-cours', { questions: [posee()] })]);
  const apres = liste(interrogee, repondue);
  const discussion = [PROPOSE.titre, REPONDU.titre];
  // Trois au plus : les trois dernières.
  assert.deepEqual(
    titres(
      aAnnoncer(avant, {
        ...apres,
        kanban: { tickets: [ticket('fait')], questions: [question] },
      }),
    ),
    [REPONDU.titre, '#9 demande une autorisation', DEMANDE.titre],
  );
  const sansQuestion = fil([message('repondu')], troisProposes);
  assert.deepEqual(
    titres(
      aAnnoncer(avant, {
        ...sansQuestion,
        kanban: { tickets: [ticket('fait')], questions: [] },
      }),
    ),
    ['#8 est fait', ...discussion],
  );
  assert.deepEqual(
    titres(aAnnoncer(enCours, { ...sansQuestion, traitement: { pauses: [PAUSE], attente: null } })),
    [...discussion, 'En pause'],
  );
});

test('REQ010_AC29 : arrêt, interruption, erreur, nouvelle discussion et création : rien', () => {
  for (const etat of ['arrete', 'interrompu', 'erreur']) {
    const coupee = fil([message(etat, { questions: [posee(false)] })]);
    assert.deepEqual(aAnnoncer(demandee, coupee), [], etat);
  }
  const repondue = fil([message('repondu')], troisProposes);
  assert.deepEqual(aAnnoncer(repondue, fil()), []);
  const creee = proposition(['Créer', 'Ouvrir', 'Retirer'], { tickets: [{ id: 3 }] });
  assert.deepEqual(aAnnoncer(repondue, fil([message('repondu')], creee)), []);
  // Une ancienne discussion ouverte : le fil affiché change, pas la liste.
  const premiere = [message('repondu')];
  const ancienne = [message('repondu', { id: 'm2' })];
  const anciennes = liste(ligne('d1', premiere, troisProposes), ligne('d2', ancienne));
  const ouverte = (id, messages, proposee = null) => ({
    ...anciennes,
    discussion: { id, illisible: false, messages, proposition: proposee },
  });
  for (const vue of [null, 'd2']) {
    const annonces = aAnnoncer(
      ouverte('d1', premiere, troisProposes),
      ouverte('d2', ancienne),
      undefined,
      vue,
    );
    assert.deepEqual(annonces, [], String(vue));
  }
  // Créée ailleurs avant d'avoir été lue ici.
  assert.deepEqual(aAnnoncer(fil([message('repondu')]), fil([message('repondu')], creee)), []);
});

test('REQ104_AC16 : un blocage et sa relance ne s’annoncent pas, seule la pause, une fois', () => {
  const message = (texte) => ({ date: '2026-12-30T17:00:00Z', niveau: 'alerte', texte });
  const suivi = (...messages) => ({ commande: 'improve', statut: 'en-cours', messages });
  const tickets = [ticket('en-cours', { id: 41 })];
  const relance = message('Session bloquée : aucune activité depuis 15 min. Kabiri la relance.');
  const arret = message(
    'Session bloquée : aucune activité depuis 15 min, même après une relance. Kabiri l’a arrêtée.',
  );
  const avant = { ...lu(tickets), suivi: suivi(), suivis: { 41: { suivi: suivi() } } };
  const relancee = { ...lu(tickets), suivi: suivi(relance), suivis: { 41: { suivi: suivi(relance) } } };
  assert.deepEqual(aAnnoncer(avant, relancee), []);
  const cause = 'aucune activité depuis 15 min, même après une relance';
  const enPause = {
    ...lu(tickets, [], { ticket: 41, genre: 'blocage', cause }),
    suivi: suivi(relance, arret),
    suivis: { 41: { suivi: suivi(relance, arret) } },
  };
  assert.deepEqual(aAnnoncer(relancee, enPause), [
    { titre: 'En pause', texte: `#41 est bloqué\u00a0: ${cause}`, attend: true },
  ]);
  assert.deepEqual(aAnnoncer(enPause, enPause), []);
});

const limite = (ticket, fin, nom = 'Limite de 5 h atteinte') => ({
  ticket,
  genre: 'limite',
  cause: nom,
  fin: fin.toISOString(),
});
const annonceDeLimite = (texte) => ({ titre: 'En pause', texte, attend: true });

test('REQ014_AC28 : la pause d’une limite s’annonce une seule fois par ticket arrêté', (t) => {
  t.mock.timers.enable({ apis: ['Date'], now: new Date(2026, 11, 30, 18, 10) });
  const premiere = limite(130, new Date(2026, 11, 30, 20, 0));
  const avant = lu([ticket('en-cours', { id: 130 })]);
  const apres = lu([ticket('en-cours', { id: 130 })], [], premiere);
  assert.deepEqual(aAnnoncer(avant, apres), [
    annonceDeLimite('Limite de 5 h atteinte. #130 reprendra seul à 20:00'),
  ]);
  // La même pause relue, même une fois l'heure passée : rien.
  t.mock.timers.setTime(new Date(2026, 11, 30, 20, 1).getTime());
  assert.deepEqual(aAnnoncer(apres, apres), []);
  // Un second ticket arrêté : sa seule cause.
  const deux = lu([], [], premiere);
  deux.traitement.pauses.push(limite(131, new Date(2026, 11, 30, 21, 0)));
  assert.deepEqual(aAnnoncer(apres, deux), [
    annonceDeLimite('Limite de 5 h atteinte. #131 reprendra seul à 21:00'),
  ]);
});

test('REQ014_AC30 : le nom de la limite et l’heure, avec le jour et l’année s’ils changent', (t) => {
  t.mock.timers.enable({ apis: ['Date'], now: new Date(2027, 0, 1, 18, 10) });
  const texte = (pause) => aAnnoncer(lu(), lu([], [], pause))[0].texte;
  const semaine = 'Limite de la semaine atteinte';
  assert.equal(
    texte(limite(130, new Date(2027, 0, 2, 9, 0), semaine)),
    'Limite de la semaine atteinte. #130 reprendra seul le 2 janv. à 09:00',
  );
  assert.equal(
    texte(limite(130, new Date(2027, 0, 1, 20, 0), 'Limite d’usage atteinte')),
    'Limite d’usage atteinte. #130 reprendra seul à 20:00',
  );
  assert.equal(
    texte(limite(130, new Date(2028, 0, 2, 9, 0))),
    'Limite de 5 h atteinte. #130 reprendra seul le 2 janv. 2028 à 09:00',
  );
});
