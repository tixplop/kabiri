// Ce qui est arrivé d'une lecture à l'autre, discussion comprise : un son, puis par annonce une
// notification du navigateur, ou un toast dans la page sans accord ; l'accord est demandé au
// premier clic sur un bouton.
import { annonce, constatPause } from './avis.js';
import { demandesFaites } from './commandes.js';
import { viseIci } from './donnees.js';
import { pluriel } from './format.js';
import { jouer } from './son.js';
import { toast } from './toasts.js';
import { DEMANDER, ouvrirQuestion, resume } from './vues/question.js';
import { commandeDe, fermerPanneau, nomTicket, reportee, ticketsDe } from './vues/ticket.js';

// Retenu par le navigateur une fois l'accord demandé.
const DEMANDE = 'accord-notifications';

// « <sujet> : <question> », pour chaque question de la demande.
const texteDe = (question) =>
  question.outil === DEMANDER
    ? question.entree.questions
        .map((q) => (q.header ? `${q.header}\u00a0: ${q.question}` : q.question))
        .join(' · ')
    : resume(question);

const COLONNES = {
  'à-trier': 'est à trier',
  prêt: 'est prêt',
  analyse: 'est en analyse',
  'en-cours': 'est en cours',
  fait: 'est fait',
  livré: 'est livré',
};
// La colonne qui montre le ticket : « Livré » n'est pas un statut.
function colonneAffichee(etat, t) {
  const commande = commandeDe(etat, t);
  return commande?.produit && demandesFaites([commande]).length ? 'livré' : t.statut;
}

function colonnesChangees(avant, apres, tu) {
  // Sans l'historique, un ticket livré se lirait « Fait ».
  if (avant.kanban === undefined || avant.historique === undefined) return [];
  const connus = new Map(ticketsDe(avant).map((t) => [t.id, t]));
  return ticketsDe(apres).flatMap((t) => {
    const ancien = connus.get(t.id);
    if (!ancien || tu(t.id)) return [];
    const colonne = colonneAffichee(apres, t);
    if (colonne === colonneAffichee(avant, ancien)) return [];
    // Le retour d'un échec : la pause l'annonce. Une analyse arrêtée ne met pas en pause.
    const echec = colonne === 'à-trier' && t.bloque && t.bloque !== ancien.bloque;
    const analyseArretee = ancien.statut === 'analyse' && t.cause === 'arrêté à ta demande';
    if (echec && !reportee(t) && !analyseArretee) return [];
    return [{ titre: `#${t.id} ${COLONNES[colonne]}`, texte: nomTicket(t) }];
  });
}

// La question qui attend dans la ligne d'une discussion, à la forme de celles du kanban.
const questionDeLigne = ({ question }) =>
  question && {
    id: question.id,
    activite: 'discussion',
    outil: DEMANDER,
    entree: { questions: question.questions },
  };
const questionsDesLignes = (etat) =>
  (etat.discussions?.discussions ?? []).map(questionDeLigne).filter(Boolean);

// Chaque discussion à comparer d'une liste à l'autre, `[ancienne, ligne]` : ni celle sous les yeux,
// ni une illisible avant ou après. Sans ancienne, tout y est neuf.
function lignesSuivies(avant, apres, vue) {
  if (!avant.discussions || !apres.discussions) return [];
  const connues = new Map(avant.discussions.discussions.map((l) => [l.id, l]));
  return apres.discussions.discussions.flatMap((ligne) => {
    const ancienne = connues.get(ligne.id);
    const tue = ligne.id === vue || ligne.illisible || ancienne?.illisible;
    return tue ? [] : [[ancienne, ligne]];
  });
}

// La proposition neuve, puis la réponse terminée, d'une ligne à la suivante.
function proposeEtRepondu([ancienne, { id, proposition, dernier }]) {
  const annonces = [];
  if (proposition && !proposition.creee && proposition.id !== ancienne?.proposition?.id) {
    annonces.push({
      titre: `L'agent propose ${pluriel(proposition.titres.length, 'ticket')}`,
      texte: proposition.titres.join(' · '),
      discussion: id,
    });
  }
  const dejaRepondu = ancienne?.dernier.id === dernier.id && ancienne.dernier.etat === 'repondu';
  if (dernier.etat === 'repondu' && !dejaRepondu) {
    annonces.push({ titre: "L'agent t'a répondu", texte: dernier.texte, discussion: id });
  }
  return annonces;
}

const questionsConnues = (etat) =>
  new Set([...(etat.kanban?.questions ?? []), ...questionsDesLignes(etat)].map((q) => q.id));

// Les questions ouvertes de chaque fil lu, par discussion. Seuls les identifiants sont retenus : la
// table des fils est modifiée sur place.
const ouvertesDesFils = (fils = new Map()) =>
  new Map(
    [...fils]
      .filter(([, lu]) => lu && !lu.illisible)
      .map(([id, { messages }]) => [
        id,
        messages.flatMap((m) => m.questions).filter((q) => q.attend).map((q) => q.id),
      ]),
  );

// Une question neuve dans la discussion sous les yeux : son formulaire est à l'écran, elle n'a que
// le son. La liste n'en donne que la première demande, son fil les a toutes ; un fil pas encore lu
// ne dit rien de neuf.
function questionSousLesYeux(avant, apres, vue) {
  if (avant.projet?.import || apres.projet?.import) return false;
  const lues = avant.ouvertes?.get(vue);
  const deLaListe = lignesSuivies(avant, apres, null)
    .filter(([, ligne]) => ligne.id === vue && ligne.question)
    .map(([, ligne]) => ligne.question.id);
  const duFil = (lues && apres.ouvertes.get(vue)) || [];
  const connues = questionsConnues(avant);
  return [...deLaListe, ...duFil].some((id) => !connues.has(id) && !lues?.includes(id));
}

