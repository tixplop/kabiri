// Les avis (C-004), dans l'ordre de design.md : questions, pause, attentes des tickets ou
// activité interrompue, ou à leur place ce que Kabiri ne peut pas lire, puis arrêt.
import { avis, bouton, chargement, h } from './composants.js';
import { agir } from './donnees.js';
import { abreger, COMMANDES, quand, sansPoint } from './format.js';
import { DEMANDER, ouvrirQuestion, quandEnvoyable, resume, ticketDe } from './vues/question.js';
import { analyseEnCours, colonneDe } from './vues/ticket.js';

const PRET = '«\u00a0Prêt\u00a0»';
const DE = {
  atelier: "L'atelier",
  discussion: "L'agent",
  construction: 'La construction',
  evolution: "L'évolution",
  'prise-en-charge': 'La prise en charge',
};

// L'échec du dernier « Continuer », « Terminer » ou « Reprendre la construction » : son action et
// son message.
let echec = null;

// Kabiri arrêté, l'action reste visible et désactivée.
const modifiante = (etat, texte, action) =>
  quandEnvoyable(etat, bouton(texte, { principal: true, action }));

// Un clic qui n'a qu'une action à envoyer, en chargement jusqu'à la réponse.
function duTraitement(etat, texte, action, redessiner) {
  const element = modifiante(etat, texte, async () => {
    echec = null;
    const reposer = chargement(element);
    try {
      await agir({ action });
    } catch (erreur) {
      echec = { action, message: erreur.message };
      reposer();
      redessiner();
    }
  });
  element.dataset.cle = action;
  return element;
}

// « #7 te pose une question », sans son point.
export function annonce(question) {
  const { activite, outil } = question;
  const ticket = ticketDe(question);
  const de = ticket ? `#${ticket}` : DE[activite];
  return `${de} ${outil === DEMANDER ? 'te pose une question' : 'demande une autorisation'}`;
}

function avisQuestion(etat, question) {
  const action = modifiante(etat, 'Répondre', () => ouvrirQuestion(etat, question));
  action.dataset.cle = `question-${question.id}`;
  return avis({ debut: `${annonce(question)}.`, texte: resume(question), action });
}

const REPRISE = `Rien ne démarre avant que tu mettes un ticket dans ${PRET} ou que tu continues.`;
// Pour chaque genre de pause : ce qui s'est passé, sans son point, puis la suite.
const PAUSES = {
  echec: [
    (n, cause) => `#${n} n'a pas abouti\u00a0: ${cause}`,
    `Il est revenu dans «\u00a0À trier\u00a0». ${REPRISE}`,
  ],
  coupure: [
    (n, cause) => `La session de #${n} s'est coupée\u00a0: ${cause}`,
    'Il sera repris en premier quand tu continueras.',
  ],
  refus: [(n) => `#${n} n'est pas livré, à ta demande`, `Il reste dans ${PRET}. ${REPRISE}`],
  demande: [
    (n) => `#${n} est arrêté à ta demande`,
    `Il est revenu dans «\u00a0À trier\u00a0». ${REPRISE}`,
  ],
  retour: [(n, cause) => `#${n} est fini, mais pas encore dans le projet\u00a0: ${cause}`, REPRISE],
};

export const constatPause = ({ ticket, genre, cause }) =>
  PAUSES[genre][0](ticket, sansPoint(cause));

// Ouvrir l'Atelier ne modifie rien : le bouton reste actif quand Kabiri est arrêté.
function versAtelier() {
  const element = bouton("Ouvrir l'Atelier", {
    principal: true,
    action: () => {
      location.hash = '#/atelier';
    },
  });
  element.dataset.cle = 'ouvrir-atelier';
  return element;
}

function avisPause(etat, pause, redessiner) {
  return avis({
    debut: 'En pause.',
    texte: `${constatPause(pause)}. ${PAUSES[pause.genre][1]}`,
    action: duTraitement(etat, 'Continuer', 'continuer', redessiner),
  });
}

// La première demande de « Développement » ou de « Prêt » qui a un travail dans la copie.
const travailDansLaCopie = (etat) =>
  [...colonneDe(etat, 'en-cours'), ...colonneDe(etat, 'prêt')].find((t) => t.travail);

