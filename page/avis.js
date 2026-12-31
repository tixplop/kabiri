// Les avis (C-004), dans l'ordre de design.md : questions, pause, attentes des tickets ou
// activité interrompue, ou à leur place ce que Kabiri ne peut pas lire, puis arrêt.
import { avis, bouton, chargement, h } from './composants.js';
import { agir } from './donnees.js';
import {
  abreger,
  COMMANDES,
  finDeLimite,
  heureDeRetour,
  quand,
  rienNeReprend,
  sansPoint,
} from './format.js';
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
const REVENU = 'Il est revenu dans «\u00a0À trier\u00a0».';
const REPRIS_EN_PREMIER = 'Il sera repris en premier quand tu continueras.';
// Pour chaque genre de pause : ce qui s'est passé, sans son point, puis où en est le ticket.
const PAUSES = {
  echec: [(n, cause) => `#${n} n'a pas abouti\u00a0: ${cause}`, REVENU],
  coupure: [
    (n, cause) => `La session de #${n} s'est coupée\u00a0: ${cause}`,
    REPRIS_EN_PREMIER,
  ],
  blocage: [(n, cause) => `#${n} est bloqué\u00a0: ${cause}`, REPRIS_EN_PREMIER],
  refus: [(n) => `#${n} n'est pas livré, à ta demande`, `Il reste dans ${PRET}.`],
  demande: [(n) => `#${n} est arrêté à ta demande`, REVENU],
  // Sans suite : la limite dit elle-même quand le ticket reprend.
  limite: [(n, cause, fin) => `${cause}. #${n} reprendra seul ${heureDeRetour(fin)}`],
  retour: [(n, cause) => `#${n} est fini, mais pas encore dans le projet\u00a0: ${cause}`],
};

export const constatPause = ({ ticket, genre, cause, fin }) =>
  PAUSES[genre][0](ticket, sansPoint(cause), fin);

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

const phrasePause = (pause) =>
  [`${constatPause(pause)}.`, PAUSES[pause.genre][1]].filter(Boolean).join(' ');

// Ce qui attend un geste ; une limite dit elle-même que son ticket repart seul.
function repriseDeDeux(pauses) {
  const limites = pauses.filter((p) => p.genre === 'limite');
  if (!limites.length) return REPRISE;
  if (limites.length === pauses.length) return null;
  return `À part #${limites[0].ticket}, rien ne démarre avant que tu continues.`;
}

// Une cause : sa phrase, la reprise, et l'autre ticket s'il travaille. Deux : une liste.
function avisPause(etat, pauses, redessiner) {
  const action = duTraitement(etat, 'Continuer', 'continuer', redessiner);
  const debut = 'En pause.';
  if (pauses.length > 1) {
    const texte = ['Deux tickets se sont arrêtés.', repriseDeDeux(pauses)].filter(Boolean).join(' ');
    return avis({ debut, texte, causes: pauses.map(phrasePause), action });
  }
  const [pause] = pauses;
  const autre = colonneDe(etat, 'en-cours').find((t) => !t.cause && t.id !== pause.ticket);
  const texte = [
    phrasePause(pause),
    // La phrase d'une coupure, d'un blocage ou d'une limite dit déjà quand le ticket reprend.
    ['coupure', 'blocage', 'limite'].includes(pause.genre) ? null : REPRISE,
    autre ? `#${autre.id} continue pendant la pause.` : null,
  ];
  return avis({ debut, texte: texte.filter(Boolean).join(' '), action });
}

function avisAttente(etat, attente, redessiner) {
  if (attente.genre === 'evolution') {
    const ouverte = attente.ouverte
      ? ' Si elle tourne encore dans un terminal, attends sa fin.'
      : '';
    const tickets = 'Les tickets attendent';
    const suite = attente.limite
      ? `${finDeLimite(attente.limite)}. ${rienNeReprend(tickets)}`
      : `${tickets}.`;
    return avis({
      debut: 'Évolution inachevée.',
      texte: `«\u00a0${attente.demande}\u00a0» n'est pas finie. ${suite}${ouverte}`,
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
  return avis({
    debut: 'Fichiers non commités.',
    texte: 'Commite-les\u00a0: le prochain ticket démarrera seul.',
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
const proposee = (action, pauses, attente) =>
  action === 'continuer' ? pauses.length > 0 : GENRES[action] === attente?.genre;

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
function avisInterruption(etat, { genre, cause, limite }, redessiner) {
  const [debut, action] = INTERRUPTIONS[genre];
  return avis({
    debut,
    texte: rienNeReprend(limite ? finDeLimite(limite) : sansPoint(cause)),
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
  const { pauses = [], attente: retenue } = (!empechement && etat.traitement) || {};
  const reprise = Object.hasOwn(INTERRUPTIONS, retenue?.genre) && (kanban || vue === 'en-cours');
  const visibles = kanban || reprise;
  const attente = visibles ? retenue : null;
  // Ce que visait l'action refusée n'est plus là : son alerte non plus.
  if (visibles && echec && !proposee(echec.action, pauses, attente)) echec = null;
  return [
    ...questions.map((q) => avisQuestion(etat, q)),
    echec && visibles ? avis({ texte: echec.message, echec: true }) : null,
    empechement
      ? avis({ debut: 'Aucun ticket ne démarre.', texte: empechement, echec: true })
      : null,
    pauses.length && kanban ? avisPause(etat, pauses, redessiner) : null,
    attente && !reprise ? avisAttente(etat, attente, redessiner) : null,
    reprise ? avisInterruption(etat, attente, redessiner) : null,
    etat.arrete ? avisArret() : null,
  ].filter(Boolean);
}
