// V-016 — Discussion : le fil, gardé d'un dessin à l'autre, et la proposition dans la zone qui
// défile, puis les questions ouvertes et la saisie collée.
// Chaque discussion a son adresse et son état de page, gardé tant que la page est ouverte ; la
// liste des discussions est à côté.
import {
  attente,
  avis,
  bouton,
  champ,
  chargement,
  echange,
  fil,
  h,
  historique,
  majReponse,
  mcpDeDiscussion,
  questionFinie,
  saisieCollee,
  texteMisEnForme,
  zoneDeFil,
  zoneDeQuestions,
  zoneErreur,
} from '../composants.js';
import { agirSurLaDiscussion, discussionDeLAdresse, NOUVELLE, relire } from '../donnees.js';
import { montant, pluriel, pourcentage, prixEtTokens, sansPoint } from '../format.js';
import { poserProposition, suiviDeProposition, suivreProposition } from './proposition.js';
import { contenuDe, DEMANDER, libelleDEnvoi, quandEnvoyable } from './question.js';
import { envoyeur } from './ticket.js';

const VIDE = "Écris ton message avant de l'envoyer.";
const TROP_LONG = 'Message trop long\u00a0: 4 000 caractères au plus.';
// En caractères, comme Kabiri.
const LONGUEUR_MAX = 4000;
// Le fil d'une discussion à créer, tel que Kabiri le rendrait.
const FIL_VIDE = {
  id: NOUVELLE,
  illisible: false,
  titre: 'Nouvelle discussion',
  cout: 0,
  messages: [],
  proposition: null,
};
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
// Le suivi de chaque discussion, par identifiant.
const suivis = new Map();
// La discussion à montrer après un clic dans la liste, et le champ à prendre après « Nouvelle
// discussion » : le focus y va au dessin qui suit.
let aOuvrir = null;
let aEcrire = false;
// La discussion dont la ligne a été montrée dans la liste.
let montree = null;
// La liste et la discussion, puis la carte d'une adresse inconnue : construites une fois.
let page;
let inconnue;

function suiviDe(id) {
  let suivi = suivis.get(id);
  if (!suivi) {
    suivi = {
      // Change une fois, au premier message.
      id,
      // Construite à son premier dessin.
      vue: null,
      // Les messages du fil, par clé : `{ signature, element, ecrit }`, `ecrit` pour la réponse qui
      // s'écrit.
      poses: new Map(),
      // Le formulaire de chaque demande ouverte, par identifiant : ses choix restent.
      formulaires: new Map(),
      // L'état de chaque message à la lecture précédente, et le dernier message dont la réponse,
      // ou son absence, est arrivée pendant que la page est ouverte.
      connus: null,
      arrivee: null,
      // Le fil est à placer en bas : à l'ouverture et après un envoi.
      aDefiler: false,
      proposition: suiviDeProposition(),
    };
    suivis.set(id, suivi);
  }
  return suivi;
}

// À chaque lecture, onglet ouvert ou non.
export function suivreDiscussion({ fils }) {
  for (const discussion of fils.values()) {
    if (!discussion || discussion.illisible) continue;
    const suivi = suiviDe(discussion.id);
    const { connus } = suivi;
    const dernier = discussion.messages.at(-1);
    if (connus && dernier && dernier.etat !== 'en-cours' && connus.get(dernier.id) !== dernier.etat) {
      suivi.arrivee = dernier.id;
    }
    suivi.connus = new Map(discussion.messages.map((m) => [m.id, m.etat]));
    suivreProposition(suivi.proposition, discussion.proposition);
  }
}

// Le premier message a fait du fil vide une discussion : son état de page la suit, et l'adresse,
// si la page y est encore, devient la sienne sans étape de plus.
function adopter(suivi, id) {
  suivis.delete(NOUVELLE);
  suivi.id = id;
  suivis.set(id, suivi);
  if (discussionDeLAdresse() === NOUVELLE) history.replaceState(null, '', `#/discussion/${id}`);
}

