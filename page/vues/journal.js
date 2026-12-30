// V-013 — le journal de la session d'un ticket en cours et de ses sous-agents, suivi pendant que
// le panneau est ouvert, sans rien envoyer à la session.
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

function afficher(cible, premiere) {
  const { ticket: id, analyse } = cible;
  let journaux = premiere.journaux;
  // Le sous-agent choisi ; `null`, la session principale.
  let choisi = null;
  // Compte les choix : une réponse demandée avant le dernier est jetée.
  let choix = 0;
  // Jusqu'où le journal affiché est lu ; `null` tant que rien n'en est affiché.
  let position = null;
  let enLecture = false;
  let minuterie;
  let alerte = null;
  // Les entrées arrivées depuis qu'on les a vues, et la première d'entre elles.
  let nouvelles = 0;
  let aVoir = null;

  const vue = journal({ surChoix: choisir, surSuite: voirLaSuite });
  const { zone } = vue;
  const panneau = montrer({
    titre: analyse ? `Journal de l'analyse #${id}` : `Journal du ticket #${id}`,
    sousTitre: 'Lecture seule : la session continue sans être dérangée.',
    contenu: vue.element,
    ample: true,
    journal: true,
  });
  const nom = () => journaux.find((j) => j.id === choisi).nom;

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

  function avertir(nouvelle) {
    alerte?.remove();
    alerte = nouvelle;
    if (alerte) vue.element.before(alerte);
  }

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

  function terminer() {
    const actif = document.activeElement;
    vue.lister(journaux, choisi, { termine: true });
    if (actif?.disabled) panneau.element.querySelector('.tete button').focus();
    panneau.element.querySelector('.tete .doux').textContent = 'Lecture seule.';
    // Rien n'a été lu du journal choisi : il n'y a rien à garder.
    const autres = journaux.length > 1 ? ' Les autres ne se lisent plus.' : '';
    const garde = `Ce journal reste lisible jusqu'à ce que tu fermes ce panneau.${autres}`;
    avertir(avis({ debut: 'La session est terminée.', texte: position ? garde : '' }));
    if (!position) zone.replaceChildren(h('p', { class: 'doux' }, finie(id)));
  }

  // Une seule lecture à la fois, jusqu'à la fin de la session ou du panneau.
  async function lire() {
    clearTimeout(minuterie);
    if (enLecture || !panneau.element.isConnected) return;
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
    if (!panneau.element.isConnected) return;
    if (demande !== choix) {
      lire();
      return;
    }
    if (lecture === null) {
      terminer();
      return;
    }
    if (!echec) {
      avertir(null);
      recevoir(lecture);
    } else if (!alerte) {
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

  recevoir(premiere);
  minuterie = setTimeout(lire, PERIODE);
}
