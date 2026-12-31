// La page : en-tête et onglets, avis, vue de l'adresse, redessinés à chaque lecture.
import { lesAvis } from './avis.js';
import { budget, cacherBulle, entete, h, reecrireLesCouts } from './composants.js';
import { discussionDeLAdresse, suivre } from './donnees.js';
import { demanderAccord, notifier } from './notifications.js';
import { vueAnalyse } from './vues/analyse.js';
import { vueAtelier } from './vues/atelier.js';
import { vueConfiguration } from './vues/configuration.js';
import { suivreDiscussion, vueDiscussion } from './vues/discussion.js';
import { quitterEnCours, vueEnCours } from './vues/en-cours.js';
import { ouvrirGuide } from './vues/guide.js';
import { vueImport } from './vues/import.js';
import { enGlisse, outilsKanban, vueKanban } from './vues/kanban.js';
import { suivreQuestion } from './vues/question.js';
import { vueRevues } from './vues/revues.js';
import { vueDetail, vueStatistiques } from './vues/statistiques.js';
import { vueTests } from './vues/tests.js';
import { fermerPanneau } from './vues/ticket.js';
import { vueVersions } from './vues/versions.js';

// Une vue rend ses blocs ; les onglets sans vue n'en ont pas encore. `d` : le détail d'une
// demande, dans l'onglet Statistiques.
const VUES = {
  atelier: vueAtelier,
  discussion: vueDiscussion,
  kanban: vueKanban,
  revues: vueRevues,
  statistiques: vueStatistiques,
  d: vueDetail,
  versions: vueVersions,
  analyse: vueAnalyse,
  'en-cours': vueEnCours,
  tests: vueTests,
  configuration: vueConfiguration,
};
const ETROITES = ['versions', 'd'];

const main = document.querySelector('main');
const contenu = h('div', { class: 'contenu' });
let tete;
let restant;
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

// Remplace les seuls blocs qui changent : les autres gardent leur focus et leur sélection.
function poser(blocs) {
  const focus = document.activeElement?.dataset.cle;
  // Les colonnes défilent de côté dans leur zone, et chacune de haut en bas dans sa liste : un bloc
  // remplacé garde sa place.
  const defilement = contenu.querySelector('.tableau-k')?.scrollLeft;
  const hauts = [...contenu.querySelectorAll('.col-k')].map((c) => [
    c.dataset.col,
    c.querySelector('.liste').scrollTop,
  ]);
  // Un bloc qu'une vue garde d'une lecture à l'autre n'est pas déplacé : il y perdrait le focus.
  const gardes = new Set(blocs);
  blocs.forEach((bloc, i) => {
    if (bloc.parentNode === contenu) {
      while (contenu.children[i] !== bloc && !gardes.has(contenu.children[i])) {
        contenu.children[i].remove();
      }
    }
    const ancien = contenu.children[i];
    if (!ancien) contenu.append(bloc);
    else if (gardes.has(ancien)) {
      if (ancien !== bloc) ancien.before(bloc);
    } else if (!ancien.isEqualNode(bloc)) ancien.replaceWith(bloc);
  });
  while (contenu.children.length > blocs.length) contenu.lastElementChild.remove();
  const zone = contenu.querySelector('.tableau-k');
  if (zone && defilement) zone.scrollLeft = defilement;
  for (const [col, haut] of hauts) {
    const liste = contenu.querySelector(`.col-k[data-col="${col}"] .liste`);
    if (liste) liste.scrollTop = haut;
  }
  if (focus) {
    contenu.querySelector(`[data-cle="${CSS.escape(focus)}"]`)?.focus({ preventScroll: true });
  }
}

// L'en-tête, refait quand ses onglets apparaissent ; une proposition d'import n'en a pas.
function entetePour(nom, actif, onglets) {
  if (tete && Boolean(tete.querySelector('nav')) === onglets) return;
  const neuve = entete(nom, actif, { surTheme: retenirTheme, surAide: ouvrirGuide, onglets });
  if (tete) tete.replaceWith(neuve);
  else main.append(neuve, contenu);
  tete = neuve;
}

// Le budget, entre l'en-tête et le contenu ; remplacé seulement s'il change.
function poserBudget(lu) {
  const neuf = budget(lu);
  if (!restant?.isConnected) contenu.before(neuf);
  else if (!restant.isEqualNode(neuf)) restant.replaceWith(neuf);
  else return;
  restant = neuf;
}

function dessiner() {
  // Redessiner pendant un glisser-déposer retirerait la carte glissée.
  if (!etat || enGlisse()) return;
  const { nom, produit, import: propose } = etat.projet;
  if (propose) {
    entetePour(nom, null, false);
    restant?.remove();
    main.classList.add('large');
    contenu.id = '';
    document.title = nom;
    poser(vueImport(propose, dessiner));
    return;
  }
  // Adresse nue : l'atelier tant qu'il n'y a pas de produit.
  if (!location.hash) history.replaceState(null, '', adresse(produit ? 'kanban' : 'atelier'));
  const [vue, reste] = route();
  const actif = vue === 'd' ? 'statistiques' : vue;
  if (vue !== 'en-cours') quitterEnCours();
  entetePour(nom, actif, true);
  poserBudget(etat.budget);
  for (const lien of tete.querySelectorAll('nav a')) {
    if (lien.getAttribute('href') === adresse(actif)) lien.setAttribute('aria-current', 'page');
    else lien.removeAttribute('aria-current');
  }
  main.classList.toggle('large', !ETROITES.includes(vue));
  // Les styles de la commande en cours et de la durée des tests partent de `#direct`.
  contenu.id = actif === 'en-cours' || actif === 'tests' ? 'direct' : '';
  document.title = `${etat.kanban?.questions?.length ? '⏸ ' : ''}${nom}`;
  const outils = actif === 'kanban' ? outilsKanban(etat) : null;
  const lesVues = VUES[vue](etat, dessiner, reste);
  poser([outils, ...lesAvis(etat, actif, dessiner), ...lesVues].filter(Boolean));
  suivreQuestion(etat);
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
demanderAccord();
suivre((recu) => {
  etat = recu;
  notifier(recu, discussionDeLAdresse());
  suivreDiscussion(recu);
  reecrireLesCouts();
  dessiner();
});
