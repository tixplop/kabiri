// Les notifications du navigateur : ce qui est arrivé d'une lecture à l'autre, annoncé quand la
// page est en arrière-plan, et l'accord demandé au premier clic sur un bouton.
import { annonce, constatPause } from './avis.js';
import { DEMANDER, ouvrirQuestion, resume } from './vues/question.js';
import { nomTicket, ticketsDe } from './vues/ticket.js';

// Retenu par le navigateur une fois l'accord demandé.
const DEMANDE = 'accord-notifications';

const sujet = (question) =>
  question.outil === DEMANDER
    ? question.entree.questions.map((q) => q.header || q.question).join(' · ')
    : resume(question);

// Les notifications de `avant` à `apres` : `{ titre, texte, question }`. Ce qui n'a pas encore
// été lu n'annonce rien.
export function aAnnoncer(avant, apres) {
  const annonces = [];
  if (avant.kanban !== undefined) {
    const connues = new Set(avant.kanban?.questions?.map((q) => q.id));
    for (const question of apres.kanban?.questions ?? []) {
      if (connues.has(question.id)) continue;
      annonces.push({ titre: annonce(question), texte: sujet(question), question });
    }
    const statuts = new Map(ticketsDe(avant).map((t) => [t.id, t.statut]));
    for (const t of ticketsDe(apres)) {
      if (t.statut === 'fait' && statuts.has(t.id) && statuts.get(t.id) !== 'fait') {
        annonces.push({ titre: `#${t.id} est fait`, texte: nomTicket(t) });
      }
    }
  }
  const pause = apres.traitement?.pause;
  const nouvelle = JSON.stringify(pause) !== JSON.stringify(avant.traitement?.pause);
  if (avant.traitement !== undefined && pause && nouvelle) {
    annonces.push({ titre: 'En pause', texte: constatPause(pause) });
  }
  return annonces;
}

function montrer(etat, { titre, texte, question }) {
  let notification;
  try {
    notification = new Notification(titre, { body: texte });
  } catch {
    // Des navigateurs de téléphone la refusent ici : la page dit tout.
    return;
  }
  notification.onclick = () => {
    notification.close();
    window.focus();
    if (!question) location.hash = '#/';
    // Déjà ouverte, la question garde ce qui y est saisi.
    else if (document.querySelector('dialog[open]')?.dataset.question !== question.id) {
      ouvrirQuestion(etat, question);
    }
  };
}

let vu = {};
export function notifier(etat) {
  const annonces = aAnnoncer(vu, etat);
  vu = { kanban: etat.kanban, traitement: etat.traitement };
  if (globalThis.Notification?.permission !== 'granted') return;
  if (!document.hidden && document.hasFocus()) return;
  for (const a of annonces) montrer(etat, a);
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
