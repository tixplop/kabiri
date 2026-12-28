// V-016 — Discussion : le fil, gardé d'un dessin à l'autre, la proposition et la saisie collée en bas.
import {
  attente,
  avis,
  bouton,
  champ,
  chargement,
  echange,
  fil,
  h,
  indisponible,
  questionFinie,
  saisieCollee,
  texteMisEnForme,
  zoneErreur,
} from '../composants.js';
import { agirSurLaDiscussion } from '../donnees.js';
import { montant, pluriel, sansPoint } from '../format.js';
import { oublierLeRefus, poserProposition, retenirLaPlace, suivreProposition } from './proposition.js';
import { contenuDe, DEMANDER, libelleDEnvoi, quandEnvoyable } from './question.js';
import { envoyeur } from './ticket.js';

const VIDE = "Écris ton message avant de l'envoyer.";
const TROP_LONG = 'Message trop long\u00a0: 4 000 caractères au plus.';
// En caractères, comme Kabiri.
const LONGUEUR_MAX = 4000;
const ATTENDS = 'Attends la fin de la réponse, ou arrête-la.';
const CONFIRMER = 'Commencer une nouvelle discussion\u00a0?';
// Pour chaque message sans réponse : sa pastille, sa variante et sa phrase.
const SANS_REPONSE = {
  arrete: ['Arrêté', 'neutre', () => 'Tu as arrêté la réponse.'],
  interrompu: ['Interrompu', 'alerte', () => "Kabiri s'est arrêté pendant la réponse."],
  erreur: [
    'Sans réponse',
    'erreur',
    (cause) => `Claude Code a rendu une erreur\u00a0: ${sansPoint(cause)}.`,
  ],
};

// Le dernier état reçu et de quoi redessiner, pour les actions.
let etat;
let redessiner;
let vue;
// Les messages du fil, par clé : `{ signature, element }`.
const poses = new Map();
// L'état de chaque message à la lecture précédente, et le dernier message dont la réponse, ou son
// absence, est arrivée pendant que la page est ouverte.
let connus = null;
let arrivee = null;
// Le dernier message envoyé est à montrer, à l'ouverture de l'onglet et après un envoi.
let aDefiler = false;
let echecNouvelle = '';
let remplacement = false;

// À chaque lecture, onglet ouvert ou non.
export function suivreDiscussion({ discussion }) {
  if (!discussion || discussion.illisible) return;
  const dernier = discussion.messages.at(-1);
  if (connus && dernier && dernier.etat !== 'en-cours' && connus.get(dernier.id) !== dernier.etat) {
    arrivee = dernier.id;
  }
  connus = new Map(discussion.messages.map((m) => [m.id, m.etat]));
  suivreProposition(discussion.proposition);
}

// Envoie une action, `element` en chargement ; `surEchec` reçoit le message de Kabiri.
async function agirAvec(element, texte, corps, surEchec) {
  const reposer = chargement(element, texte);
  let fait = false;
  try {
    await agirSurLaDiscussion(corps);
    fait = true;
  } catch (erreur) {
    surEchec(erreur.message);
  }
  reposer();
  redessiner();
  return fait;
}

// Après un envoi ou un renvoi : le champ reprend le focus, le message vient en haut.
function apresEnvoi() {
  if (!vue.element.isConnected) return;
  vue.saisie.saisie.focus({ preventScroll: true });
  aDefiler = true;
  defiler();
}

async function envoyer() {
  const { saisie, boutonEnvoyer } = vue;
  const texte = saisie.saisie.value;
  const longueur = [...texte.trim()].length;
  if (!longueur) return saisie.signaler(VIDE);
  if (longueur > LONGUEUR_MAX) return saisie.signaler(TROP_LONG);
  saisie.montrer('');
  echecNouvelle = '';
  const corps = { action: 'envoyer', texte };
  if (!(await agirAvec(boutonEnvoyer, 'Envoi…', corps, saisie.signaler))) return;
  // Ce qui a été tapé pendant l'envoi reste.
  if (saisie.saisie.value === texte) saisie.saisie.value = '';
  apresEnvoi();
}

async function renvoyer(element, message) {
  vue.saisie.montrer('');
  const corps = { action: 'renvoyer', message };
  if (await agirAvec(element, 'Envoi…', corps, vue.saisie.signaler)) apresEnvoi();
}

function arreter() {
  vue.saisie.montrer('');
  agirAvec(vue.boutonArreter, 'Arrêt en cours…', { action: 'arreter' }, vue.saisie.signaler);
}