// Envoie une action, `element` en chargement ; `surEchec` reçoit le message de Kabiri.
async function agirAvec(suivi, element, texte, corps, surEchec) {
  const reposer = chargement(element, texte);
  let fait = false;
  try {
    const { id } = await agirSurLaDiscussion({ ...corps, discussion: suivi.id });
    if (suivi.id === NOUVELLE) adopter(suivi, id);
    fait = true;
  } catch (erreur) {
    surEchec(erreur.message);
  }
  reposer();
  redessiner();
  return fait;
}

// Après un envoi ou un renvoi : le champ reprend le focus, le fil est placé en bas.
function apresEnvoi(suivi) {
  if (!suivi.vue.element.isConnected) return;
  suivi.vue.saisie.saisie.focus({ preventScroll: true });
  suivi.aDefiler = true;
  placerEnBas(suivi);
}

async function envoyer(suivi) {
  const { saisie, boutonEnvoyer } = suivi.vue;
  const texte = saisie.saisie.value;
  const longueur = [...texte.trim()].length;
  if (!longueur) return saisie.signaler(VIDE);
  if (longueur > LONGUEUR_MAX) return saisie.signaler(TROP_LONG);
  saisie.montrer('');
  const corps = { action: 'envoyer', texte };
  if (!(await agirAvec(suivi, boutonEnvoyer, 'Envoi…', corps, saisie.signaler))) return;
  // Ce qui a été tapé pendant l'envoi reste.
  if (saisie.saisie.value === texte) saisie.saisie.value = '';
  apresEnvoi(suivi);
}

async function renvoyer(suivi, element, message) {
  const { saisie } = suivi.vue;
  saisie.montrer('');
  const corps = { action: 'renvoyer', message };
  if (await agirAvec(suivi, element, 'Envoi…', corps, saisie.signaler)) apresEnvoi(suivi);
}

function arreter(suivi) {
  const { saisie, boutonArreter } = suivi.vue;
  saisie.montrer('');
  agirAvec(suivi, boutonArreter, 'Arrêt en cours…', { action: 'arreter' }, saisie.signaler);
}

// Un fil vide, sur cette page seulement : une autre adresse, même pendant une réponse.
function commencer() {
  aEcrire = true;
  location.hash = `#/discussion/${NOUVELLE}`;
}

// La vue d'une discussion, construite une fois : sa saisie garde son texte même en changeant
// d'onglet ou de discussion.
function construire(suivi) {
  const saisie = champ({
    libelle: 'Ton message',
    libelleCache: true,
    variante: 'courte',
    exemple: 'Ton message',
  });
  const boutonEnvoyer = bouton('Envoyer', { principal: true, action: () => envoyer(suivi) });
  const boutonArreter = bouton('Arrêter la réponse', { action: () => arreter(suivi) });
  const collee = saisieCollee({ champ: saisie, actions: [boutonEnvoyer] });
  // Seul le montant change : le reste de la phrase, et une sélection, restent.
  const somme = document.createTextNode('');
  const cout = h(
    'span',
    null,
    'Coût estimé',
    h('span', { class: 'du-fil' }, ' de la discussion'),
    somme,
  );
  const contexte = h('span', null);
  const mcp = mcpDeDiscussion();
  const mesures = h('p', { class: 'doux petit mesures' }, cout, contexte, mcp.element);
  const boutonNouvelle = bouton('Nouvelle discussion', { action: commencer });
  const zoneNouvelle = h('div', null);
  const accueil = h(
    'div',
    null,
    h('h3', null, 'De quoi veux-tu discuter\u00a0?'),
    h(
      'p',
      null,
      "Écris une idée, même vague. L'agent lit le projet, cherche sur le net et te conseille. Il ne modifie rien, sauf avec un MCP que tu as coché dans « Configuration ». Tu peux aussi lui demander des tickets\u00a0: tu les relis avant de les créer.",
    ),
  );
  const echanges = fil([]);
  const titre = h('h2', { tabindex: '-1' });
  const outils = h('div', { class: 'outils' }, h('div', null, titre, mesures), zoneNouvelle);
  const enChargement = attente('Chargement de la discussion…');
  enChargement.id = 'chargement-discussion';
  // Prend sa place quand Kabiri arrêté ne peut pas la donner.
  const horsLigne = h(
    'p',
    { id: 'discussion-hors-ligne', role: 'status' },
    "Cette discussion ne peut pas être lue pour l'instant. Elle s'affichera au retour de Kabiri.",
  );
  const zone = zoneDeFil();
  zone.contenu.append(accueil);
  const questions = zoneDeQuestions();
  const element = h('section', { class: 'discussion' }, outils, zone.element, collee.element);
  return {
    element,
    saisie,
    boutonEnvoyer,
    boutonArreter,
    collee,
    titre,
    cout,
    somme,
    contexte,
    mcp,
    mesures,
    boutonNouvelle,
    zoneNouvelle,
    accueil,
    echanges,
    zone,
    questions,
    enChargement,
    horsLigne,
    avisIllisible: null,
  };
}

