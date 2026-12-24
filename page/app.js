// La page : en-tête et onglets, avis, vue de l'adresse, redessinés à chaque lecture.
import { avis, bouton, cacherBulle, entete, h } from './composants.js';
import { suivre } from './donnees.js';
import { vueEnCours } from './vues/en-cours.js';
import { enGlisse, outilsKanban, vueKanban } from './vues/kanban.js';
import { vueRevues } from './vues/revues.js';
import { vueDetail, vueStatistiques } from './vues/statistiques.js';
import { fermerPanneau } from './vues/ticket.js';
import { vueVersions } from './vues/versions.js';

// Une vue rend ses blocs ; les onglets sans vue n'en ont pas encore. `d` : le détail d'une
// demande, dans l'onglet Statistiques.
const VUES = {
  atelier: () => [],
  kanban: vueKanban,
  revues: vueRevues,
  statistiques: vueStatistiques,
  d: vueDetail,
  versions: vueVersions,
  'en-cours': vueEnCours,
};
const ETROITES = ['atelier', 'versions', 'd'];

const main = document.querySelector('main');
const contenu = h('div', { class: 'contenu' });
let tete;
let etat;
// L'adresse de la vue dessinée.
let affichee = '';

// La vue de l'adresse et ce qui la précise : `#/revues/<fichier>` est la vue `revues`.
const route = () => {
  const [nom, ...reste] = location.hash.slice(2).split('/');
  return Object.hasOwn(VUES, nom) ? [nom, reste] : ['kanban', []];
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
  const [vue, reste] = route();
  const actif = vue === 'd' ? 'statistiques' : vue;
  if (!tete) {
    tete = entete(nom, actif, { surTheme: retenirTheme });
    main.append(tete, contenu);
  }
  for (const lien of tete.querySelectorAll('nav a')) {
    if (lien.getAttribute('href') === adresse(actif)) lien.setAttribute('aria-current', 'page');
    else lien.removeAttribute('aria-current');
  }
  main.classList.toggle('large', !ETROITES.includes(vue));
  // Les styles de la commande en cours partent de `#direct`.
  contenu.id = actif === 'en-cours' ? 'direct' : '';
  document.title = `${etat.kanban?.questions?.length ? '⏸ ' : ''}${nom}`;
  const outils = actif === 'kanban' ? outilsKanban(etat) : null;
  poser([outils, ...lesAvis(), ...VUES[vue](etat, dessiner, reste)].filter(Boolean));
  affichee = location.hash;
}

// Une autre adresse s'ouvre en haut ; la liste des statistiques retrouve sa place au retour.
const LISTE = '#/statistiques';
let hauteur = 0;
history.scrollRestoration = 'manual';
addEventListener(
  'scroll',
  () => {
    // Entre le changement d'adresse et le dessin, la page montre encore l'autre vue.
    if (location.hash === LISTE && affichee === LISTE) hauteur = scrollY;
  },
  { passive: true },
);
addEventListener('hashchange', () => {
  fermerPanneau();
  cacherBulle();
  dessiner();
  scrollTo(0, location.hash === LISTE ? hauteur : 0);
});
// Les graphiques prennent la largeur de la fenêtre.
addEventListener('resize', dessiner);
suivre((recu) => {
  etat = recu;
  dessiner();
});
