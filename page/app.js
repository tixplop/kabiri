// La page : en-tête et onglets, avis, vue de l'adresse, redessinés à chaque lecture.
import { avis, bouton, entete, h } from './composants.js';
import { suivre } from './donnees.js';
import { vueEnCours } from './vues/en-cours.js';
import { enGlisse, outilsKanban, vueKanban } from './vues/kanban.js';
import { fermerPanneau } from './vues/ticket.js';

// Une vue rend ses blocs ; les onglets sans vue n'en ont pas encore.
const VUES = {
  atelier: () => [],
  kanban: vueKanban,
  revues: () => [],
  statistiques: () => [],
  versions: () => [],
  'en-cours': vueEnCours,
};
const ETROITES = ['atelier', 'versions'];

const main = document.querySelector('main');
const contenu = h('div', { class: 'contenu' });
let tete;
let etat;

const onglet = () => {
  // `#/revues/<fichier>` est dans l'onglet Revues.
  const [nom] = location.hash.slice(2).split('/');
  return Object.hasOwn(VUES, nom) ? nom : 'kanban';
};
const adresse = (nom) => (nom === 'kanban' ? '#/' : `#/${nom}`);

function retenirTheme(theme) {
  try {
    localStorage.setItem('theme', theme);
  } catch {
    // Stockage refusé : le choix vaut jusqu'au rechargement.
  }
}

// Kabiri arrêté, l'action reste visible et désactivée.
function modifiante(texte) {
  const element = bouton(texte, { principal: true });
  element.disabled = etat.arrete;
  return element;
}

const DE = { atelier: "L'atelier", construction: 'La construction' };
function avisQuestion(question) {
  const { entree, outil } = question;
  const demande = outil === 'AskUserQuestion';
  const de = question.ticket ? `#${question.ticket}` : DE[question.activite];
  const texte = demande
    ? entree.questions.map((q) => q.question).join(' · ')
    : [outil, entree.description].filter(Boolean).join('\u00a0: ');
  const action = modifiante('Répondre');
  action.dataset.cle = `question-${question.id}`;
  return avis({
    debut: `${de} ${demande ? 'te pose une question.' : 'demande une autorisation.'}`,
    texte,
    action,
  });
}

function lesAvis() {
  const arret = etat.arrete
    ? avis({
        debut: 'Kabiri est arrêté.',
        texte: [
          "Dernier état connu, rien n'est modifiable. Relance ",
          h('code', null, 'kabiri'),
          ' dans le dossier du projet\u00a0: la page repartira seule.',
        ],
      })
    : null;
  return [arret, ...(etat.kanban?.questions ?? []).map(avisQuestion)].filter(Boolean);
}

// Remplace les seuls blocs qui changent : les autres gardent leur focus et leur sélection.
function poser(blocs) {
  const focus = document.activeElement?.dataset.cle;
  // Les colonnes défilent dans leur zone : un bloc remplacé garde sa place.
  const defilement = contenu.querySelector('.tableau-k')?.scrollLeft;
  blocs.forEach((bloc, i) => {
    const ancien = contenu.children[i];
    if (!ancien) contenu.append(bloc);
    else if (!ancien.isEqualNode(bloc)) ancien.replaceWith(bloc);
  });
  while (contenu.children.length > blocs.length) contenu.lastElementChild.remove();
  const zone = contenu.querySelector('.tableau-k');
  if (zone && defilement) zone.scrollLeft = defilement;
  if (focus) {
    contenu.querySelector(`[data-cle="${CSS.escape(focus)}"]`)?.focus({ preventScroll: true });
  }
}

function dessiner() {
  // Redessiner pendant un glisser-déposer retirerait la carte glissée.
  if (!etat || enGlisse()) return;
  const { nom, produit } = etat.projet;
  // Adresse nue : l'atelier tant qu'il n'y a pas de produit.
  if (!location.hash) history.replaceState(null, '', adresse(produit ? 'kanban' : 'atelier'));
  const actif = onglet();
  if (!tete) {
    tete = entete(nom, actif, { surTheme: retenirTheme });
    main.append(tete, contenu);
  }
  for (const lien of tete.querySelectorAll('nav a')) {
    if (lien.getAttribute('href') === adresse(actif)) lien.setAttribute('aria-current', 'page');
    else lien.removeAttribute('aria-current');
  }
  main.classList.toggle('large', !ETROITES.includes(actif));
  // Les styles de la commande en cours partent de `#direct`.
  contenu.id = actif === 'en-cours' ? 'direct' : '';
  document.title = `${etat.kanban?.questions?.length ? '⏸ ' : ''}${nom}`;
  const outils = actif === 'kanban' ? outilsKanban(etat) : null;
  poser([outils, ...lesAvis(), ...VUES[actif](etat, dessiner)].filter(Boolean));
}

addEventListener('hashchange', () => {
  fermerPanneau();
  dessiner();
});
suivre((recu) => {
  etat = recu;
  dessiner();
});