// Chaque cause de pause qui n'était pas là, une à une.
function pausesNouvelles(avant, apres, tu) {
  const connues = new Set((avant.traitement.pauses ?? []).map((p) => JSON.stringify(p)));
  return (apres.traitement?.pauses ?? [])
    .filter((p) => !connues.has(JSON.stringify(p)))
    // L'arrêt demandé ici n'apprend rien à cette page.
    .filter((p) => !(p.genre === 'demande' && tu(p.ticket)))
    .map((p) => ({ titre: 'En pause', texte: constatPause(p), attend: true }));
}

// Les annonces de `avant` à `apres` : `{ titre, texte, attend, question, discussion }`, les trois
// dernières au plus, dans l'ordre tickets, discussion, pause, questions. `tu` : les tickets qu'une
// action d'ici vise. `vue` : la discussion sous les yeux, rien d'elle n'est dans les annonces, ou
// `null`.
// Ce qui n'a pas encore été lu n'annonce rien, un import non plus.
export function aAnnoncer(avant, apres, tu = () => false, vue = null) {
  if (avant.projet?.import || apres.projet?.import) return [];
  const annonces = colonnesChangees(avant, apres, tu);
  const suivies = lignesSuivies(avant, apres, vue);
  annonces.push(...suivies.flatMap(proposeEtRepondu));
  if (avant.traitement !== undefined) annonces.push(...pausesNouvelles(avant, apres, tu));
  const questions = [];
  if (avant.kanban !== undefined) questions.push(...(apres.kanban?.questions ?? []));
  const posees = questions.map((question) => ({ question }));
  for (const [, ligne] of suivies) {
    const question = questionDeLigne(ligne);
    if (question) posees.push({ question, discussion: ligne.id });
  }
  const connues = questionsConnues(avant);
  for (const { question, ...ou } of posees) {
    if (connues.has(question.id)) continue;
    const texte = texteDe(question);
    annonces.push({ titre: annonce(question), texte, attend: true, question, ...ou });
  }
  return annonces.slice(-3);
}

const attendEncore = (etat, { id, activite }) => {
  const ouvertes =
    activite === 'discussion' ? questionsDesLignes(etat) : (etat.kanban?.questions ?? []);
  return ouvertes.some((q) => q.id === id);
};

// Le clic sur la notification ou le toast d'une annonce.
function suivreAnnonce(etat, { question, discussion }) {
  // La discussion a son onglet, sous aucun panneau ; déjà affiché, il ne défile pas.
  if (discussion) {
    fermerPanneau();
    location.hash = `#/discussion/${discussion}`;
    return;
  }
  const panneau = document.querySelector('dialog[open]');
  if (!question || !attendEncore(etat, question)) {
    // Changer d'onglet fermerait le panneau ouvert.
    if (!panneau) location.hash = '#/';
    return;
  }
  // Déjà ouverte, la question garde ce qui y est saisi.
  if (panneau?.dataset.question === question.id) return;
  // Celle de l'atelier est dans son onglet, sous aucun panneau.
  if (question.activite === 'atelier') fermerPanneau();
  ouvrirQuestion(etat, question);
}

// La notification du navigateur ; sans accord, ou quand il ne peut pas la créer, rien.
function notifierLeNavigateur({ titre, texte }, action) {
  if (globalThis.Notification?.permission !== 'granted') return;
  let notification;
  try {
    notification = new Notification(titre, { body: texte, icon: '/notification.png' });
  } catch {
    // Des navigateurs de téléphone la refusent ici.
    return;
  }
  notification.onclick = () => {
    notification.close();
    window.focus();
    action();
  };
  return () => notification.close();
}

// De quoi fermer l'annonce de chaque question, notification ou toast.
const fermeturesDesQuestions = new Map();
let vu = {};
export function notifier(etat, affichee) {
  const sousLesYeux = document.hidden ? null : affichee;
  const annonces = aAnnoncer(vu, etat, viseIci, sousLesYeux);
  const { projet, kanban, traitement, historique, discussions } = etat;
  const lu = { projet, kanban, traitement, historique, discussions };
  lu.ouvertes = ouvertesDesFils(etat.fils);
  // Un seul son, quoi qu'il arrive avec.
  const aSonner = annonces.length > 0 || questionSousLesYeux(vu, lu, sousLesYeux);
  vu = lu;
  for (const [question, fermer] of fermeturesDesQuestions) {
    if (attendEncore(etat, question)) continue;
    fermer();
    fermeturesDesQuestions.delete(question);
  }
  if (aSonner) jouer();
  for (const a of annonces) {
    const action = () => suivreAnnonce(etat, a);
    const fermer = notifierLeNavigateur(a, action) ?? toast({ ...a, action });
    if (a.question) fermeturesDesQuestions.set(a.question, fermer);
  }
}

function auPremierBouton(evenement) {
  if (!evenement.target.closest('button')) return;
  document.removeEventListener('click', auPremierBouton, true);
  if (globalThis.Notification?.permission !== 'default') return;
  try {
    if (localStorage.getItem(DEMANDE)) return;
    localStorage.setItem(DEMANDE, 'oui');
  } catch {
    // Stockage refusé : une demande par chargement de la page.
  }
  Notification.requestPermission();
}

export const demanderAccord = () => document.addEventListener('click', auPremierBouton, true);
