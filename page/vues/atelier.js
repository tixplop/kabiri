// V-003 — Atelier : les spécifications trouvées, l'idée, puis les phases, les questions, les écrans
// et la spec validée.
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
import { montant, pluriel } from '../format.js';
import { contenuDe, DEMANDER, IMAGES, quandEnvoyable } from './question.js';
import { envoyerDepuis, montrer } from './ticket.js';

const IDEE_VIDE = 'Écris ton idée en une phrase avant de commencer.';

// Un envoi depuis la vue : ses boutons en chargement, son refus dans `erreur`.
const envoyeur = (element, erreur) =>
  envoyerDepuis(() => ({
    element,
    signaler: (message) => {
      erreur.textContent = message;
    },
  }));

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

// Sans atelier : le formulaire garde ses nœuds, la saisie avec.
let debut = null;
function leDebut(etat) {
  if (!debut) {
    const titre = h('h2', null);
    const idee = champ({ libelle: 'Ton idée', variante: 'zone' });
    idee.saisie.dataset.cle = 'idee';
    const erreur = zoneErreur();
    const actions = h('div', { class: 'actions' });
    const carte = h(
      'section',
      { class: 'carte dense' },
      titre,
      h(
        'p',
        { class: 'doux' },
        'Une phrase suffit. Kabiri te posera ensuite des questions, et tu trancheras chaque choix.',
      ),
      idee.element,
      erreur,
      actions,
    );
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
    const element = h(
      'div',
      { class: 'etroit' },
      h('div', { class: 'pile' }, trouvees, carte),
      rappel,
    );
    const specs = {
      trouvees,
      liste,
      actions: actionsSpecs,
      erreur: erreurSpecs,
    };
    debut = { element, titre, actions, commencer, rappel, specs };
  }
  const { element, titre, actions, commencer, rappel, specs } = debut;
  const trouvees = etat.atelier.specs;
  const changer = etat.projet.produit && !trouvees.length;
  titre.textContent = changer ? 'Que veux-tu changer ?' : 'Que veux-tu construire ?';
  rappel.hidden = etat.projet.produit || trouvees.length > 0;
  lesSpecs(etat, specs, trouvees);
  // Une seule action principale : « Construire », quand des spécifications attendent.
  commencer.classList.toggle('fort', !trouvees.length);
  if (!commencer.hasAttribute('aria-busy')) {
    const { raison } = etat.atelier;
    siChange(actions, raison, () => {
      commencer.removeAttribute('aria-describedby');
      return raison ? indisponible(commencer, raison) : commencer;
    });
    commencer.disabled = etat.arrete || Boolean(raison);
  }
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

function lesPhases({ phases, phase, validee, cout }) {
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
      : h('p', { class: 'note' }, `Coût estimé de l'atelier\u00a0: ${montant(cout)}`),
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
  return { nom, phrase, fonctionnalites };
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
  const { phases, phase, idee, cause, spec } = etat.atelier;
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
    cause ? h('p', null, `La session s'est coupée\u00a0: ${cause.replace(/[.\s]+$/, '')}.`) : null,
    h(
      'p',
      { class: 'doux' },
      "Tes réponses sont gardées. L'atelier reprendra au début de cette phase. En attendant, il ne bloque pas les tickets.",
    ),
    erreur,
    h('div', { class: 'actions' }, reprendre(etat, envoyer, true), spec ? lireLaSpec(spec) : null),
  ];
}

function validee(etat, droite) {
  const { spec } = etat.atelier;
  const { phrase, fonctionnalites } = resumer(spec.texte);
  // Une évolution n'a pas de construction : son ticket viendra la traiter.
  const produit = !spec.fichier.startsWith('evolution-');
  const erreur = zoneErreur();
  const envoyer = envoyeur(droite, erreur);
  return [
    entete('Spec validée', produit ? pastille('Prête à construire', { variante: 'fait' }) : null),
    h('p', null, phrase),
    h(
      'ul',
      { class: 'simple' },
      fonctionnalites.map((f) => h('li', null, f)),
    ),
    produit
      ? h(
          'p',
          { class: 'doux' },
          'La construction avance seule. Kabiri te demandera de choisir les technologies, puis livrera la version v0.1.0.',
        )
      : null,
    erreur,
    h(
      'div',
      { class: 'actions' },
      produit ? construire(etat, envoyer) : null,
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
    const plusieurs = question.outil === DEMANDER && question.entree.questions.length > 1;
    const { titre, contenu, actions } = contenuDe(
      etat,
      question,
      envoyeur(element, erreur),
      plusieurs ? 'Envoyer les réponses' : 'Envoyer la réponse',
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
    deroule = {
      element: h('div', { class: 'atelier' }, phases, droite),
      phases,
      droite,
    };
  }
  const { element, phases, droite } = deroule;
  const { atelier } = etat;
  siChange(phases, [atelier.phase, atelier.validee, atelier.cout], () => lesPhases(atelier));

  const questions = (etat.kanban?.questions ?? []).filter((q) => q.activite === 'atelier');
  for (const id of posees.keys()) if (!questions.some((q) => q.id === id)) posees.delete(id);
  let vue = enCours;
  if (atelier.validee) vue = validee;
  else if (atelier.etat === 'arrete') vue = arrete;
  const { phase, idee, cause, raison, raison_construire, spec } = atelier;
  siChange(
    droite,
    [
      vue.name,
      phase,
      questions.map((q) => q.id),
      idee,
      cause,
      raison,
      raison_construire,
      spec,
      // Sans saisie à garder, la vue est refaite à l'arrêt de Kabiri.
      vue !== enCours && etat.arrete,
    ],
    () => vue(etat, droite, questions),
  );
  // Pendant un envoi, les boutons restent tels quels.
  if (vue === enCours && !droite.querySelector('[aria-busy]')) {
    for (const b of droite.querySelectorAll('[data-envoi]')) b.disabled = etat.arrete;
  }
  return element;
}

export function vueAtelier(etat) {
  const { atelier } = etat;
  if (!atelier) return [];
  return [atelier.etat === 'aucun' && !atelier.validee ? leDebut(etat) : leDeroule(etat)];
}
