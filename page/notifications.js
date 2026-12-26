// Ce qui est arrivé d'une lecture à l'autre : un son, puis par annonce une notification du
// navigateur, ou un toast dans la page sans accord ; l'accord est demandé au premier clic sur un
// bouton.
import { annonce, constatPause } from './avis.js';
import { demandesFaites } from './commandes.js';
import { viseIci } from './donnees.js';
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
    // Le retour d'un échec : la pause l'annonce.
    const echec = colonne === 'à-trier' && t.bloque && t.bloque !== ancien.bloque;
    if (echec && !reportee(t)) return [];
    return [{ titre: `#${t.id} ${COLONNES[colonne]}`, texte: nomTicket(t) }];
  });
}

// Les annonces de `avant` à `apres` : `{ titre, texte, attend, question }`, les trois dernières
// au plus, dans l'ordre tickets, pause, questions. `tu` : les tickets qu'une action d'ici vise.
// Ce qui n'a pas encore été lu n'annonce rien, un import non plus.
export function aAnnoncer(avant, apres, tu = () => false) {
  if (avant.projet?.import || apres.projet?.import) return [];
  const annonces = colonnesChangees(avant, apres, tu);
  const pause = apres.traitement?.pause;
  const nouvelle = JSON.stringify(pause) !== JSON.stringify(avant.traitement?.pause);
  // L'arrêt demandé ici n'apprend rien à cette page.
  const demandeeIci = pause?.genre === 'demande' && tu(pause.ticket);
  if (avant.traitement !== undefined && pause && nouvelle && !demandeeIci) {
    annonces.push({ titre: 'En pause', texte: constatPause(pause), attend: true });
  }
  if (avant.kanban !== undefined) {
    const connues = new Set(avant.kanban?.questions?.map((q) => q.id));
    for (const question of apres.kanban?.questions ?? []) {
      if (connues.has(question.id)) continue;
      annonces.push({ titre: annonce(question), texte: texteDe(question), attend: true, question });
    }
  }
  return annonces.slice(-3);
}

const attendEncore = (etat, { id }) => Boolean(etat.kanban?.questions?.some((q) => q.id === id));

// Le clic sur la notification ou le toast d'une annonce.
function suivreAnnonce(etat, question) {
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
export function notifier(etat) {
  const annonces = aAnnoncer(vu, etat, viseIci);
  const { projet, kanban, traitement, historique } = etat;
  vu = { projet, kanban, traitement, historique };
  for (const [question, fermer] of fermeturesDesQuestions) {
    if (attendEncore(etat, question)) continue;
    fermer();
    fermeturesDesQuestions.delete(question);
  }
  if (!annonces.length) return;
  jouer();
  for (const a of annonces) {
    const action = () => suivreAnnonce(etat, a.question);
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
