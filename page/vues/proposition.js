// V-016 — La proposition de tickets, entre le fil et la saisie : construite une fois par
// identifiant, ses retouches et ses tickets ouverts restent d'un dessin à l'autre. Créée, la liste
// de ses tickets la remplace. Chaque discussion a son suivi.
import { avis, proposition, ticketsCrees } from '../composants.js';
import { agirSurLaDiscussion } from '../donnees.js';
import { ouvrirTicket, ticketsDe } from './ticket.js';

// Le début d'un refus de Kabiri qui s'affiche en avis.
const AUCUN = 'Aucun ticket créé.';
const AILLEURS = 'Créés depuis une autre page, sans les retouches faites ici.';

// Le suivi d'une discussion. `discussion`, son identifiant ; `posee`, sa proposition :
// `{ id, composant, element, perdues, creee }`, puis `envoi` pendant la création, `parIci` si elle a
// créé les tickets, `perdue` si un envoi est resté sans réponse, et `signature`, celle de leur
// liste. `refus`, celui d'une création : `{ id, avis }`, `id` celui de la proposition refusée.
export const suiviDeProposition = () => ({ discussion: null, posee: null, refus: null });

// Le dernier état reçu et de quoi redessiner, pour les actions.
let etat;
let redessiner;

function oublierLeRefus(suivi) {
  suivi.refus?.avis.remove();
  suivi.refus = null;
}

function retirer(suivi) {
  const { posee, refus } = suivi;
  if (!posee) return;
  // Le refus reste à la place de la proposition refusée, pas d'une qui l'a suivie.
  if (refus && refus.id !== posee.id) oublierLeRefus(suivi);
  posee.element.remove();
  suivi.posee = null;
}

// À chaque lecture, onglet ouvert ou non : des tickets créés ou un fil recommencé pendant qu'on est
// ailleurs comptent. Pendant la création, sa réponse est attendue : elle dit qui a créé.
export function suivreProposition(suivi, recue) {
  const { posee } = suivi;
  if (posee?.envoi) return;
  if (!recue) retirer(suivi);
  else if (recue.id === posee?.id) posee.creee = Boolean(recue.tickets);
}

const avisDe = ({ refus, posee }) => [refus?.avis, posee.perdues].filter(Boolean);

async function creer(suivi, demandes) {
  const envoyee = suivi.posee;
  envoyee.composant.signaler('');
  envoyee.composant.occuper(true);
  envoyee.envoi = true;
  let echec;
  try {
    const { discussion } = suivi;
    const action = { action: 'creer', discussion, proposition: envoyee.id, demandes };
    const { deja } = await agirSurLaDiscussion(action);
    envoyee.parIci = !deja;
  } catch (erreur) {
    echec = erreur.message;
    // Elle a pu créer les tickets sans le savoir : ils ne sont pas dits créés ailleurs.
    if (erreur.sansReponse) envoyee.perdue = true;
  }
  envoyee.envoi = false;
  envoyee.composant.occuper(false);
  if (echec?.startsWith(AUCUN)) {
    oublierLeRefus(suivi);
    const texte = echec.slice(AUCUN.length).trimStart();
    suivi.refus = {
      id: envoyee.id,
      avis: avis({ debut: AUCUN, texte, echec: true }),
    };
    envoyee.composant.avertir(...avisDe(suivi));
  } else if (echec) envoyee.composant.signaler(echec);
  redessiner();
  if (!echec) suivi.posee?.element.querySelector('h2').focus();
}

function remplacer(suivi, recue, saisie) {
  const ancienne = suivi.posee;
  const composant = proposition({
    demandes: recue.demandes,
    texteMax: recue.texte_max,
    creer: (demandes) => creer(suivi, demandes),
  });
  let perdues = null;
  if (ancienne && !ancienne.creee && ancienne.composant.retouchee()) {
    perdues = avis({
      debut: 'Nouvelle proposition.',
      texte: 'Elle remplace la précédente. Tes retouches sont perdues.',
    });
  }
  const yEtait = ancienne?.element.contains(document.activeElement);
  retirer(suivi);
  suivi.posee = {
    id: recue.id,
    composant,
    element: composant.element,
    perdues,
    creee: Boolean(recue.tickets),
  };
  composant.avertir(...avisDe(suivi));
  saisie.before(composant.element);
  if (yEtait) composant.element.querySelector('h2').focus({ preventScroll: true });
}

// La liste des tickets créés à la place de la proposition, refaite seulement si elle change.
function montrerLesTickets(posee, crees) {
  const { kanban } = etat;
  const tickets = crees.map(({ id, titre }) => {
    const present = ticketsDe(etat).some((t) => t.id === id);
    // Sans kanban, ou avec celui lu avant leur création, on ne sait pas s'il est supprimé.
    const inactif = !present && !(id < kanban?.suivant);
    return {
      id,
      titre,
      inactif,
      ouvrir: present ? () => ouvrirTicket(etat, id) : undefined,
    };
  });
  const ailleurs = !posee.parIci && !posee.perdue && posee.composant.retouchee();
  const precision = ailleurs ? AILLEURS : null;
  const signature = JSON.stringify([precision, tickets.map((t) => [Boolean(t.ouvrir), t.inactif])]);
  if (signature === posee.signature) return;
  posee.signature = signature;
  const liste = ticketsCrees({ tickets, precision });
  const actif = document.activeElement;
  const cle = posee.element.contains(actif) ? actif.dataset.cle : undefined;
  posee.element.replaceWith(liste);
  posee.element = liste;
  if (!cle) return;
  // Son ticket supprimé, le bouton n'est plus là : le focus va au titre.
  const retour = liste.querySelector(`[data-cle="${CSS.escape(cle)}"]`);
  (retour ?? liste.querySelector('h2')).focus({ preventScroll: true });
}

// Met la proposition du fil avant `saisie`, ou retire celle qui n'est plus là.
export function poserProposition(suivi, recu, fil, saisie, dessiner) {
  etat = recu;
  redessiner = dessiner;
  suivi.discussion = fil.id;
  if (suivi.posee?.envoi) return;
  const recue = fil.proposition;
  if (!recue) {
    retirer(suivi);
    const { refus } = suivi;
    if (refus && refus.avis.parentNode !== saisie.parentNode) saisie.before(refus.avis);
    return;
  }
  if (recue.id !== suivi.posee?.id) remplacer(suivi, recue, saisie);
  suivreProposition(suivi, recue);
  const { posee } = suivi;
  if (posee.creee) {
    oublierLeRefus(suivi);
    montrerLesTickets(posee, recue.tickets);
  } else posee.composant.arreter(etat.arrete);
}

// À appeler avant de changer le fil : rend de quoi remettre à sa place à l'écran ce qui a le focus
// dans la proposition.
export function retenirLaPlace({ posee }) {
  const actif = document.activeElement;
  if (!posee?.element.contains(actif)) return () => {};
  const haut = actif.getBoundingClientRect().top;
  return () => {
    if (actif.isConnected) scrollBy(0, actif.getBoundingClientRect().top - haut);
  };
}