async function recommencer() {
  if (remplacement) return;
  const { illisible, proposition } = etat.discussion;
  let sort = 'Le fil actuel sera effacé pour de bon.';
  if (illisible) sort = 'Le fichier illisible sera remplacé pour de bon.';
  else if (proposition && !proposition.tickets) {
    sort = 'Le fil et la proposition de tickets seront effacés pour de bon.';
  }
  if (!confirm(`${CONFIRMER} ${sort}`)) return;
  remplacement = true;
  echecNouvelle = '';
  try {
    await agirSurLaDiscussion({ action: 'nouvelle' });
    vue.saisie.montrer('');
    oublierLeRefus();
    redessiner();
    vue.saisie.saisie.focus({ preventScroll: true });
  } catch (erreur) {
    echecNouvelle = erreur.message;
    redessiner();
  }
  remplacement = false;
}

// La vue, construite une fois : la saisie garde son texte même en changeant d'onglet.
function construire() {
  const saisie = champ({
    libelle: 'Ton message',
    libelleCache: true,
    variante: 'courte',
    exemple: 'Ton message',
  });
  const boutonEnvoyer = bouton('Envoyer', { principal: true, action: envoyer });
  const boutonArreter = bouton('Arrêter la réponse', { action: arreter });
  const collee = saisieCollee({ champ: saisie, actions: [boutonEnvoyer] });
  const cout = h('p', { class: 'doux petit' });
  const boutonNouvelle = bouton('Nouvelle discussion', { action: recommencer });
  const zoneNouvelle = h('div', null);
  const accueil = h(
    'div',
    null,
    h('h3', null, 'De quoi veux-tu discuter\u00a0?'),
    h(
      'p',
      null,
      "Écris une idée, même vague. L'agent lit le projet, cherche sur le net et te conseille. Il ne modifie rien. Quand l'idée est mûre, demande-lui des tickets\u00a0: tu les relis avant de les créer.",
    ),
  );
  const echanges = fil([]);
  const element = h(
    'section',
    { class: 'discussion' },
    h(
      'div',
      { class: 'outils' },
      h('div', null, h('h2', { tabindex: '-1' }, 'Discussion'), cout),
      zoneNouvelle,
    ),
    accueil,
    collee.element,
  );
  return {
    element,
    saisie,
    boutonEnvoyer,
    boutonArreter,
    collee,
    cout,
    boutonNouvelle,
    zoneNouvelle,
    accueil,
    echanges,
  };
}

const attendUneReponse = ({ questions }) => questions.some((q) => q.attend);

// Une question encore ouverte, avec ses choix et « Envoyer la réponse ».
function carteQuestion({ id, questions }) {
  const demande = { id, outil: DEMANDER, entree: { questions } };
  const carte = h('div', { class: 'carte' });
  const erreur = zoneErreur();
  const { contenu, actions } = contenuDe(
    etat,
    demande,
    envoyeur(carte, erreur),
    libelleDEnvoi(demande),
    agirSurLaDiscussion,
  );
  carte.append(...contenu, erreur, h('div', { class: 'actions' }, actions));
  return carte;
}

// Une question de l'agent dans le fil : ouverte, puis finie, construite une fois pour chacun.
function elementDeQuestion(cle, question) {
  const { date, questions, reponses, attend } = question;
  return {
    cle: `${cle}/${question.id}`,
    // Les réponses dans l'ordre des questions : celui de l'objet reçu change d'une lecture à l'autre.
    signature: [attend, questions.map((q) => reponses?.[q.question])],
    creer: () =>
      echange({
        auteur: 'agent',
        date,
        contenu: attend
          ? carteQuestion(question)
          : questions.flatMap((q) =>
              questionFinie({
                sujet: q.header || 'Question',
                question: q.question,
                reponse: reponses?.[q.question],
              }),
            ),
        etat: { pastille: 'Question', variante: attend ? 'alerte' : 'neutre' },
      }),
  };
}

