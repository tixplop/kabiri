// V-003 — Atelier : les spécifications trouvées, l'idée, puis les phases, les questions, les écrans
// et la spec validée ; à leur place, la carte de la prise en charge.
import {
  attente,
  bouton,
  champ,
  etapes,
  h,
  indisponible,
  pastille,
  texteMisEnForme,
  zoneErreur,
} from '../composants.js';
import { agir } from '../donnees.js';
import {
  finDeLimite,
  pluriel,
  prixEtTokens,
  rienNeReprend,
  sansPoint,
  tauxUtilise,
} from '../format.js';
import { contenuDe, DEMANDER, IMAGES, libelleDEnvoi, quandEnvoyable } from './question.js';
import { laPriseEnCharge } from './prise-en-charge.js';
import { envoyeur, montrer, ouvrirTicket, ticketsDe } from './ticket.js';

const IDEE_VIDE = 'Écris ton idée en une phrase avant de commencer.';

// Remplace le contenu ; le champ ou le bouton qui avait le focus le retrouve.
function remplacer(element, ...contenu) {
  const actif = element.contains(document.activeElement) ? document.activeElement : null;
  element.replaceChildren(...contenu.flat(9).filter(Boolean));
  if (!actif) return;
  const cle = actif.dataset.cle;
  // Gardé d'un contenu à l'autre, ou refait avec la même clé.
  const retour = actif.isConnected
    ? actif
    : cle && element.querySelector(`[data-cle="${CSS.escape(cle)}"]`);
  retour?.focus({ preventScroll: true });
}

// Rend `element`, identique d'une lecture à l'autre tant que `signature` ne change pas.
function siChange(element, signature, contenu) {
  const texte = JSON.stringify(signature);
  if (element.dataset.signature !== texte) {
    element.dataset.signature = texte;
    remplacer(element, contenu());
  }
}

// Sans atelier, ou sous une évolution validée : le formulaire garde ses nœuds, la saisie avec.
let debut = null;
function leFormulaire() {
  if (debut) return debut;
  const titre = h('h2', null);
  const aide = h('p', { class: 'doux' });
  const idee = champ({ libelle: 'Ton idée', variante: 'zone' });
  idee.saisie.dataset.cle = 'idee';
  const erreur = zoneErreur();
  const actions = h('div', { class: 'actions' });
  const carte = h('section', { class: 'carte dense' }, titre, aide, idee.element, erreur, actions);
  const envoyer = envoyeur(
    carte,
    erreur,
  )(async () => {
    await agir({ action: 'commencer-atelier', idee: idee.saisie.value });
    idee.saisie.value = '';
  });
  const commencer = bouton("Commencer l'atelier", {
    principal: true,
    action: (e) => {
      const vide = !idee.saisie.value.trim();
      idee.signaler(vide ? IDEE_VIDE : '');
      if (!vide) envoyer(e);
    },
  });
  commencer.dataset.cle = 'commencer';
  const erreurSpecs = zoneErreur();
  const liste = h('ul', { class: 'simple' });
  const actionsSpecs = h('div', { class: 'actions' });
  const trouvees = h(
    'section',
    { class: 'carte dense' },
    h('h2', null, 'Spécifications trouvées'),
    liste,
    erreurSpecs,
    actionsSpecs,
  );
  const rappel = h(
    'p',
    { class: 'note' },
    'Tu as déjà des spécifications ? Dépose-les dans ',
    h('code', null, '.kabiri/specs/'),
    ', puis recharge la page.',
  );
  const pile = h('div', { class: 'pile' }, trouvees);
  const element = h('div', { class: 'etroit' }, pile, rappel);
  const specs = {
    trouvees,
    liste,
    actions: actionsSpecs,
    erreur: erreurSpecs,
  };
  debut = { element, pile, carte, titre, aide, actions, commencer, rappel, specs };
  return debut;
}