function avisAttente(etat, attente, redessiner) {
  if (attente.genre === 'evolution') {
    const ouverte = attente.ouverte
      ? ' Si elle tourne encore dans un terminal, attends sa fin.'
      : '';
    return avis({
      debut: 'Évolution inachevée.',
      texte: `«\u00a0${attente.demande}\u00a0» n'est pas finie. Les tickets attendent.${ouverte}`,
      action: duTraitement(etat, 'Terminer', 'terminer', redessiner),
    });
  }
  // Dit même sans ticket qui attend : aucune session ne démarre.
  if (attente.genre === 'mcp') {
    return avis({ debut: 'Aucun ticket ne démarre.', texte: attente.cause, echec: true });
  }
  // Les autres attentes ne se disent que si un ticket attend.
  const unTicketAttend =
    colonneDe(etat, 'prêt').length ||
    (attente.genre === 'fichiers' && travailDansLaCopie(etat)) ||
    colonneDe(etat, 'analyse').some((t) => t.analyse.etat !== 'en-cours');
  if (!unTicketAttend) return null;
  if (attente.genre === 'atelier') {
    return avis({
      debut: 'Atelier en cours.',
      texte: 'Les tickets attendent sa fin ou son arrêt.',
    });
  }
  if (attente.genre === 'a-prendre-en-charge') {
    return avis({
      debut: 'Projet pas encore pris en charge.',
      texte: "Les tickets attendent que tu la lances dans l'Atelier.",
      action: versAtelier(),
    });
  }
  if (attente.genre === 'prise-en-charge') {
    return avis({
      debut: 'Prise en charge en cours.',
      texte: 'Les tickets attendent sa fin.',
    });
  }
  if (attente.genre === 'construction') {
    return avis({
      debut: 'Construction en cours.',
      texte: 'Les tickets attendent sa fin.',
    });
  }
  if (attente.genre === 'commande') {
    const nom = COMMANDES[attente.commande] ?? attente.commande;
    return avis({
      debut: 'Commande en cours.',
      texte: `«\u00a0${nom}\u00a0» a été lancée hors du kanban, ${quand(attente.debut)}. Les tickets attendent sa fin.`,
    });
  }
  // Un commit ferait avancer la branche : le travail gardé n'y entrerait plus.
  const menace = travailDansLaCopie(etat);
  return avis({
    debut: 'Fichiers non commités.',
    texte: menace
      ? [
          'Mets-les de côté avec ',
          h('code', null, 'git stash -u'),
          `, sans les commiter\u00a0: sinon, le travail de #${menace.id} ne pourra plus entrer dans le projet. Les tickets repartiront seuls.`,
        ]
      : 'Commite-les\u00a0: le prochain ticket démarrera seul.',
    fichiers: abreger(attente.fichiers),
  });
}

const avisArret = () =>
  avis({
    debut: 'Kabiri est arrêté.',
    texte: [
      "Dernier état connu, rien n'est modifiable. Relance ",
      h('code', null, 'kabiri'),
      ' dans le dossier du projet\u00a0: la page repartira seule.',
    ],
  });

// L'attente que vise chaque action d'avis.
const GENRES = { terminer: 'evolution', construire: 'interrompue' };
// L'action encore proposée : celle qui a échoué garde son alerte tant qu'elle l'est.
const proposee = (action, pause, attente) =>
  action === 'continuer' ? Boolean(pause) : GENRES[action] === attente?.genre;

// Les activités interrompues : le début de leur avis et l'action qui en sort.
const INTERRUPTIONS = {
  interrompue: [
    'Construction interrompue.',
    (etat, redessiner) =>
      duTraitement(etat, 'Reprendre la construction', 'construire', redessiner),
  ],
  'prise-en-charge-interrompue': ['Prise en charge interrompue.', versAtelier],
};

// Une activité interrompue : en plus du kanban, dans la commande en cours.
function avisInterruption(etat, { genre, cause }, redessiner) {
  const [debut, action] = INTERRUPTIONS[genre];
  return avis({
    debut,
    texte: `${sansPoint(cause)}. Rien ne reprend sans toi.`,
    action: action(etat, redessiner),
  });
}

// La pause et les attentes ne se montrent que dans le kanban.
export function lesAvis(etat, vue, redessiner) {
  const kanban = vue === 'kanban';
  // L'onglet Atelier montre les questions de l'atelier en entier, et l'onglet Analyse celles du
  // ticket qu'il analyse : pas d'avis pour elles.
  const analyse = vue === 'analyse' ? analyseEnCours(etat)?.id : undefined;
  const questions = (etat.kanban?.questions ?? []).filter(
    (q) =>
      (vue !== 'atelier' || q.activite !== 'atelier') &&
      (analyse === undefined || ticketDe(q) !== analyse),
  );
  // Ce que Kabiri ne peut pas lire remplace la pause et les attentes, qu'il ne vérifie plus.
  const empechement = kanban ? etat.empechement : undefined;
  const { pause, attente: retenue } = (!empechement && etat.traitement) || {};
  const reprise = Object.hasOwn(INTERRUPTIONS, retenue?.genre) && (kanban || vue === 'en-cours');
  const visibles = kanban || reprise;
  const attente = visibles ? retenue : null;
  // Ce que visait l'action refusée n'est plus là : son alerte non plus.
  if (visibles && echec && !proposee(echec.action, pause, attente)) echec = null;
  return [
    ...questions.map((q) => avisQuestion(etat, q)),
    echec && visibles ? avis({ texte: echec.message, echec: true }) : null,
    empechement
      ? avis({ debut: 'Aucun ticket ne démarre.', texte: empechement, echec: true })
      : null,
    pause && kanban ? avisPause(etat, pause, redessiner) : null,
    attente && !reprise ? avisAttente(etat, attente, redessiner) : null,
    reprise ? avisInterruption(etat, attente, redessiner) : null,
    etat.arrete ? avisArret() : null,
  ].filter(Boolean);
}
