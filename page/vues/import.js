// V-002 — import d'un projet simple-factory : ce qui a été trouvé, « Importer » ou « Pas
// maintenant ».
import { bouton, chargement, chiffres, h } from '../composants.js';
import { agir } from '../donnees.js';

// Au-delà, la page dit que la copie dure.
const LONGUE = 30_000;

let copie = false;
let longue = false;
let echec = '';

async function importer(redessiner) {
  copie = true;
  echec = '';
  redessiner();
  // À la fin, le Kanban, quelle que soit l'adresse d'où la page a été ouverte.
  history.replaceState(null, '', '#/');
  const patience = setTimeout(() => {
    longue = true;
    redessiner();
  }, LONGUE);
  try {
    // Sans limite de temps : une copie longue n'est pas un échec.
    await agir({ action: 'importer' }, { delai: null });
  } catch (erreur) {
    // Sans réponse, rien ne dit ce qui a été gardé.
    echec = erreur.sansReponse
      ? erreur.message
      : `L'import n'a pas abouti\u00a0: ${erreur.message.replace(/\.$/, '')}. Rien n'a été gardé.`;
  }
  clearTimeout(patience);
  copie = false;
  longue = false;
  redessiner();
}

async function remettre(redessiner) {
  echec = '';
  try {
    await agir({ action: 'plus-tard' });
  } catch (erreur) {
    echec = erreur.message;
    redessiner();
  }
}

const carte = (...enfants) => [
  h('div', { class: 'etroit' }, h('section', { class: 'carte dense' }, enfants)),
];

const aMettreDeCote = ({ dossiers, vers }) =>
  h(
    'p',
    null,
    'Ce que contient déjà ',
    dossiers.flatMap((nom, i) => [i ? ', ' : '', h('code', null, `.kabiri/${nom}/`)]),
    ' sera mis de côté dans ',
    h('code', null, `${vers}/`),
    ", rien n'est effacé.",
  );

export function vueImport(propose, redessiner) {
  const { remis, version, exigences, tickets, rapports, de_cote: deCote } = propose;
  if (remis) {
    return carte(
      h('h2', null, 'Import remis à plus tard'),
      h(
        'p',
        null,
        "Rien n'a été copié. Relance ",
        h('code', null, 'kabiri'),
        ' dans ce dossier pour retrouver cette proposition.',
      ),
    );
  }
  const oui = bouton('Importer', { principal: true, action: () => importer(redessiner) });
  const non = bouton('Pas maintenant', { action: () => remettre(redessiner) });
  oui.dataset.cle = 'importer';
  non.dataset.cle = 'plus-tard';
  if (copie) {
    chargement(oui, 'Import en cours…');
    non.disabled = true;
  }
  return carte(
    h('h2', null, 'Importer ce projet de simple-factory\u00a0?'),
    h(
      'p',
      { class: 'doux' },
      'Kabiri a trouvé sa mémoire dans ',
      h('code', null, '../project/'),
      '.',
    ),
    chiffres([
      ['Dernière version', version ?? 'aucune'],
      ['Exigences', exigences],
      ['Tickets', tickets],
      ['Rapports', rapports],
    ]),
    h(
      'p',
      null,
      'Tout sera copié dans ',
      h('code', null, '.kabiri/'),
      ". Ton code et l'ancien dossier ne changent pas.",
    ),
    h(
      'p',
      null,
      'Les tickets «\u00a0Prêt\u00a0», «\u00a0Analyse\u00a0» et «\u00a0Développement\u00a0» reviendront dans «\u00a0À trier\u00a0»\u00a0: rien ne démarre sans toi.',
    ),
    deCote ? aMettreDeCote(deCote) : null,
    longue
      ? h(
          'p',
          { class: 'doux', role: 'status' },
          'La copie dure plus que prévu. La page se mettra à jour toute seule.',
        )
      : null,
    echec ? h('p', { class: 'erreur', role: 'alert' }, echec) : null,
    h('div', { class: 'actions' }, oui, non),
  );
}
