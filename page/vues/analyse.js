// V-017 — l'analyse : la carte de l'analyse en cours, puis les autres tickets de la colonne
// « Analyse » (REQ-081).
import { h, jeton, pastille } from '../composants.js';
import { duree } from '../format.js';
import { carteTicket } from './kanban.js';
import { questionsDe } from './question.js';
import { colonneDe, nomTicket } from './ticket.js';

const AUCUNE_EN_COURS =
  "Aucune analyse en cours. La prochaine s'affichera ici, avec son journal.";
const COLONNE_VIDE =
  "Aucune analyse pour l'instant. Elle apparaîtra ici dès que Kabiri analysera une demande mise dans «\u00a0Prêt\u00a0».";

function carteAnalyse(etat, t) {
  const { debut } = t.analyse;
  return h(
    'section',
    { class: 'carte analyse-en-cours' },
    h('h2', null, `${nomTicket(t)} `, h('small', null, `#${t.id}`)),
    h(
      'div',
      { class: 'rang' },
      pastille('Analyse en cours', { variante: 'information' }),
      debut
        ? h('span', { class: 'doux petit' }, `depuis ${duree(Date.now() - Date.parse(debut))}`)
        : null,
      questionsDe(etat, t).length ? jeton('Attend ta réponse') : null,
    ),
  );
}

export function vueAnalyse(etat, redessiner) {
  const tickets = colonneDe(etat, 'analyse');
  const enCours = tickets.find((t) => t.analyse.etat === 'en-cours');
  const autres = tickets.filter((t) => t !== enCours);
  const titre = enCours
    ? 'Les autres tickets de «\u00a0Analyse\u00a0»'
    : 'Les tickets de «\u00a0Analyse\u00a0»';
  return [
    enCours
      ? carteAnalyse(etat, enCours)
      : h('p', { class: 'carte doux' }, tickets.length ? AUCUNE_EN_COURS : COLONNE_VIDE),
    autres.length
      ? h(
          'section',
          { 'aria-label': titre },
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
