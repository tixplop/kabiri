// Le journal de la session d'un ticket en cours et de ses sous-agents, suivi tant qu'il est
// affiché, sans rien envoyer à la session : sa lecture, et son panneau (V-013).
import { avis, h, journal } from '../composants.js';
import { lireJournal } from '../donnees.js';
import { montrer } from './ticket.js';

// Entre la réponse d'une lecture et la suivante.
const PERIODE = 1000;

const finie = (id) => `La session du ticket #${id} est terminée : son journal ne se lit plus.`;

// `ticketOuvert` : le panneau du ticket, qui reste ouvert si la première lecture échoue.
// `analyse` : le journal de la session d'analyse du ticket, pas celui de son développement.
export async function ouvrirJournal(id, ticketOuvert, analyse) {
  const cible = { ticket: id, ...(analyse && { analyse }) };
  const { element } = ticketOuvert;
  // Un second clic pendant la première lecture.
  if (element.dataset.lecture) return;
  element.dataset.lecture = 'oui';
  ticketOuvert.signaler('');
  try {
    const lecture = await lireJournal(cible);
    // Fermé ou remplacé entre-temps : rien ne s'ouvre.
    if (!element.open || !element.isConnected) return;
    if (lecture) afficher(cible, lecture);
    else ticketOuvert.signaler(finie(id));
  } catch (erreur) {
    ticketOuvert.signaler(erreur.message);
  } finally {
    delete element.dataset.lecture;
  }
}

// Place l'avis de lecture du journal avant l'élément que rend `devant`, ou le retire.
export function avertisseur(devant) {
  let alerte = null;
  return (nouvelle) => {
    alerte?.remove();
    alerte = nouvelle;
    if (alerte) devant().before(alerte);
  };
}

function afficher(cible, premiere) {
  const { ticket: id, analyse } = cible;
  const avertir = avertisseur(() => suivi.element);
  const suivi = suivreJournal(cible, {
    premiere,
    present: () => panneau.element.isConnected,
    avertir,
    surFin: terminer,
  });
  const panneau = montrer({
    titre: analyse ? `Journal de l'analyse #${id}` : `Journal du ticket #${id}`,
    sousTitre: 'Lecture seule : la session continue sans être dérangée.',
    contenu: suivi.element,
    ample: true,
    journal: true,
  });

  function terminer({ vue, journaux, choisi, lu }) {
    const actif = document.activeElement;
    vue.lister(journaux, choisi, { termine: true });
    if (actif?.disabled) panneau.element.querySelector('.tete button').focus();
    panneau.element.querySelector('.tete .doux').textContent = 'Lecture seule.';
    // Rien n'a été lu du journal choisi : il n'y a rien à garder.
    const autres = journaux.length > 1 ? ' Les autres ne se lisent plus.' : '';
    const garde = `Ce journal reste lisible jusqu'à ce que tu fermes ce panneau.${autres}`;
    avertir(avis({ debut: 'La session est terminée.', texte: lu ? garde : '' }));
    if (!lu) vue.zone.replaceChildren(h('p', { class: 'doux' }, finie(id)));
  }

  suivi.lire();
}

// La lecture d'un journal, pour le panneau comme pour une vue : le choix de l'agent, « Voir la
// suite », la relecture chaque seconde tant que `present()` est vrai, et l'avis de panne, placé ou
// retiré par `avertir`. `premiere` : une première lecture déjà faite. `surFin` : la session est
// finie, et reçoit `{ vue, journaux, choisi, lu }`, `lu` disant si le journal choisi est affiché.
// `lire()` lance la lecture, une fois `element` dans la page.
export function suivreJournal(cible, { premiere, present, avertir, surFin }) {
  let journaux = premiere?.journaux ?? [];
  // Le sous-agent choisi ; `null`, la session principale.
  let choisi = null;
  // Compte les choix : une réponse demandée avant le dernier est jetée.
  let choix = 0;
  // Jusqu'où le journal affiché est lu ; `null` tant que rien n'en est affiché.
  let position = null;
  let enLecture = false;
  let minuterie;
  let enPanne = false;
  // Les entrées arrivées depuis qu'on les a vues, et la première d'entre elles.
  let nouvelles = 0;
  let aVoir = null;

  const vue = journal({ surChoix: choisir, surSuite: voirLaSuite });
  const { zone } = vue;
  // La liste n'est pas arrivée : seule la session principale peut être choisie.
  const nom = () => journaux.find((j) => j.id === choisi)?.nom ?? 'Session principale';

  function compter(n) {
    nouvelles = n;
    vue.suite(n);
  }

  function voirLaSuite() {
    zone.scrollTop += aVoir.getBoundingClientRect().top - zone.getBoundingClientRect().top;
    zone.focus({ preventScroll: true });
    compter(0);
  }

  zone.addEventListener('scroll', () => {
    if (nouvelles && zone.scrollHeight - zone.scrollTop - zone.clientHeight <= 1) compter(0);
  });

  function recevoir(lecture) {
    journaux = lecture.journaux;
    vue.lister(journaux, choisi);
    // Rien d'affiché, le fichier qui commence, ou réécrit : le journal s'ouvre sur sa fin.
    if (position === null || (!position && lecture.position) || lecture.position < position) {
      vue.ouvrir(nom(), lecture);
      compter(0);
      zone.scrollTop = zone.scrollHeight;
    } else {
      const ajoutee = vue.ajouter(lecture.entrees);
      if (ajoutee) {
        if (!nouvelles) aVoir = ajoutee;
        compter(nouvelles + lecture.entrees.length);
      }
    }
    position = lecture.position;
  }

  // Une seule lecture à la fois, jusqu'à la fin de la session ou de l'affichage.
  async function lire() {
    clearTimeout(minuterie);
    if (enLecture || !present()) return;
    enLecture = true;
    const demande = choix;
    let lecture;
    let echec = false;
    try {
      lecture = await lireJournal({
        ...cible,
        depuis: position ?? 0,
        ...(choisi && { agent: choisi }),
      });
    } catch {
      echec = true;
    }
    enLecture = false;
    if (!present()) return;
    if (demande !== choix) {
      lire();
      return;
    }
    if (lecture === null) {
      surFin({ vue, journaux, choisi, lu: Boolean(position) });
      return;
    }
    if (!echec) {
      enPanne = false;
      avertir(null);
      recevoir(lecture);
    } else if (!enPanne) {
      enPanne = true;
      avertir(
        avis({ debut: 'Le journal ne se met plus à jour.', texte: 'Kabiri réessaie tout seul.' }),
      );
    }
    minuterie = setTimeout(lire, PERIODE);
  }

  function choisir(agent) {
    if (agent === choisi) return;
    choisi = agent;
    choix += 1;
    position = null;
    compter(0);
    vue.lister(journaux, choisi);
    vue.ouvrir(nom());
    lire();
  }

  if (!premiere) vue.ouvrir(nom());

  return {
    element: vue.element,
    lire() {
      if (!premiere) return lire();
      recevoir(premiere);
      minuterie = setTimeout(lire, PERIODE);
    },
  };
}