const attendUneReponse = ({ questions }) => questions.some((q) => q.attend);

// Le formulaire d'une demande ouverte : ses questions, puis « Envoyer la réponse » et l'erreur.
function formulaireDe(suivi, { id, questions }) {
  const demande = { id, outil: DEMANDER, entree: { questions } };
  const formulaire = h('form', null);
  const erreur = zoneErreur();
  const inactiver = (oui) => {
    for (const choix of formulaire.querySelectorAll('fieldset')) choix.disabled = oui;
  };
  const envoyer = envoyeur(formulaire, erreur);
  // Après un échec, le focus revient au bouton, sauf si l'humain est parti ailleurs.
  const envoyerEtReprendre = (action) => async (evenement) => {
    const clique = evenement.currentTarget;
    await envoyer(action)(evenement);
    if (erreur.textContent && [clique, document.body].includes(document.activeElement)) clique.focus();
  };
  const { contenu, actions } = contenuDe(
    etat,
    demande,
    envoyerEtReprendre,
    libelleDEnvoi(demande),
    async (corps) => {
      inactiver(true);
      try {
        return await agirSurLaDiscussion({ ...corps, discussion: suivi.id });
      } finally {
        inactiver(etat.arrete);
      }
    },
  );
  formulaire.append(...contenu, h('div', { class: 'actions' }, actions, erreur));
  return formulaire;
}

// Les demandes ouvertes, entre le fil et la saisie. Un formulaire qui part avec le focus le laisse
// à la conversation : au champ, il ouvrirait le clavier d'un téléphone.
function poserLesQuestions(suivi, messages) {
  const { vue, formulaires } = suivi;
  const ouvertes = messages.flatMap((m) => m.questions).filter((q) => q.attend);
  const actif = document.activeElement;
  let aReprendre = false;
  for (const [id, formulaire] of formulaires) {
    if (ouvertes.some((q) => q.id === id)) continue;
    // Pendant un envoi, le bouton désactivé a déjà rendu le focus à la page.
    aReprendre ||=
      formulaire.contains(actif) ||
      (actif === document.body && Boolean(formulaire.querySelector('[aria-busy]')));
    formulaires.delete(id);
  }
  for (const demande of ouvertes) {
    if (!formulaires.has(demande.id)) formulaires.set(demande.id, formulaireDe(suivi, demande));
  }
  vue.questions.montrer(
    ouvertes.map((q) => formulaires.get(q.id)),
    etat.arrete,
  );
  const { element } = vue.questions;
  if (!ouvertes.length) element.remove();
  else if (!element.parentNode) {
    vue.collee.element.before(element);
    // Elle s'ouvre sur son début.
    element.scrollTop = 0;
  }
  if (aReprendre) vue.zone.prendreLeFocus();
}