// Ce que le formulaire demande et son bouton, seule action principale de sa carte si `principal`.
function remplirLeFormulaire(etat, { changer, texteAide, principal }) {
  const { titre, aide, actions, commencer } = leFormulaire();
  titre.textContent = changer ? 'Que veux-tu changer ?' : 'Que veux-tu construire ?';
  aide.textContent = texteAide;
  commencer.classList.toggle('fort', principal);
  if (!commencer.hasAttribute('aria-busy')) {
    const raison = etat.atelier.raison_commencer;
    siChange(actions, raison, () => {
      commencer.removeAttribute('aria-describedby');
      return raison ? indisponible(commencer, raison) : commencer;
    });
    commencer.disabled = etat.arrete || Boolean(raison);
  }
}

// Déplace la carte du formulaire sans la toucher si elle est déjà là : le focus y reste.
function placerLeFormulaire(pile) {
  const { carte } = leFormulaire();
  if (carte.parentNode !== pile) pile.append(carte);
}

function leDebut(etat) {
  const { element, pile, rappel, specs } = leFormulaire();
  const trouvees = etat.atelier.specs;
  rappel.hidden = etat.projet.produit || trouvees.length > 0;
  lesSpecs(etat, specs, trouvees);
  placerLeFormulaire(pile);
  remplirLeFormulaire(etat, {
    changer: etat.projet.produit && !trouvees.length,
    texteAide:
      'Une phrase suffit. Kabiri te posera ensuite des questions, et tu trancheras chaque choix.',
    // Une seule action principale : « Construire », quand des spécifications attendent.
    principal: !trouvees.length,
  });
  return element;
}

// La carte des spécifications déposées, construites sans atelier.
function lesSpecs(etat, { trouvees, liste, actions, erreur }, fichiers) {
  trouvees.hidden = !fichiers.length;
  siChange(liste, fichiers, () => fichiers.map((f) => h('li', null, f)));
  if (actions.querySelector('[aria-busy]')) return;
  siChange(actions, [etat.atelier.raison_construire, etat.arrete], () =>
    construire(etat, envoyeur(trouvees, erreur)),
  );
}

function lesPhases({ phases, phase, validee, cout, tokens }) {
  const etatDe = (rang) => {
    if (validee || rang < phase) return 'fait';
    return rang === phase ? 'en-cours' : 'à-faire';
  };
  return [
    etapes(
      phases.map((titre, i) => ({ titre, etat: etatDe(i + 1) })),
      { courte: true },
    ),
    cout === null
      ? null
      : h(
          'p',
          { class: 'note' },
          `Coût estimé de l'atelier\u00a0: ${prixEtTokens({ usd: cout, sans: 0, tokens })}`,
        ),
  ];
}

const entete = (titre, droite) => h('div', { class: 'bord' }, h('h2', null, titre), droite);