// Les éléments du fil : la signature dit quand l'élément est à refaire.
function elementsDuFil(messages) {
  return messages.flatMap((message, rang) => {
    const { id, date, texte, etat: sort, cause, reponse } = message;
    const dernier = rang === messages.length - 1;
    const moi = {
      cle: id,
      // Refait seulement pour sa pastille : une réponse qui arrive garde la sélection de texte.
      signature: Object.hasOwn(SANS_REPONSE, sort) ? [date, texte, sort, cause, dernier] : [date, texte],
      creer: () => echange({ auteur: 'toi', date, contenu: texte, etat: etatDe(message, dernier) }),
    };
    const agent = message.questions.map((q) => elementDeQuestion(id, q));
    if (reponse) {
      agent.push({
        cle: `${id}/reponse`,
        signature: [reponse.date, reponse.texte],
        creer: () =>
          echange({
            auteur: 'agent',
            date: reponse.date,
            contenu: texteMisEnForme(reponse.texte, { liens: true }),
          }),
      });
    } else if (sort === 'en-cours' && !etat.arrete && !attendUneReponse(message)) {
      agent.push({
        cle: `${id}/attente`,
        signature: [],
        creer: () => echange({ auteur: 'agent', contenu: attente("L'agent prépare sa réponse…") }),
      });
    }
    return [moi, ...agent];
  });
}

// La pastille d'un message resté sans réponse ; « Renvoyer » sur le seul dernier message.
function etatDe({ id, etat: sort, cause }, dernier) {
  if (!Object.hasOwn(SANS_REPONSE, sort)) return undefined;
  const [pastille, variante, phrase] = SANS_REPONSE[sort];
  let action = null;
  if (dernier) {
    action = quandEnvoyable(etat, bouton('Renvoyer', { action: () => renvoyer(action, id) }));
  }
  return { pastille, variante, phrase: phrase(cause ?? ''), action };
}

// Le focus qui était dans l'élément remplacé va au champ du message. Pendant un envoi, le bouton
// désactivé l'a déjà rendu à la page.
function remplacer(ancien, neuf) {
  const actif = document.activeElement;
  const yEtait =
    ancien.contains(actif) || (actif === document.body && ancien.querySelector('[aria-busy]'));
  ancien.replaceWith(neuf);
  if (yEtait) vue.saisie.saisie.focus({ preventScroll: true });
}

// N'ajoute ou ne remplace que les éléments qui changent : les autres gardent leur sélection.
function mettreAJourLeFil(liste, voulus) {
  const cles = new Set(voulus.map((v) => v.cle));
  for (const [cle, { element }] of poses) {
    if (cles.has(cle)) continue;
    element.remove();
    poses.delete(cle);
  }
  voulus.forEach(({ cle, signature, creer }, rang) => {
    const texte = JSON.stringify(signature);
    let pose = poses.get(cle);
    if (pose?.signature !== texte) {
      const element = creer();
      if (pose) remplacer(pose.element, element);
      pose = { signature: texte, element };
      poses.set(cle, pose);
    }
    if (liste.children[rang] !== pose.element) {
      liste.insertBefore(pose.element, liste.children[rang] ?? null);
    }
  });
}

function ligneEtat({ illisible, messages, proposition }) {
  if (illisible) return 'Le fil est illisible\u00a0: aucun message ne peut partir.';
  const dernier = messages.at(-1);
  // Les tickets que le dernier message propose, et qui restent à créer.
  const proposes =
    proposition && !proposition.tickets && proposition.message === dernier?.id
      ? pluriel(proposition.demandes.length, 'ticket')
      : null;
  if (dernier?.etat === 'en-cours') {
    if (attendUneReponse(dernier)) {
      return "L'agent te pose une question. Réponds-lui dans le fil, ou arrête la réponse.";
    }
    const suite = 'Tu pourras envoyer la suite après sa réponse.';
    return proposes ? `L'agent propose ${proposes}, sous le fil. ${suite}` : suite;
  }
  if (!dernier || dernier.id !== arrivee) return '';
  if (dernier.etat !== 'repondu') return 'Pas de réponse. Le détail est dans le fil.';
  return proposes
    ? `L'agent a répondu. Il propose ${proposes}, sous le fil.`
    : "L'agent a répondu.";
}