// Une question finie, dans le fil, construite une fois.
function elementDeQuestion(cle, { id, date, questions, reponses }) {
  return {
    cle: `${cle}/${id}`,
    // Les réponses dans l'ordre des questions : celui de l'objet reçu change d'une lecture à l'autre.
    signature: questions.map((q) => reponses?.[q.question]),
    creer: () =>
      echange({
        auteur: 'agent',
        date,
        contenu: questions.flatMap((q) =>
          questionFinie({
            sujet: q.header || 'Question',
            question: q.question,
            reponse: reponses?.[q.question],
          }),
        ),
        etat: { pastille: 'Question', variante: 'neutre' },
      }),
  };
}

// La réponse de l'agent, finie ou, sans `date`, qui s'écrit : mise à jour sur place.
function elementDeReponse(cle, { date, texte }) {
  return {
    cle: `${cle}/reponse`,
    signature: [date, texte],
    ecrit: !date,
    creer: () =>
      echange({ auteur: 'agent', date, contenu: texteMisEnForme(texte, { liens: true }) }),
    maj: (element) => majReponse(element, { date, texte }),
  };
}

// Les éléments du fil : la signature dit quand l'élément est à refaire, ou à mettre à jour par
// `maj`, qui rend `false` s'il a perdu le focus. `provisoire` : le texte déjà écrit de la réponse
// attendue.
function elementsDuFil(suivi, messages, provisoire) {
  return messages.flatMap((message, rang) => {
    const { id, date, texte, etat: sort, cause, reponse } = message;
    const dernier = rang === messages.length - 1;
    const moi = {
      cle: id,
      // Refait seulement pour sa pastille : une réponse qui arrive garde la sélection de texte.
      signature: Object.hasOwn(SANS_REPONSE, sort) ? [date, texte, sort, cause, dernier] : [date, texte],
      creer: () => echange({ auteur: 'toi', date, contenu: texte, etat: etatDe(suivi, message, dernier) }),
    };
    // Ouverte, une question n'est pas dans le fil.
    const agent = message.questions.filter((q) => !q.attend).map((q) => elementDeQuestion(id, q));
    const ecrite = reponse ?? (sort === 'en-cours' && provisoire ? { texte: provisoire } : null);
    if (ecrite) {
      agent.push(elementDeReponse(id, ecrite));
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
function etatDe(suivi, { id, etat: sort, cause }, dernier) {
  if (!Object.hasOwn(SANS_REPONSE, sort)) return undefined;
  const [pastille, variante, phrase] = SANS_REPONSE[sort];
  let action = null;
  if (dernier) {
    const surClic = () => renvoyer(suivi, action, id);
    action = quandEnvoyable(etat, bouton('Renvoyer', { action: surClic }));
    action.dataset.renvoi = '';
  }
  return { pastille, variante, phrase: phrase(cause ?? ''), action };
}

// Le focus qui était dans l'élément remplacé va au champ du message. Pendant un envoi, le bouton
// désactivé l'a déjà rendu à la page.
function remplacer(saisie, ancien, neuf) {
  const actif = document.activeElement;
  const yEtait =
    ancien.contains(actif) || (actif === document.body && ancien.querySelector('[aria-busy]'));
  ancien.replaceWith(neuf);
  if (yEtait) saisie.saisie.focus({ preventScroll: true });
}

// N'ajoute, ne met à jour ou ne remplace que les éléments qui changent : les autres gardent leur
// sélection. Le focus perdu avec un texte retiré ou réécrit va à la conversation.
function mettreAJourLeFil({ vue, poses }, voulus) {
  const liste = vue.echanges;
  const cles = new Set(voulus.map((v) => v.cle));
  for (const [cle, { element }] of poses) {
    if (cles.has(cle)) continue;
    const avecLeFocus = element.contains(document.activeElement);
    element.remove();
    poses.delete(cle);
    if (avecLeFocus) vue.zone.prendreLeFocus();
  }
  voulus.forEach(({ cle, signature, ecrit, creer, maj }, rang) => {
    const texte = JSON.stringify(signature);
    let pose = poses.get(cle);
    if (pose?.signature !== texte) {
      if (pose && maj) {
        if (!maj(pose.element)) vue.zone.prendreLeFocus();
      } else {
        const element = creer();
        if (pose) remplacer(vue.saisie, pose.element, element);
        pose = { element };
        poses.set(cle, pose);
      }
      Object.assign(pose, { signature: texte, ecrit });
    }
    if (liste.children[rang] !== pose.element) {
      liste.insertBefore(pose.element, liste.children[rang] ?? null);
    }
  });
}

function ligneEtat({ arrivee }, { illisible, messages, proposition }) {
  if (illisible) return 'Le fil est illisible\u00a0: aucun message ne peut partir.';
  const dernier = messages.at(-1);
  // Les tickets que le dernier message propose, et qui restent à créer.
  const proposes =
    proposition && !proposition.tickets && proposition.message === dernier?.id
      ? pluriel(proposition.demandes.length, 'ticket')
      : null;
  if (dernier?.etat === 'en-cours') {
    if (attendUneReponse(dernier)) {
      return "Question de l'agent\u00a0: réponds-lui au-dessus.";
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

// La ligne d'état quand l'agent répond dans une autre discussion, `titre` menant à elle.
function ligneAilleurs({ id, titre, question }) {
  // Ouvre comme la liste : le focus va au titre.
  const surClic = () => {
    aOuvrir = id;
  };
  const lien = h('a', { href: `#/discussion/${id}`, on: { click: surClic } }, titre);
  return question
    ? ["L'agent attend ta réponse dans « ", lien, " ». Réponds-lui avant d'envoyer ton message."]
    : ["L'agent répond dans « ", lien, " ». Tu pourras envoyer ton message après sa réponse."];
}

// À la suite du coût ; rien tant que Kabiri n'a pas de mesure.
function direLeContexte(part) {
  if (typeof part !== 'number') return '';
  const arrondie = Math.round(part);
  return `\u00a0· Contexte utilisé\u00a0: ${arrondie ? '' : 'moins de '}${pourcentage(arrondie || 1)}`;
}

// `discussion` : son fil, ou `undefined` tant qu'il se charge ; `ligne` : la sienne dans la liste,
// qui donne alors le titre.
function remplir(suivi, discussion, ligne) {
  const { vue } = suivi;
  const charge = !discussion;
  const {
    illisible = false,
    titre,
    cout,
    tokens,
    contexte,
    messages = [],
    proposition,
    provisoire,
  } = discussion ?? ligne ?? {};
  const enCours = messages.at(-1)?.etat === 'en-cours';
  const vide = !charge && !illisible && !messages.length;
  // `null` : le fil est illisible.
  const texteTitre = titre ?? 'Discussion';
  if (vue.titre.textContent !== texteTitre) vue.titre.textContent = texteTitre;
  vue.mesures.hidden = charge || illisible;
  const compte = cout ? `au moins ${prixEtTokens({ usd: cout, sans: 0, tokens })}` : montant(0);
  const texteCout = `\u00a0: ${compte}`;
  if (vue.somme.data !== texteCout) vue.somme.data = texteCout;
  const texteContexte = direLeContexte(contexte);
  if (vue.contexte.textContent !== texteContexte) vue.contexte.textContent = texteContexte;
  // Les noms sont le choix du projet ; les états, ceux de la discussion ouverte.
  vue.mcp.maj(etat.discussions.mcp, discussion?.mcp);
  // Sur un écran étroit, les MCP laissent la place à la réponse en cours.
  vue.mesures.toggleAttribute('data-en-cours', enCours);
  vue.accueil.hidden = !vide;
  // Tant que le fil n'est pas lu, une phrase tient sa place.
  const aSaPlace = etat.arrete ? vue.horsLigne : vue.enChargement;
  for (const phrase of [vue.enChargement, vue.horsLigne]) {
    if (!charge || phrase !== aSaPlace) phrase.remove();
    else if (!phrase.parentNode) vue.zone.contenu.prepend(phrase);
  }
  // Le style de la liste et des boutons l'emporte sur `hidden` : absents, ils sont retirés.
  if (!messages.length) vue.echanges.remove();
  else if (!vue.echanges.parentNode) vue.accueil.after(vue.echanges);
  mettreAJourLeFil(suivi, elementsDuFil(suivi, messages, provisoire));
  poserLesQuestions(suivi, messages);
  if (discussion) {
    poserProposition(suivi.proposition, etat, discussion, vue.zone.contenu, redessiner);
  }
  poserLAvisIllisible(vue, discussion);

  // Le bouton n'est déplacé que si sa place change : sinon il perdrait le focus.
  if (illisible || vide) vue.boutonNouvelle.remove();
  else if (!vue.boutonNouvelle.parentNode) vue.zoneNouvelle.append(vue.boutonNouvelle);
  vue.boutonNouvelle.disabled = etat.arrete;

  const { boutonEnvoyer, boutonArreter } = vue;
  // La discussion qui répond, si ce n'est pas celle-ci. Kabiri arrêté, plus aucune ne répond ; et
  // pendant l'envoi d'ici, la liste peut déjà montrer la discussion qu'il crée.
  const ailleurs =
    etat.arrete || charge || illisible || enCours || boutonEnvoyer.hasAttribute('aria-busy')
      ? undefined
      : etat.discussions.discussions.find((d) => d.id !== suivi.id && d.dernier?.etat === 'en-cours');
  // À la fin de sa réponse, la ligne se vide : une réponse d'ici n'est plus à annoncer.
  if (ailleurs) suivi.arrivee = null;
  let ligneDite = '';
  if (ailleurs) ligneDite = ligneAilleurs(ailleurs);
  else if (!charge) ligneDite = ligneEtat(suivi, { illisible, messages, proposition });
  vue.collee.dire(ligneDite);
  const raisonDeLaLigne = vue.collee.element.dataset.etat;
  // « Renvoyer » change sur place : le fil n'est pas refait, sa sélection reste.
  for (const b of vue.echanges.querySelectorAll('[data-renvoi]:not([aria-busy])')) {
    b.disabled = etat.arrete || Boolean(ailleurs);
    // Sinon, la phrase de son message, juste avant lui.
    b.setAttribute('aria-describedby', ailleurs ? raisonDeLaLigne : b.previousElementSibling.id);
  }
  if (!boutonEnvoyer.hasAttribute('aria-busy')) {
    const retenu = charge || illisible || enCours || Boolean(ailleurs);
    boutonEnvoyer.disabled = etat.arrete || retenu;
    const raison = charge ? aSaPlace.id : raisonDeLaLigne;
    if (retenu) boutonEnvoyer.setAttribute('aria-describedby', raison);
    else boutonEnvoyer.removeAttribute('aria-describedby');
  }
  if (!boutonArreter.hasAttribute('aria-busy')) {
    if (!enCours) boutonArreter.remove();
    else if (!boutonArreter.parentNode) boutonEnvoyer.after(boutonArreter);
    boutonArreter.disabled = etat.arrete;
  }
}

// Après le dessin : avant, la vue n'est pas encore dans la page.
function placerEnBas(suivi) {
  requestAnimationFrame(() => {
    const { vue } = suivi;
    if (!suivi.aDefiler || !vue.element.isConnected) return;
    suivi.aDefiler = false;
    vue.zone.placerEnBas();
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

// L'avis d'un fil illisible, au-dessus de son titre ; construit une fois, pour être annoncé une
// fois.
function poserLAvisIllisible(vue, discussion) {
  if (!discussion?.illisible) {
    vue.avisIllisible?.remove();
    vue.avisIllisible = null;
    return;
  }
  if (!vue.avisIllisible) {
    const action = bouton('Nouvelle discussion', { principal: true, action: commencer });
    vue.avisIllisible = avis({
      debut: 'Le fil de la discussion est illisible.',
      texte: `Kabiri ne touche pas au fichier ${discussion.fichier}. Répare-le pour retrouver ce fil, ou commence une nouvelle discussion\u00a0: le fichier restera en place.`,
      action: quandEnvoyable(etat, action),
      echec: true,
    });
    vue.element.prepend(vue.avisIllisible);
  }
  vue.avisIllisible.querySelector('button').disabled = etat.arrete;
}

// La carte d'une adresse qui ne mène à aucune discussion.
function introuvable() {
  inconnue ??= h(
    'section',
    { class: 'discussion' },
    h(
      'div',
      { class: 'carte dense', role: 'alert' },
      h('h2', { tabindex: '-1' }, 'Discussion introuvable'),
      h(
        'p',
        null,
        "Aucune discussion n'a cette adresse. Choisis-en une dans « Historique », ou commence une nouvelle discussion.",
      ),
      h(
        'div',
        { class: 'actions' },
        bouton('Nouvelle discussion', { principal: true, action: commencer }),
      ),
    ),
  );
  const nouvelle = inconnue.querySelector('button');
  nouvelle.disabled = etat.arrete;
  return inconnue;
}

// La liste à gauche, la discussion à droite.
function cadre() {
  if (!page) {
    const liste = historique({
      choisir: (id) => {
        aOuvrir = id;
        // Déjà à cette adresse, rien ne redessinerait.
        if (discussionDeLAdresse() === id) redessiner();
      },
    });
    page = { liste, element: h('div', { class: 'avec-historique' }, liste.element) };
  }
  return page;
}

// `#/discussion` : la discussion lisible la plus récemment active, sinon un fil vide ; l'adresse
// devient la sienne.
function ouvrirLaPlusRecente(discussions) {
  const id = discussions.find((d) => !d.illisible)?.id ?? NOUVELLE;
  history.replaceState(null, '', `#/discussion/${id}`);
  relire();
  return id;
}

export function vueDiscussion(recu, dessiner) {
  etat = recu;
  redessiner = dessiner;
  // Tout se lit dans la liste : sans elle, rien à montrer.
  if (!etat.discussions) return [];
  const { produit, discussions } = etat.discussions;
  if (!produit) return [sansProduit()];
  const demandee = discussionDeLAdresse();
  const id = demandee || ouvrirLaPlusRecente(discussions);
  const { element, liste } = cadre();
  if (!element.isConnected) montree = null;
  const ouverte = discussions.find((d) => d.id === id);
  liste.montrer({ discussions, ouverte: ouverte ? id : null });

  const discussion = id === NOUVELLE ? FIL_VIDE : etat.fils.get(id);
  const suivi = discussion === null ? null : suiviDe(id);
  if (suivi) suivi.vue ??= construire(suivi);
  const section = suivi ? suivi.vue.element : introuvable();
  const ouverture = !section.isConnected;
  if (element.children[1] !== section) {
    element.children[1]?.remove();
    element.append(section);
  }
  if (suivi) {
    // Par `#/discussion`, l'onglet est rouvert, même sur la discussion déjà affichée.
    if (ouverture || !demandee) suivi.aDefiler = true;
    // La réponse qui s'écrit, avant ce dessin : un de ses paragraphes lus garde sa place.
    const lecture = [...suivi.poses.values()].find((pose) => pose.ecrit)?.element;
    suivi.vue.zone.changer(() => remplir(suivi, discussion, ouverte), lecture);
    if (suivi.aDefiler && discussion) placerEnBas(suivi);
  }

  if (aOuvrir === id && section.isConnected) {
    aOuvrir = null;
    section.querySelector('h2').focus({ preventScroll: true });
  }
  if (aEcrire && id === NOUVELLE && section.isConnected) {
    aEcrire = false;
    suivi.vue.saisie.saisie.focus({ preventScroll: true });
  }
  // Au dessin suivant, la liste est dans la page. Une mise à jour ne la fait plus défiler. Sans
  // ligne ouverte, la prochaine discussion est de nouveau à montrer.
  if (!ouverte) montree = null;
  else if (montree !== id) {
    montree = id;
    requestAnimationFrame(() => liste.rendreVisible(id));
  }
  return [element];
}
