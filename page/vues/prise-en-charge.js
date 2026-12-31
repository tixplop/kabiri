// V-003 — la carte d'un projet existant : prise en charge proposée, en cours ou interrompue.
import { bouton, chiffres, h, indisponible, zoneErreur } from '../composants.js';
import { agir } from '../donnees.js';
import { abreger, finDeLimite, pluriel, rienNeReprend } from '../format.js';
import { envoyeur } from './ticket.js';

const PROPOSEE = {
  titre: 'Prendre en charge ce projet ?',
  action: 'prendre-en-charge',
  bouton: 'Prendre en charge',
  // Pourquoi le bouton est inactif : pour un fichier, puis pour plusieurs.
  un: "n'est pas commité. Commite-le ou retire-le",
  plusieurs: 'ne sont pas commités. Commite-les ou retire-les',
};
const INTERROMPUE = {
  titre: 'Prise en charge interrompue',
  action: 'reprendre-la-prise-en-charge',
  bouton: 'Reprendre la prise en charge',
  un: 'est modifié. Commite-le ou annule son changement',
  plusieurs: 'sont modifiés. Commite-les ou annule leurs changements',
};

const carte = (...contenu) =>
  h('div', { class: 'etroit' }, h('section', { class: 'carte dense' }, contenu));

function carteEnCours() {
  const voir = bouton("Voir l'avancement", {
    principal: true,
    action: () => {
      location.hash = '#/en-cours';
    },
  });
  voir.dataset.cle = 'voir-avancement';
  const element = carte(
    h('h2', null, 'Prise en charge en cours'),
    h(
      'p',
      null,
      "Kabiri lit le code et lance les tests du projet. L'atelier s'ouvrira quand il aura fini.",
    ),
    h('div', { class: 'actions' }, h('div', null, voir)),
  );
  return { element, remplir: () => {} };
}

// La carte qui a un bouton à envoyer : ses nœuds restent d'une lecture à l'autre, le focus et le
// refus avec.
function carteAEnvoyer(textes) {
  const erreur = zoneErreur();
  const actions = h('div', { class: 'actions' });
  const faits = h('div', null);
  const dite = h('p', null);
  const proposee = textes === PROPOSEE;
  const element = carte(
    h('h2', null, textes.titre),
    proposee
      ? [
          h('p', { class: 'doux' }, 'Il contient du code que Kabiri ne connaît pas encore.'),
          faits,
          h(
            'p',
            null,
            "Kabiri lira le code, puis lancera l'installation et les tests du projet. Il ne modifiera pas tes fichiers.",
          ),
          h(
            'p',
            { class: 'doux' },
            'Il pourra te poser quelques questions. Ensuite, tu pourras demander des changements avec des tickets.',
          ),
        ]
      : [
          dite,
          h(
            'p',
            { class: 'doux' },
            "Ce qui est déjà fait est gardé. Kabiri reprendra là où il s'est arrêté.",
          ),
        ],
    erreur,
    actions,
  );
  let lu;
  const envoyer = envoyeur(
    element,
    erreur,
  )(async () => {
    await agir({ action: textes.action });
    // S'il n'y avait que les vérifications à refaire, l'état suivant s'affiche sur place.
    if (lu.atelier.prise_en_charge?.etat === 'en-cours') location.hash = '#/en-cours';
  });
  const agit = bouton(textes.bouton, { principal: true, action: envoyer });
  agit.dataset.cle = textes.action;

  let signature;
  // Le bouton avait le focus quand il a été désactivé : il le reprend, s'il n'est allé nulle part.
  let focusARendre = false;
  let avaitDesFichiers = false;
  function remplir(etat) {
    lu = etat;
    const { commits, fichiers_suivis, version, fichiers, raison, cause, limite } =
      etat.atelier.prise_en_charge;
    const nouvelle = JSON.stringify([
      commits,
      fichiers_suivis,
      version,
      fichiers,
      raison,
      cause,
      limite,
    ]);
    if (agit.hasAttribute('aria-busy')) return;
    focusARendre ||= document.activeElement === agit;
    if (nouvelle !== signature) {
      signature = nouvelle;
      dite.textContent = limite ? rienNeReprend(finDeLimite(limite)) : cause;
      faits.replaceChildren(
        chiffres([
          ['Commits', commits],
          ['Fichiers suivis par git', fichiers_suivis],
          ['Dernière version', version ?? 'aucune'],
        ]),
      );
      // Les fichiers réglés, un refus affiché n'a plus lieu d'être.
      if (avaitDesFichiers && !fichiers.length) erreur.textContent = '';
      avaitDesFichiers = fichiers.length > 0;
      agit.removeAttribute('aria-describedby');
      const nombre = fichiers.length;
      const pourquoi = nombre
        ? `${pluriel(nombre, 'fichier')} ${nombre > 1 ? textes.plusieurs : textes.un}\u00a0: le bouton redeviendra actif tout seul.`
        : raison;
      actions.replaceChildren(
        pourquoi ? indisponible(agit, pourquoi, abreger(fichiers)) : h('div', null, agit),
      );
    }
    agit.disabled = etat.arrete || Boolean(raison) || fichiers.length > 0;
    if (focusARendre && !agit.disabled) {
      if (document.activeElement === document.body) agit.focus({ preventScroll: true });
      focusARendre = false;
    }
  }
  return { element, remplir };
}

const CARTES = {
  proposee: () => carteAEnvoyer(PROPOSEE),
  'en-cours': carteEnCours,
  interrompue: () => carteAEnvoyer(INTERROMPUE),
};
// La carte de l'état affiché, refaite quand il change.
let affichee;

export function laPriseEnCharge(etat) {
  const { etat: nom } = etat.atelier.prise_en_charge;
  if (affichee?.nom !== nom) affichee = { nom, ...CARTES[nom]() };
  affichee.remplir(etat);
  return affichee.element;
}
