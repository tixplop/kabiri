// V-017 — l'analyse : la carte de l'analyse en cours, avec son journal en direct, puis les autres
// tickets de la colonne « Analyse » (REQ-081).
import { avis, h, jeton, pastille } from '../composants.js';
import { duree } from '../format.js';
import { avertisseur, suivreJournal } from './journal.js';
import { carteTicket } from './kanban.js';
import { questionsDe } from './question.js';
import {
  analyseEnCours,
  arretDe,
  colonneDe,
  envoyerDepuis,
  nomTicket,
  reponsesDe,
} from './ticket.js';

const AUCUNE_EN_COURS =
  "Aucune analyse en cours. La prochaine s'affichera ici, avec son journal.";
const COLONNE_VIDE =
  "Aucune analyse pour l'instant. Elle apparaîtra ici dès que Kabiri analysera une demande mise dans «\u00a0Prêt\u00a0».";

// La carte affichée : le même nœud d'une lecture à l'autre, qui garde le journal et le focus.
let carte = null;
// Le refus du dernier arrêt, gardé jusqu'au clic suivant ou à la sortie de l'onglet.
let refus = null;
// Le dernier élément de l'onglet qui a eu le focus.
let dernier = null;
const retenir = {
  focusin: (e) => {
    dernier = e.target;
  },
};

// Après le dessin : quand l'élément qui avait le focus n'est plus là, il va au titre de la carte,
// ou au texte qui la remplace.
function reprendreLeFocus() {
  const actif = document.activeElement;
  if (actif && actif !== document.body) {
    // Parti ailleurs que dans l'onglet et ses panneaux : rien à reprendre.
    if (!actif.closest('.contenu, dialog')) dernier = null;
  } else if (dernier && !dernier.isConnected) {
    document.querySelector('.contenu [data-repli]')?.focus({ preventScroll: true });
  }
}

function oublierLeRefus() {
  refus?.element.remove();
  refus = null;
}

function nouvelleCarte(cle, t, redessiner) {
  const titre = h('h2', { tabindex: '-1', 'data-repli': '' });
  const rang = h('div', { class: 'rang' });
  const barre = h('div', { class: 'actions' });
  const suivi = suivreJournal(
    { ticket: t.id, analyse: true },
    {
      present: () => element.isConnected,
      avertir: avertisseur(() => suivi.element),
      // La session finit un instant avant que le ticket change d'état : le journal reste tel quel.
      surFin: () => {},
    },
  );
  const element = h(
    'section',
    { class: 'carte analyse-en-cours', 'data-analyse': cle, on: retenir },
    titre,
    rang,
    barre,
    h('div', { class: 'journal page' }, suivi.element),
  );
  // La carte n'est pas encore dans la page.
  queueMicrotask(() => suivi.lire());
  const envoyerArret = envoyerDepuis(() => ({
    element: barre,
    signaler: (message) => {
      // Arrivé une fois l'onglet quitté, le refus n'est plus dit.
      if (!message || location.hash !== '#/analyse') return;
      refus = { element: avis({ texte: message, echec: true }), pose: false };
      redessiner();
    },
  }));
  return { cle, element, titre, rang, barre, envoyerArret };
}

// Les boutons restent les mêmes nœuds tant que leur question attend : ils gardent leur focus.
function majBoutons(etat, t, { barre, envoyerArret }) {
  // Pendant un envoi, ils restent tels quels.
  if (barre.querySelector('[aria-busy]')) return;
  const arret = arretDe(etat, t, envoyerArret, '');
  arret.dataset.cle = 'arreter-l-analyse';
  arret.addEventListener('click', oublierLeRefus);
  const anciens = new Map([...barre.children].map((b) => [b.dataset.cle, b]));
  const boutons = [...reponsesDe(etat, t), arret].map((neuf) => {
    const ancien = anciens.get(neuf.dataset.cle);
    if (!ancien) return neuf;
    ancien.disabled = neuf.disabled;
    ancien.className = neuf.className;
    return ancien;
  });
  for (const b of [...barre.children]) if (!boutons.includes(b)) b.remove();
  boutons.forEach((b, i) => {
    if (barre.children[i] !== b) barre.insertBefore(b, barre.children[i] ?? null);
  });
}

function carteAnalyse(etat, t, redessiner) {
  const { debut } = t.analyse;
  const cle = `${t.id} ${debut ?? ''}`;
  // Une autre analyse, ou un retour dans l'onglet : une carte neuve.
  if (carte?.cle !== cle || !carte.element.isConnected) {
    carte = nouvelleCarte(cle, t, redessiner);
  }
  carte.titre.replaceChildren(`${nomTicket(t)} `, h('small', null, `#${t.id}`));
  carte.rang.replaceChildren(
    ...[
      pastille('Analyse en cours', { variante: 'information' }),
      debut
        ? h('span', { class: 'doux petit' }, `depuis ${duree(Date.now() - Date.parse(debut))}`)
        : null,
      questionsDe(etat, t).length ? jeton('Attend ta réponse') : null,
    ].filter(Boolean),
  );
  majBoutons(etat, t, carte);
  return carte.element;
}

export function vueAnalyse(etat, redessiner) {
  const tickets = colonneDe(etat, 'analyse');
  const enCours = analyseEnCours(etat);
  const autres = tickets.filter((t) => t !== enCours);
  const titre = enCours
    ? 'Les autres tickets de «\u00a0Analyse\u00a0»'
    : 'Les tickets de «\u00a0Analyse\u00a0»';
  if (refus?.pose && !refus.element.isConnected) refus = null;
  if (refus) refus.pose = true;
  queueMicrotask(reprendreLeFocus);
  return [
    refus?.element,
    enCours
      ? carteAnalyse(etat, enCours, redessiner)
      : h(
          'p',
          {
            class: 'carte doux',
            tabindex: '-1',
            'data-cle': 'analyse-texte',
            'data-repli': '',
            on: retenir,
          },
          tickets.length ? AUCUNE_EN_COURS : COLONNE_VIDE,
        ),
    autres.length
      ? h(
          'section',
          { 'aria-label': titre, on: retenir },
          h('h2', null, titre),
          h(
            'div',
            { class: 'grille-t' },
            autres.map((t) => carteTicket(etat, t, redessiner)),
          ),
        )
      : null,
  ].filter(Boolean);
}