function remplir({ illisible, cout, messages, proposition }) {
  const reprendreLaPlace = retenirLaPlace();
  const enCours = messages.at(-1)?.etat === 'en-cours';
  const vide = !illisible && !messages.length;
  vue.cout.hidden = illisible;
  const somme = cout ? `au moins ${montant(cout)}` : montant(0);
  const texteCout = `Coût estimé de la discussion\u00a0: ${somme}`;
  if (vue.cout.textContent !== texteCout) vue.cout.textContent = texteCout;
  vue.accueil.hidden = !vide;
  // Le style de la liste et des boutons l'emporte sur `hidden` : absents, ils sont retirés.
  if (!messages.length) vue.echanges.remove();
  else if (!vue.echanges.parentNode) vue.accueil.after(vue.echanges);
  mettreAJourLeFil(vue.echanges, elementsDuFil(messages));
  // Kabiri arrêté : les choix d'une question restent, inactifs.
  for (const b of vue.echanges.querySelectorAll('[data-envoi]:not([aria-busy]), fieldset')) {
    b.disabled = etat.arrete;
  }
  poserProposition(etat, vue.collee.element, redessiner);

  // Le bouton n'est déplacé que si sa place change : sinon il perdrait le focus.
  let place = 'absent';
  if (!illisible && !vide) place = enCours && !etat.arrete ? 'raison' : 'seul';
  if (vue.zoneNouvelle.dataset.place !== place) {
    vue.zoneNouvelle.dataset.place = place;
    vue.boutonNouvelle.removeAttribute('aria-describedby');
    const contenu = {
      absent: () => [],
      seul: () => [vue.boutonNouvelle],
      raison: () => [indisponible(vue.boutonNouvelle, ATTENDS)],
    };
    vue.zoneNouvelle.replaceChildren(...contenu[place]());
  }
  vue.boutonNouvelle.disabled = etat.arrete || enCours;

  vue.collee.dire(ligneEtat({ illisible, messages, proposition }));
  const { boutonEnvoyer, boutonArreter } = vue;
  if (!boutonEnvoyer.hasAttribute('aria-busy')) {
    boutonEnvoyer.disabled = etat.arrete || illisible || enCours;
    if (illisible || enCours) {
      boutonEnvoyer.setAttribute('aria-describedby', vue.collee.element.dataset.etat);
    } else boutonEnvoyer.removeAttribute('aria-describedby');
  }
  if (!boutonArreter.hasAttribute('aria-busy')) {
    if (!enCours) boutonArreter.remove();
    else if (!boutonArreter.parentNode) boutonEnvoyer.after(boutonArreter);
    boutonArreter.disabled = etat.arrete;
  }
  reprendreLaPlace();
}

// Le dernier message de l'humain en haut de la fenêtre, sauf si la fin du fil est déjà visible.
// Après le dessin : un changement d'adresse remonte d'abord la page.
function defiler() {
  requestAnimationFrame(() => {
    if (!aDefiler || !vue.element.isConnected) return;
    aDefiler = false;
    const dernier = [...vue.echanges.querySelectorAll(':scope > .toi')].at(-1);
    if (!dernier) return;
    const limite = Math.min(innerHeight, vue.collee.element.getBoundingClientRect().top);
    if (vue.echanges.getBoundingClientRect().bottom > limite) dernier.scrollIntoView();
  });
}

function sansProduit() {
  return h(
    'section',
    { class: 'carte dense etroit' },
    h('h2', { tabindex: '-1' }, 'Pas encore de produit à discuter'),
    h(
      'p',
      null,
      "L'agent te conseille d'après ton projet. Il faut donc d'abord un premier produit livré. Pour partir d'une idée, commence par l'atelier.",
    ),
    h(
      'div',
      { class: 'actions' },
      bouton("Ouvrir l'Atelier", {
        principal: true,
        action: () => {
          location.hash = '#/atelier';
        },
      }),
    ),
  );
}

// Le refus de Kabiri, entier, sa première phrase en gras.
function avisNouvelle(message) {
  const inchangee = "La discussion n'a pas changé.";
  const texte = message.startsWith(inchangee)
    ? { debut: inchangee, texte: message.slice(inchangee.length).trimStart() }
    : { texte: message };
  return avis({ ...texte, echec: true });
}

function avisIllisible() {
  const action = bouton('Nouvelle discussion', { principal: true, action: recommencer });
  return avis({
    debut: 'Le fil de la discussion est illisible.',
    texte:
      'Kabiri ne touche pas au fichier .kabiri/factory/suivis/discussion.json. Répare-le, ou commence une nouvelle discussion\u00a0: elle le remplacera.',
    action: quandEnvoyable(etat, action),
    echec: true,
  });
}

export function vueDiscussion(recu, dessiner) {
  etat = recu;
  redessiner = dessiner;
  const { discussion } = etat;
  if (!discussion) return [];
  if (!discussion.produit) return [sansProduit()];
  vue ??= construire();
  if (!vue.element.isConnected) aDefiler = true;
  remplir(discussion);
  if (aDefiler) defiler();
  return [
    discussion.illisible ? avisIllisible() : null,
    echecNouvelle ? avisNouvelle(echecNouvelle) : null,
    vue.element,
  ].filter(Boolean);
}