// Ce que la spec validée contient, compté dans le texte que `factory:ideate` écrit.
function resumer(texte) {
  const nom = texte.match(/^# (.+)$/m)?.[1] ?? '';
  const section = texte.split(/^## /m).find((s) => s.startsWith('Fonctionnalités')) ?? '';
  const fonctionnalites = [...section.matchAll(/^### (.+)$/gm)].map((m) => m[1]);
  const exemples = section.match(/^\s*- Exemple\b/gm)?.length ?? 0;
  const parcours = texte.match(/^#### Parcours\b/gm)?.length ?? 0;
  const maquettes = new Set(texte.match(IMAGES)).size;
  const comptes = [
    fonctionnalites.length && pluriel(fonctionnalites.length, 'fonctionnalité'),
    exemples && pluriel(exemples, 'exemple'),
    parcours && `${parcours} parcours`,
    maquettes && pluriel(maquettes, 'maquette'),
  ].filter(Boolean);
  const dernier = comptes.pop();
  const liste = comptes.length ? `${comptes.join(', ')} et ${dernier}` : dernier;
  const approuves = parcours || maquettes ? ' approuvés' : '';
  const comptee = liste ? `${liste}${approuves}.` : '';
  const phrase = [nom, comptee].filter(Boolean).join('\u00a0: ');
  return { nom, comptee, phrase, fonctionnalites };
}

function lireLaSpec({ texte }) {
  const element = bouton('Lire la spec', {
    action: () =>
      montrer({
        titre: 'Spec',
        sousTitre: resumer(texte).nom,
        ample: true,
        contenu: [texteMisEnForme(texte)],
      }),
  });
  element.dataset.cle = 'lire-spec';
  return element;
}

// Un bouton qui agit sur l'atelier, désactivé avec sa raison quand il y en a une.
function agirSurLAtelier(etat, texte, action, envoyer, { principal, raison } = {}) {
  const element = quandEnvoyable(
    etat,
    bouton(texte, { principal, action: envoyer(() => agir({ action })) }),
  );
  element.dataset.cle = action;
  return raison ? indisponible(element, raison) : element;
}

const reprendre = (etat, envoyer, principal) =>
  agirSurLAtelier(etat, "Reprendre l'atelier", 'reprendre-atelier', envoyer, {
    principal,
    raison: etat.atelier.raison,
  });

// « Construire » : la construction lancée, la page montre la commande en cours.
const construire = (etat, envoyer) =>
  agirSurLAtelier(
    etat,
    'Construire',
    'construire',
    (lancer) =>
      envoyer(async () => {
        await lancer();
        location.hash = '#/en-cours';
      }),
    { principal: true, raison: etat.atelier.raison_construire },
  );

function arrete(etat, droite) {
  const { phases, phase, idee, cause, bloquee, limite, spec } = etat.atelier;
  let coupure = null;
  if (limite) coupure = rienNeReprend(finDeLimite(limite));
  else if (cause) {
    coupure = `La session s'est ${bloquee ? 'bloquée' : 'coupée'}\u00a0: ${sansPoint(cause)}.`;
  }
  const erreur = zoneErreur();
  const envoyer = envoyeur(droite, erreur);
  return [
    entete(
      'Atelier arrêté',
      pastille(`Phase ${phase}\u00a0: ${phases[phase - 1]}`, {
        variante: 'alerte',
      }),
    ),
    idee ? h('p', null, idee) : null,
    coupure ? h('p', null, coupure) : null,
    h(
      'p',
      { class: 'doux' },
      "Tes réponses sont gardées. L'atelier reprendra au début de cette phase. En attendant, il ne bloque pas les tickets.",
    ),
    erreur,
    h('div', { class: 'actions' }, reprendre(etat, envoyer, true), spec ? lireLaSpec(spec) : null),
  ];
}

// Une évolution n'a pas de construction : son ticket viendra la traiter.
const estUneEvolution = (spec) => spec.fichier.startsWith('evolution-');
const ticketDeSpec = (etat, spec) => ticketsDe(etat).find((t) => t.spec === spec.fichier);

function listeDes(fonctionnalites) {
  return h(
    'ul',
    { class: 'simple' },
    fonctionnalites.map((f) => h('li', null, f)),
  );
}

function evolutionValidee(etat, droite) {
  const { spec } = etat.atelier;
  const { nom, comptee, fonctionnalites } = resumer(spec.texte);
  const ticket = ticketDeSpec(etat, spec);
  const erreur = zoneErreur();
  const envoyer = envoyeur(droite, erreur);
  const actions = () => {
    if (!ticket) {
      return [
        agirSurLAtelier(etat, 'Créer le ticket', 'creer-le-ticket', envoyer, { principal: true }),
        lireLaSpec(spec),
        reprendre(etat, envoyer),
      ];
    }
    const voir = bouton('Voir le ticket', {
      principal: true,
      action: () => ouvrirTicket(etat, ticket.id),
    });
    voir.dataset.cle = 'voir-ticket';
    return [voir, lireLaSpec(spec)];
  };
  return [
    entete(
      nom || 'Spec validée',
      pastille(ticket ? `Ticket #${ticket.id} créé` : 'Spec validée', { variante: 'fait' }),
    ),
    comptee ? h('p', null, comptee) : null,
    listeDes(fonctionnalites),
    ticket
      ? null
      : h(
          'p',
          { class: 'doux' },
          'Le ticket sera ajouté à la fin de « Prêt » et traité comme les autres.',
        ),
    erreur,
    h('div', { class: 'actions' }, actions()),
  ];
}

function validee(etat, droite) {
  const { spec } = etat.atelier;
  const { phrase, fonctionnalites } = resumer(spec.texte);
  const erreur = zoneErreur();
  const envoyer = envoyeur(droite, erreur);
  return [
    entete('Spec validée', pastille('Prête à construire', { variante: 'fait' })),
    h('p', null, phrase),
    listeDes(fonctionnalites),
    h(
      'p',
      { class: 'doux' },
      'La construction avance seule. Kabiri te demandera de choisir les technologies, puis livrera la première version.',
    ),
    erreur,
    h(
      'div',
      { class: 'actions' },
      construire(etat, envoyer),
      lireLaSpec(spec),
      reprendre(etat, envoyer),
    ),
  ];
}

// Les questions posées, chacune construite une fois : la saisie y reste d'une lecture à l'autre.
const posees = new Map();
function laQuestion(etat, question) {
  let element = posees.get(question.id);
  if (!element) {
    element = h('div', null);
    const erreur = zoneErreur();
    const { titre, contenu, actions } = contenuDe(
      etat,
      question,
      envoyeur(element, erreur),
      libelleDEnvoi(question),
    );
    remplacer(
      element,
      question.outil === DEMANDER ? null : h('h3', null, titre),
      contenu,
      erreur,
      h('div', { class: 'actions' }, actions),
    );
    posees.set(question.id, element);
  }
  return element;
}

// La session travaille ou attend une réponse.
function enCours(etat, droite, questions) {
  const { phases, phase } = etat.atelier;
  const erreur = zoneErreur();
  const arreter = agirSurLAtelier(
    etat,
    "Arrêter l'atelier",
    'arreter-atelier',
    envoyeur(droite, erreur),
  );
  return [
    entete(phases[phase - 1], arreter),
    erreur,
    questions.length
      ? questions.map((q) => laQuestion(etat, q))
      : attente('Kabiri prépare la suite…'),
  ];
}

let deroule = null;
function leDeroule(etat) {
  if (!deroule) {
    const phases = h('aside', { class: 'carte', 'aria-label': 'Phases' });
    const droite = h('section', { class: 'carte dense' });
    const pile = h('div', { class: 'pile' }, droite);
    deroule = {
      element: h('div', { class: 'atelier' }, phases, pile),
      phases,
      pile,
      droite,
    };
  }
  const { element, phases, pile, droite } = deroule;
  const { atelier } = etat;
  const { valeur } = tauxUtilise();
  const { cout, tokens } = atelier;
  siChange(phases, [atelier.phase, atelier.validee, cout, tokens, valeur], () =>
    lesPhases(atelier),
  );

  const questions = (etat.kanban?.questions ?? []).filter((q) => q.activite === 'atelier');
  for (const id of posees.keys()) if (!questions.some((q) => q.id === id)) posees.delete(id);
  const evolution = atelier.validee && estUneEvolution(atelier.spec);
  let vue = enCours;
  if (evolution) vue = evolutionValidee;
  else if (atelier.validee) vue = validee;
  else if (atelier.etat === 'arrete') vue = arrete;
  const { phase, idee, cause, bloquee, limite, raison, raison_construire, spec } = atelier;
  siChange(
    droite,
    [
      vue.name,
      phase,
      questions.map((q) => q.id),
      idee,
      cause,
      bloquee,
      limite,
      raison,
      raison_construire,
      spec,
      evolution && ticketDeSpec(etat, spec)?.id,
      // Sans saisie à garder, la vue est refaite à l'arrêt de Kabiri.
      vue !== enCours && etat.arrete,
    ],
    () => vue(etat, droite, questions),
  );
  // Sous une évolution validée, l'atelier suivant peut déjà commencer.
  if (evolution) {
    placerLeFormulaire(pile);
    remplirLeFormulaire(etat, {
      changer: true,
      texteAide: "Une phrase suffit. L'atelier prépare une évolution dans sa propre spec.",
      principal: false,
    });
  } else {
    debut?.carte.remove();
  }
  // Pendant un envoi, les boutons restent tels quels.
  if (vue === enCours && !droite.querySelector('[aria-busy]')) {
    for (const b of droite.querySelectorAll('[data-envoi]')) b.disabled = etat.arrete;
  }
  return element;
}

export function vueAtelier(etat) {
  const { atelier } = etat;
  if (!atelier) return [];
  if (atelier.prise_en_charge) return [laPriseEnCharge(etat)];
  return [atelier.etat === 'aucun' && !atelier.validee ? leDebut(etat) : leDeroule(etat)];
}
