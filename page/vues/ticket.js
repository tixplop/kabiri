// V-010 — les panneaux des tickets : créer, lire, modifier, déplacer, supprimer ; bilan d'une
// demande faite et contenu d'une version. Repris de simple-factory.
import {
  ROLES,
  coutDe,
  demandesFaites,
  derniereVersion,
  grouper,
  mediane,
  somme,
  sommeDesCouts,
} from '../commandes.js';
import {
  analyseAPlier,
  avis,
  barre,
  bouton,
  champ,
  chargement,
  chiffres,
  choix,
  choixListe,
  h,
  indisponible,
  lignes,
  panneau,
  pastille,
  placerPile,
  repartition,
  texteDeCout,
  toastActif,
} from '../composants.js';
import { aCocher, phraseDAttente } from '../dependances.js';
import { agir, lireAnalyse } from '../donnees.js';
import {
  COMMANDES,
  STATUTS,
  abreger,
  duree,
  dureeActive,
  jour,
  montant,
  nombre,
  pluriel,
  prix,
  prixEtTokens,
  quand,
  sansPoint,
  tokensDits,
} from '../format.js';
import { lireValeur, parNom, remplir } from '../modeles.js';
import { ouvrirJournal } from './journal.js';
import { ouvrirQuestion, questionsDe, quandEnvoyable, resume } from './question.js';

export const REVUES = { revue: 'Revue', audit: 'Audit de sécurité' };
const perimetre = (p) =>
  ({ tout: 'tout le projet', 'non-livré': "ce qui n'est pas livré" })[p] ?? `depuis la ${p}`;

export function nomTicket(t) {
  if (t.type === 'livraison') return `Livraison${t.version ? ` ${t.version}` : ''}`;
  if (REVUES[t.type]) return `${REVUES[t.type]} : ${perimetre(t.perimetre)}`;
  return t.titre || t.texte;
}

// Un ticket clos par son analyse, jamais développé (REQ-082). La marque existe déjà avant, pendant
// l'analyse, dès la réponse de l'humain.
export const closSansDeveloppement = (t) =>
  t.statut === 'fait' && t.analyse?.rien_a_developper === true;

// La livraison qu'un rapport a renvoyée dans « À trier », sans échec ni pause.
export const reportee = (t) => /à corriger avant livraison/.test(t?.cause);
export const ticketsDe = (etat) => etat.kanban?.tickets ?? [];
export const colonneDe = (etat, statut) => ticketsDe(etat).filter((t) => t.statut === statut);
// Le ticket dont l'analyse est en cours ; il n'y en a qu'un à la fois.
export const analyseEnCours = (etat) =>
  colonneDe(etat, 'analyse').find((t) => t.analyse.etat === 'en-cours');
export const commandesDe = (etat) => etat.historique ?? [];
export const commandeDe = (etat, t) => commandesDe(etat).find((c) => c.id === t.commande);
const ticketDeCommande = (etat, c) => ticketsDe(etat).find((t) => t.commande === c.id);
export const texteCommande = (c) =>
  c.arguments || `${COMMANDES[c.commande]}${c.produit ? ` ${c.produit}` : ''}`;
// Une commande porte le titre de son ticket, sinon le texte de la demande.
export const nomCommande = (etat, c) => ticketDeCommande(etat, c)?.titre || texteCommande(c);

// Délai d'un ticket fait : dans la file, travail de la factory, et le reste.
export function delai(etat, c) {
  const t = ticketDeCommande(etat, c);
  if (!t?.pret || !t.pris || !t.fini) return null;
  const secondes = (de, a) => Math.max(0, (Date.parse(a) - Date.parse(de)) / 1000);
  const file = secondes(t.pret, t.pris);
  const total = secondes(t.pret, t.fini);
  return { file, travail: c.actif, reste: Math.max(0, total - file - c.actif), total };
}

// Un seul panneau à la fois : le suivant garde le bouton d'origine du précédent.
let courant = null;
// `ticket` : celui du panneau ; son analyse terminée se déplie à la fin.
export function montrer(contenu, ticket) {
  const origine = courant?.element.open ? courant.origine : undefined;
  // La pile des toasts sort de l'ancien panneau avant qu'il soit retiré.
  const actif = toastActif();
  placerPile(document.body);
  courant?.element.remove();
  courant = panneau(contenu);
  if (ticket?.analyse?.etat === 'terminée') {
    const lire = () => lireAnalyse(ticket.id);
    courant.element.append(
      analyseAPlier(closSansDeveloppement(ticket) ? () => lire().then(sansVerdict) : lire),
    );
  }
  courant.ouvrir(origine);
  actif?.focus();
  return courant;
}
// La ligne finale qui a clos le ticket ne se montre pas ; ailleurs dans le texte, elle reste.
const sansVerdict = ({ commit, texte }) => ({
  commit,
  texte: texte.replace(/(^|\n)VERDICT: rien-a-developper\s*$/, '$1'),
});
export const fermerPanneau = () => courant?.element.open && courant.fermer();

// Un envoi à la fois ; l'erreur s'affiche dans le panneau, qui reste ouvert. `attente` : le texte
// du bouton pendant l'envoi, s'il n'est pas celui de C-001.
export const envoyerDepuis = (cible) => (action, attente) => async (evenement) => {
  const p = cible();
  const boutons = [...p.element.querySelectorAll('button:not(:disabled, .toast)')];
  const repos = chargement(evenement.currentTarget, attente);
  for (const b of boutons) b.disabled = true;
  p.signaler('');
  try {
    await action();
    p.fermer?.();
  } catch (erreur) {
    p.signaler(erreur.message);
  }
  repos();
  for (const b of boutons) b.disabled = false;
};
// Un envoi depuis une vue : ses boutons en chargement, son refus dans `erreur`.
export const envoyeur = (element, erreur) =>
  envoyerDepuis(() => ({
    element,
    signaler: (message) => {
      erreur.textContent = message;
    },
  }));
export const envoyer = envoyerDepuis(() => courant);
export const envoi = (texte, action, principal = false) =>
  bouton(texte, { action: envoyer(action), principal });

const note = (texte) => h('p', { class: 'note' }, texte);
const SEVERITES_PASTILLES = { critique: 'erreur', majeure: 'alerte', mineure: 'information' };
export const severite = (s) =>
  pastille(s[0].toUpperCase() + s.slice(1), { variante: SEVERITES_PASTILLES[s] });
const titre2 = (texte) => h('h2', null, texte);
const bloque = (debut, cause) => (cause ? avis({ debut, texte: cause }) : null);

const TYPES_DE_TICKET = [
  ['demande', 'Demande', 'Ajouter, modifier ou corriger quelque chose.'],
  ['revue', 'Revue', "Qualité, stabilité et sécurité. Le code n'est pas modifié."],
  ['audit', 'Audit de sécurité', "Failles du code et des bibliothèques. Le code n'est pas modifié."],
  ['livraison', 'Livraison', 'Taguer une version et la pousser. Déjà rempli.'],
];
const options = (liste, coche) =>
  liste.map(([valeur, libelle, description]) => ({
    valeur,
    libelle,
    description,
    coche: valeur === coche,
  }));

export function ouvrirModele(etat, modele, avant) {
  if (modele === 'livraison') ouvrirLivraison(etat, null, avant);
  else if (modele === 'demande') ouvrirNouveau(etat);
  else ouvrirRevue(etat, modele, null, avant);
}

// Le choix du type remplace le panneau : le focus reste sur l'option choisie.
function typesDeTicket(etat, actuel) {
  const groupe = choix({
    legende: 'Type de ticket',
    options: options(TYPES_DE_TICKET, actuel),
    surChoix: (modele) => {
      ouvrirModele(etat, modele);
      // « Livraison » n'a pas de groupe « Type de ticket ».
      courant.element.querySelector(`input[value="${modele}"]`)?.focus();
    },
  });
  return groupe.element;
}

function ouLeMettre(etat, coche) {
  const groupe = choix({
    legende: 'Où le mettre ?',
    options: options(
      [
        ['trier', 'À trier', 'Tu décideras plus tard.'],
        ['bas', 'Prêt, en bas de la file', 'La factory le prendra à son tour.'],
        ['tete', 'Prêt, en tête', 'Le prochain pris par Kabiri.'],
      ],
      coche,
    ),
  });
  return {
    element: groupe.element,
    place() {
      const ou = groupe.valeur();
      return {
        statut: ou === 'trier' ? 'à-trier' : 'prêt',
        avant: ou === 'tete' ? (colonneDe(etat, 'prêt')[0]?.id ?? null) : null,
      };
    },
  };
}

export const EXEMPLE_TITRE = "Trouvé d'après la demande si tu le laisses vide";
const champTitre = (valeur) =>
  champ({
    libelle: 'Titre',
    valeur,
    max: 80,
    exemple: EXEMPLE_TITRE,
  });
const champDemande = (libelle, valeur, aide) =>
  champ({
    libelle,
    variante: 'zone',
    valeur,
    aide,
    max: 4000,
    exemple: 'Une phrase suffit : la factory écrit la spec.',
  });

const VARIANTES = { court: 'ligne', long: 'zone', nombre: 'ligne', date: 'date' };

// Ce qu'un modèle choisi montre dans « Nouveau ticket » (REQ-049) : un champ par paramètre, puis
// son texte à lire, suivi de la note `aide`.
function champsDuModele(modele, aide) {
  const champs = modele.parametres.map((parametre) => ({
    parametre,
    ...champ({
      libelle: parametre.nom,
      variante: VARIANTES[parametre.type],
      exemple: parametre.type === 'nombre' ? '12 ou -2,5' : null,
    }),
  }));
  return {
    elements: [
      ...champs.map((c) => c.element),
      h(
        'div',
        null,
        h('p', { class: 'lib' }, 'Texte du modèle'),
        h(
          'pre',
          { class: 'modele-texte' },
          modele.titre ? [h('b', null, modele.titre), '\n\n'] : null,
          modele.texte,
        ),
        note(aide()),
      ),
    ],
    // Le titre et le texte remplis ; `null` si un champ est en faute : chacun montre son message
    // et le premier a le focus.
    lire() {
      const valeurs = new Map();
      let fautif;
      for (const { parametre, saisie, montrer: dire } of champs) {
        const lu = lireValeur(parametre, saisie.value, saisie.validity.badInput);
        dire(lu.erreur);
        if (lu.erreur) fautif ??= saisie;
        else valeurs.set(parametre.nom, lu.valeur);
      }
      fautif?.focus();
      return fautif ? null : remplir(modele, valeurs);
    },
  };
}

// La liste « Modèle », qui remplace `libres`, les champs d'une demande sans modèle, par ceux du
// modèle choisi. Les modèles sont ceux lus à l'ouverture ; chacun garde ses champs, et sa saisie,
// tant que le panneau est ouvert. `choisi()` : les champs montrés, `undefined` sans modèle.
function choixDuModele(modeles, libres, aide) {
  const liste = champ({
    libelle: 'Modèle',
    variante: 'liste-large',
    options: [
      { valeur: '', libelle: 'Sans modèle' },
      ...modeles.map((m, i) => ({ valeur: i, libelle: m.nom })),
    ],
  });
  const prepares = new Map();
  let choisi;
  let montres = libres;
  liste.saisie.addEventListener('change', () => {
    const { value } = liste.saisie;
    if (value && !prepares.has(value)) prepares.set(value, champsDuModele(modeles[value], aide));
    choisi = prepares.get(value);
    for (const element of montres) element.remove();
    montres = choisi?.elements ?? libres;
    liste.element.after(...montres);
  });
  return { element: liste.element, choisi: () => choisi };
}

// `texte` : la demande déjà écrite. `surCree` : appelée une fois le ticket créé.
export function ouvrirNouveau(etat, texte = '', surCree) {
  const faites = demandesFaites(commandesDe(etat));
  const habituel = () =>
    faites.length
      ? ` Une demande coûte en général ${montant(mediane(faites.map((c) => c.usd)))} et ${dureeActive(mediane(faites.map((c) => c.actif)))} de travail.`
      : '';
  // Un nœud par champ qui la montre.
  const aide = () =>
    texteDeCout(
      () => `Si l'écran change, tu approuveras les maquettes avant tout code.${habituel()}`,
    );
  const demande = champDemande('Que veux-tu ?', texte, aide());
  const titre = champTitre('');
  const ou = ouLeMettre(etat, 'trier');
  const libres = [demande.element, titre.element];
  // Une demande déjà écrite ne prend pas de modèle.
  const { etat: lecture, modeles = [] } = (!texte && etat.modeles) || {};
  const modele = modeles.length ? choixDuModele(parNom(modeles), libres, aide) : null;
  const illisible =
    lecture === 'illisible'
      ? h(
          'p',
          { class: 'aide' },
          'Tes modèles ne peuvent pas être lus. Le détail est dans « Configuration ».',
        )
      : null;
  // Un champ du modèle en faute : rien n'est envoyé.
  const creer = bouton('Créer le ticket', {
    principal: true,
    action: (evenement) => {
      courant.signaler('');
      const choisi = modele?.choisi();
      const saisie = choisi
        ? choisi.lire()
        : { titre: titre.saisie.value, texte: demande.saisie.value };
      if (!saisie) return;
      envoyer(async () => {
        await agir({ action: 'creer', type: 'demande', ...saisie, ...ou.place() });
        surCree?.();
      })(evenement);
    },
  });
  montrer({
    titre: 'Nouveau ticket',
    contenu: [
      typesDeTicket(etat, 'demande'),
      illisible,
      modele?.element,
      ...libres,
      ou.element,
    ],
    actions: [creer],
  });
  demande.saisie.focus();
}

// Ticket né d'un constat : la demande est reprise du rapport.
export function ouvrirConstat(etat, rapport, constat) {
  const titre = champTitre(constat.demande.titre);
  const demande = champDemande('Demande', constat.demande.texte);
  const ou = ouLeMettre(etat, constat.severite === 'critique' ? 'tete' : 'trier');
  const revue = REVUES[rapport.type].toLowerCase();
  montrer({
    titre: 'Créer un ticket',
    sousTitre: `Depuis le constat ${constat.id}, ${revue} du ${jour(rapport.date).replace(/\.$/, '')}.`,
    contenu: [
      h(
        'div',
        { class: 'rang' },
        severite(constat.severite),
        h('span', { class: 'doux petit' }, constat.sujet),
      ),
      titre.element,
      demande.element,
      note('Repris du rapport. Tu peux tout changer.'),
      ou.element,
    ],
    actions: [
      envoi(
        'Créer le ticket',
        () =>
          agir({
            action: 'creer',
            type: 'demande',
            titre: titre.saisie.value,
            texte: demande.saisie.value,
            constat: { rapport: rapport.fichier, id: constat.id },
            ...ou.place(),
          }),
        true,
      ),
    ],
  });
}

// `t` : le ticket existant ; `avant` : la place dans « Prêt » après un glisser-déposer.
function ouvrirRevue(etat, type, t, avant) {
  const commandes = commandesDe(etat);
  const versions = [...new Set(commandes.map((c) => c.version).filter(Boolean))].reverse();
  const actuel = t ? t.perimetre : type === 'audit' ? 'tout' : 'non-livré';
  const depuisVersion = actuel.startsWith('v');
  if (depuisVersion && !versions.includes(actuel)) versions.unshift(actuel);
  const derniere = derniereVersion(commandes);
  const relu = choix({
    legende: 'Que faut-il relire ?',
    options: options(
      [
        ['tout', 'Tout le projet', 'Plus long et plus cher.'],
        [
          'non-livré',
          "Ce qui n'est pas encore livré",
          derniere
            ? `Le code changé depuis la ${derniere}. Rien de changé : tout le projet.`
            : 'Le code changé depuis la dernière version.',
        ],
        versions.length
          ? ['version', 'Depuis une version', 'Le code changé depuis celle que tu choisis.']
          : null,
      ].filter(Boolean),
      depuisVersion ? 'version' : actuel,
    ),
  });
  const liste = versions.length
    ? champ({
        libelle: 'Version',
        libelleCache: true,
        variante: 'liste',
        options: versions,
        valeur: depuisVersion ? actuel : versions[0],
      })
    : null;
  liste?.saisie.addEventListener('change', () => relu.cocher('version'));
  const lu = () => ({
    perimetre: relu.valeur() === 'version' ? liste.saisie.value : relu.valeur(),
  });
  const pose = avant !== undefined;
  const ou = t || pose ? null : ouLeMettre(etat, 'bas');
  const modifier = () => agir({ action: 'modifier', id: t.id, ...lu() });
  const creer = () =>
    agir({ action: 'creer', type, ...lu(), ...(pose ? { statut: 'prêt', avant } : ou.place()) });
  const passees = commandes.filter(
    (c) => c.commande === (type === 'audit' ? 'security' : 'review') && c.statut === 'terminé',
  );
  montrer({
    titre: t ? `${REVUES[type]} #${t.id}` : pose ? REVUES[type] : 'Nouveau ticket',
    sousTitre: t ? etatDe(t) : "Le résultat est un rapport, dans l'onglet Revues.",
    contenu: [
      bloque('Bloqué.', t?.cause),
      t || pose ? null : typesDeTicket(etat, type),
      relu.element,
      liste?.element,
      type === 'audit' ? note('Les bibliothèques sont toujours vérifiées en entier.') : null,
      ou?.element,
    ],
    actions: t
      ? [
          t.statut === 'à-trier' ? versPret(t, modifier) : null,
          envoi('Enregistrer', modifier, t.statut === 'prêt'),
          rangement(etat, t),
        ]
      : [envoi(pose ? 'Mettre dans Prêt' : 'Créer le ticket', creer, true)],
    pied: [
      passees.length
        ? note(
            texteDeCout(
              () =>
                `${type === 'audit' ? 'Un audit' : 'Une revue'} coûte en général ${montant(mediane(passees.map((c) => c.usd)))} et ${dureeActive(mediane(passees.map((c) => c.actif)))} (médiane sur ${passees.length}).`,
            ),
          )
        : null,
      note(
        'Verdict « à corriger avant livraison » : un ticket par constat à corriger est créé dans « À trier », et les livraisons de « Prêt » y reviennent juste après.',
      ),
    ],
  });
}

// Ce qui partirait avec une livraison placée au rang `fin` de « Prêt ».
function ceQuiPart(etat, fin) {
  const nom = (statut) => (t) => [nomTicket(t), statut];
  const demandes = (statut) => colonneDe(etat, statut).filter((t) => t.type === 'demande');
  const pret = colonneDe(etat, 'prêt').slice(0, fin);
  return [
    ...demandesFaites(commandesDe(etat))
      .filter((c) => !c.produit && !c.rienALivrer)
      .map((c) => [nomCommande(etat, c), 'fait']),
    ...demandes('en-cours').map(nom('en cours')),
    ...demandes('analyse').map(nom('en analyse')),
    ...pret.filter((t) => t.type === 'demande').map(nom('prêt')),
  ];
}

function ouvrirLivraison(etat, t, avant) {
  const derniere = derniereVersion(commandesDe(etat));
  const pret = colonneDe(etat, 'prêt');
  const rang = pret.findIndex((x) => x.id === (t?.statut === 'prêt' ? t.id : avant));
  const part = ceQuiPart(etat, rang < 0 ? pret.length : rang);
  const numero = choix({
    legende: 'Numéro de version',
    options: options(
      [
        [
          'auto',
          'Calculé par la factory',
          `D'après ce qui a changé${derniere ? ` depuis la ${derniere}` : ''} : correction, nouveauté ou rupture.`,
        ],
        ['autre', 'Autre numéro', derniere ? `Plus grand que ${derniere}.` : 'Au format v1.2.0.'],
      ],
      t?.version ? 'autre' : 'auto',
    ),
  });
  const saisie = champ({
    libelle: 'Numéro de version',
    libelleCache: true,
    valeur: t?.version ?? '',
    exemple: 'v1.2.0',
  });
  saisie.saisie.addEventListener('input', () => numero.cocher('autre'));
  const pousser = choix({
    type: 'checkbox',
    options: [
      {
        valeur: 'pousser',
        libelle: 'Pousser vers le dépôt distant',
        description: 'Décoché : le tag reste sur ce poste.',
        coche: !t?.local,
      },
    ],
  });
  const lu = () => {
    const autre = numero.valeur() === 'autre';
    const version = autre ? saisie.saisie.value.trim() : '';
    if (autre && !version) throw new Error('Écris le numéro de version.');
    return { version, local: !pousser.valeur() };
  };
  const enregistrer = async () => {
    const valeurs = lu();
    if (!t) {
      return agir({ action: 'creer', type: 'livraison', ...valeurs, statut: 'prêt', avant });
    }
    await agir({ action: 'modifier', id: t.id, ...valeurs });
    if (t.statut !== 'prêt') await agir({ action: 'deplacer', id: t.id, statut: 'prêt' });
  };
  montrer({
    titre: `Livraison${t ? ` #${t.id}` : ''}`,
    sousTitre:
      t?.statut === 'prêt'
        ? 'Dans « Prêt » : lancée quand elle arrive en tête.'
        : "Rien n'est encore lancé.",
    contenu: [
      bloque(
        reportee(t) ? 'Reportée.' : 'Bloquée.',
        t?.cause,
      ),
      titre2('Ce qui part'),
      part.length
        ? lignes(part)
        : h('p', { class: 'doux' }, "Rien de nouveau à livrer pour l'instant."),
      numero.element,
      saisie.element,
      pousser.element,
      note(
        'Au moment de livrer : tout est commité, suite complète et lint verts, puis tag et push. Un échec arrête la livraison et ramène le ticket dans « À trier » avec la cause.',
      ),
    ],
    actions: [
      envoi(t?.statut === 'prêt' ? 'Enregistrer' : 'Mettre dans Prêt', enregistrer, true),
      t ? rangement(etat, t) : null,
    ],
    pied: note(
      'Mettre ce ticket dans « Prêt » autorise la livraison. La factory ne le fait jamais seule.',
    ),
  });
}

const etatDe = (t) => (t.statut === 'prêt' ? `Prêt depuis le ${quand(t.pret)}` : 'À trier');

// Ce que le panneau d'un ticket de « À trier » dit de son travail dans la copie : le début de
// l'avis de sa cause, la phrase, puis sa suite, que Kabiri arrêté ne montre pas.
const TRAVAUX = {
  gardé: [
    'Bloqué.',
    'Son travail est gardé.',
    ' «\u00a0Mettre dans Prêt\u00a0» le reprend là où il en était.',
  ],
  fini: [
    'Pas encore dans le projet\u00a0:',
    'Le travail est fini et gardé.',
    ' «\u00a0Mettre dans Prêt\u00a0» réessaie de l\'amener dans le projet, sans le refaire. Si tu changes la demande, «\u00a0Repartir de zéro\u00a0» la refait avec ton nouveau texte.',
  ],
};
const travailDe = (t) => (t.statut === 'à-trier' ? TRAVAUX[t.travail] : undefined);

// Le travail gardé est effacé, et la saisie part dans le même envoi : tout est fait, ou rien.
function repartirDeZero(t, saisie) {
  const repartir = envoyer(() => agir({ action: 'repartir', ...saisie() }), 'Effacement…');
  const question = `Repartir de zéro pour le ticket #${t.id}\u00a0? Son travail gardé sera effacé pour toujours. Le ticket ira dans «\u00a0Prêt\u00a0» et sera refait depuis le projet à jour.`;
  return bouton('Repartir de zéro', { action: (e) => confirm(question) && repartir(e) });
}

// « Mettre dans Prêt » enregistre d'abord ce qui vient d'être saisi.
const versPret = (t, enregistrer) =>
  envoi(
    'Mettre dans Prêt',
    async () => {
      await enregistrer();
      await agir({ action: 'deplacer', id: t.id, statut: 'prêt' });
    },
    true,
  );

// Déplacements au clavier ou au doigt, sans glisser-déposer.
function rangement(etat, t) {
  const liste = colonneDe(etat, t.statut);
  const i = liste.findIndex((x) => x.id === t.id);
  const vers = (texte, statut, avant) =>
    envoi(texte, () => agir({ action: 'deplacer', id: t.id, statut, avant }));
  const pret = t.statut === 'prêt';
  const supprimer = envoyer(() => agir({ action: 'supprimer', id: t.id }));
  const confirmation = t.travail
    ? `Supprimer le ticket #${t.id}\u00a0? Son travail gardé sera effacé avec lui.`
    : `Supprimer le ticket #${t.id} ?`;
  return [
    pret && i > 0 ? vers('Monter', 'prêt', liste[i - 1].id) : null,
    pret && i < liste.length - 1 ? vers('Descendre', 'prêt', liste[i + 2]?.id ?? null) : null,
    pret ? vers('Remettre à trier', 'à-trier', null) : null,
    bouton('Supprimer', {
      action: (e) => confirm(confirmation) && supprimer(e),
    }),
  ];
}

function texteTicket(t) {
  // Dans « Analyse », « Développement » et une fois clos par son analyse, le titre est déjà celui
  // du panneau.
  const enTete = t.statut === 'analyse' || t.statut === 'en-cours' || closSansDeveloppement(t);
  const titre = t.titre && t.titre !== t.texte && !enTete;
  return [
    titre ? titre2(t.titre) : null,
    t.titre === t.texte ? null : h('p', { class: 'demande' }, t.texte || nomTicket(t)),
  ];
}

// Développé dans la copie, sa session se rouvre depuis elle ; entre apostrophes, le chemin reste un
// seul mot du shell.
function session(etat, t) {
  if (!t.session) return null;
  const copie = t.travail && etat.projet.copies[t.id];
  const dossier = copie ? `cd '${copie.replaceAll("'", "'\\''")}' && ` : '';
  return h(
    'p',
    { class: 'note' },
    "Sa session, pour voir ce qui s'est passé : ",
    h('code', null, `${dossier}claude --resume ${t.session}`),
  );
}

export const rapportDe = (etat, t) => etat.revues?.find((r) => r.fichier === t.rapport);

// Une revue faite se lit dans l'onglet Revues.
function ouvrirRapport(etat, t) {
  const rapport = rapportDe(etat, t);
  if (rapport) {
    location.hash = `#/revues/${encodeURIComponent(rapport.fichier)}`;
    return;
  }
  const nom = t.rapport ? ` : ${t.rapport}` : '';
  montrer({
    titre: `Ticket #${t.id}`,
    sousTitre: 'Fait',
    contenu: h('p', null, `Son rapport n'est plus dans .kabiri/reviews/${nom}.`),
  });
}

export function ouvrirTicket(etat, id) {
  const t = ticketsDe(etat).find((x) => x.id === id);
  if (!t) return;
  const titre = `Ticket #${t.id}`;
  if (t.statut === 'fait' && REVUES[t.type]) {
    ouvrirRapport(etat, t);
  } else if (closSansDeveloppement(t)) {
    ouvrirClos(t);
  } else if (t.statut === 'fait') {
    const commande = commandeDe(etat, t);
    if (commande) ouvrirBilan(etat, commande.id);
    else montrer({ titre, sousTitre: 'Fait', contenu: texteTicket(t) }, t);
  } else if (t.statut === 'en-cours') {
    ouvrirEnCours(etat, t);
  } else if (t.statut === 'analyse') {
    ouvrirEnAnalyse(etat, t);
  } else if (etat.arrete) {
    const [debut, garde] = travailDe(t) ?? [];
    const avant = debut && t.travail === 'fini' ? debut : 'Bloqué :';
    montrer({
      titre,
      sousTitre: t.statut === 'prêt' ? 'Prêt' : 'À trier',
      contenu: [
        texteTicket(t),
        t.cause ? h('p', { class: 'doux' }, `${avant} ${t.cause}`) : null,
        garde ? note(garde) : null,
        t.type === 'demande' ? dependDe(etat, t)?.element : null,
      ],
    }, t);
  } else if (t.type === 'livraison') {
    ouvrirLivraison(etat, t);
  } else if (REVUES[t.type]) {
    ouvrirRevue(etat, t.type, t);
  } else {
    ouvrirDemande(etat, t);
  }
}

// « Dépend de » (REQ-085) : la liste se corrige, sauf pendant l'analyse du ticket et Kabiri arrêté,
// qui ne montrent que les cochées ; `null` si Kabiri arrêté n'en a aucune. `saisie()`, absente quand
// elle ne se corrige pas : `depend_de` à envoyer, seulement si les cases ont changé depuis
// l'ouverture.
function dependDe(etat, t) {
  const enAnalyse = t.statut === 'analyse' && t.analyse.etat === 'en-cours';
  const fige = enAnalyse || etat.arrete;
  const cases = aCocher(ticketsDe(etat), t).filter((c) => !fige || c.coche);
  if (etat.arrete && !cases.length) return null;
  const groupe = choixListe({
    legende: 'Dépend de',
    aide: fige
      ? null
      : 'Ce ticket attend que les demandes cochées soient dans «\u00a0Fait\u00a0». L\'analyse les coche pour toi. Si tu changes la liste, elle n\'y touche plus.',
    suite:
      enAnalyse && !etat.arrete
        ? "Tu pourras corriger cette liste à la fin de l'analyse."
        : null,
    vide: fige ? null : 'Aucune autre demande à attendre.',
    options: cases.map(({ ticket, coche }) => ({
      valeur: ticket.id,
      libelle: `#${ticket.id} · ${nomTicket(ticket)}`,
      description: STATUTS[ticket.statut],
      coche,
      desactive: fige,
    })),
  });
  const ouverture = String(groupe.valeurs());
  return {
    element: groupe.element,
    saisie: fige
      ? null
      : () => {
          const valeurs = groupe.valeurs();
          return String(valeurs) === ouverture ? {} : { depend_de: valeurs.map(Number) };
        },
  };
}

function ouvrirDemande(etat, t) {
  const titre = champTitre(t.titre ?? '');
  const demande = champDemande('Demande', t.texte);
  const liste = dependDe(etat, t);
  const saisie = () => ({
    id: t.id,
    titre: titre.saisie.value,
    texte: demande.saisie.value,
    ...liste.saisie(),
  });
  const enregistrer = () => agir({ action: 'modifier', ...saisie() });
  const [debut = 'Bloqué.', garde, suite] = travailDe(t) ?? [];
  montrer({
    titre: `Ticket #${t.id}`,
    sousTitre: `${etatDe(t)} · créé le ${quand(t.cree)}`,
    contenu: [
      bloque(debut, t.cause),
      garde ? note(garde + suite) : null,
      titre.element,
      demande.element,
      liste.element,
    ],
    actions: [
      t.statut === 'à-trier' ? versPret(t, enregistrer) : null,
      envoi('Enregistrer', enregistrer, t.statut === 'prêt'),
      garde ? repartirDeZero(t, saisie) : null,
      rangement(etat, t),
    ],
    pied: t.cause || garde ? session(etat, t) : null,
  }, t);
}

// L'arrêt se confirme : le travail ne reprend pas là où il en était, et une analyse ne repart pas
// seule. `envoyerArret` envoie depuis le panneau ou depuis une vue, qui n'a pas de `consigne`.
export function arretDe(
  etat,
  t,
  envoyerArret = envoyer,
  consigne = ' Ferme ce panneau pour voir où il en est.',
) {
  const analyse = t.statut === 'analyse';
  const action = analyse ? 'arreter-l-analyse' : 'arreter-le-ticket';
  const arreter = envoyerArret(
    () =>
      agir({ action, id: t.id }).catch((erreur) => {
        // Kabiri ne parle pas du panneau, pour ce refus qui se lit aussi hors de lui.
        const sorti = `Le ticket #${t.id} n'est plus dans « Analyse » : rien n'a changé.`;
        if (erreur.message !== sorti) throw erreur;
        throw new Error(`${sorti}${consigne}`);
      }),
    'Arrêt en cours…',
  );
  const suite = analyse
    ? 'ne repartira pas seul. Kabiri continue avec les autres tickets.'
    : 'ne reprendra pas là où il en était. Les commits et les fichiers déjà modifiés restent.';
  const question =
    !analyse && t.travail
      ? `Arrêter le ticket #${t.id}\u00a0? Il ira dans «\u00a0À trier\u00a0» avec son travail gardé. Remis dans «\u00a0Prêt\u00a0», il reprendra là où il en était. Rien n'arrive dans le projet.`
      : `Arrêter le ticket #${t.id} ? Il ira dans «\u00a0À trier\u00a0» et ${suite}`;
  return quandEnvoyable(
    etat,
    bouton('Arrêter et remettre à trier', { action: (e) => confirm(question) && arreter(e) }),
  );
}

// « Lire le journal » ne sert que pendant que la session du ticket, ou de son analyse, tourne ;
// sinon sa raison, à écrire sous les boutons.
function journalDe(etat, t, ticketOuvert) {
  const analyse = t.statut === 'analyse';
  const element = bouton('Lire le journal', {
    action: () => ouvrirJournal(t.id, ticketOuvert(), analyse),
  });
  const tourne = analyse ? t.analyse.etat === 'en-cours' : etat.traitement?.sessions?.includes(t.id);
  if (tourne) return { element: quandEnvoyable(etat, element) };
  const raison = 'Le journal se lit seulement pendant que la session tourne.';
  return { element, raison: indisponible(element, raison).lastChild };
}

// Un bouton par question qui attend sur ce ticket, la première en principal.
export const reponsesDe = (etat, t) =>
  questionsDe(etat, t).map((q, i) => {
    const element = bouton(`Répondre : ${resume(q).slice(0, 60)}`, {
      principal: i === 0,
      action: () => ouvrirQuestion(etat, q),
    });
    element.dataset.cle = `repondre-${q.id}`;
    return quandEnvoyable(etat, element);
  });

// Le panneau d'un ticket pris par Kabiri : son titre, ou son numéro si le titre est trop long, et
// sa demande quand le panneau ne la dit pas déjà en entier.
function enTeteDe(t) {
  const long = nomTicket(t).length > 90;
  return {
    titre: long ? `Ticket #${t.id}` : nomTicket(t),
    demande: t.titre || long ? texteTicket(t) : null,
  };
}

// Le coût de l'analyse d'un ticket et ses tokens ; `null` s'il est inconnu.
export const coutDeLAnalyse = ({ analyse }) =>
  analyse?.cout != null ? { usd: analyse.cout, sans: 0, tokens: analyse.tokens } : null;
// La précision d'un chiffre : les tokens de ce coût, s'ils se disent, puis la suite.
export const precision = (cout, suite) =>
  [tokensDits(cout), suite].filter(Boolean).join(' · ');

const coutDAnalyse = (t) => {
  const cout = coutDeLAnalyse(t);
  return cout ? texteDeCout(() => `Coût de l'analyse : ${prixEtTokens(cout)}`) : null;
};
const etatDAnalyse = (texte, variante, t, suite) => [
  h(
    'div',
    { class: 'rang' },
    pastille(texte, { variante }),
    h('span', { class: 'doux petit' }, coutDAnalyse(t)),
  ),
  note(suite),
];

// Ce que montre le panneau d'un ticket de « Analyse », d'après l'état de son analyse.
const ANALYSES = {
  'en-cours': (t) =>
    etatDAnalyse(
      'Analyse en cours',
      'information',
      t,
      'Une session lit le code et prépare le développement, sans rien modifier.',
    ),
  terminée: (t, attente) => etatDAnalyse('Analyse terminée', 'fait', t, attente),
  échouée: (t, attente) => {
    const cout = coutDAnalyse(t);
    return [
      avis({
        debut: 'Analyse échouée.',
        texte: `${sansPoint(t.analyse.cause)}. Le ticket sera développé sans cette analyse.`,
      }),
      cout ? note(cout) : null,
      note(attente),
    ];
  },
  interrompue: () =>
    avis({
      debut: 'Analyse interrompue.',
      texte: 'Elle recommencera en premier, dans une nouvelle session.',
    }),
};

// Lecture seule : la demande, et où lire pourquoi il n'y a rien à développer.
function ouvrirClos(t) {
  const { titre, demande } = enTeteDe(t);
  const suite = note("L'analyse dit pourquoi, et s'il te reste quelque chose à faire.");
  montrer(
    { titre, sousTitre: `Ticket #${t.id} · Rien à développer`, contenu: [demande, suite] },
    t,
  );
}

// L'état de l'analyse et son arrêt ; seul « Dépend de » se modifie.
function ouvrirEnAnalyse(etat, t) {
  const { titre, demande } = enTeteDe(t);
  const liste = dependDe(etat, t);
  const enregistrer = () => {
    const saisie = liste.saisie();
    return saisie.depend_de && agir({ action: 'modifier', id: t.id, ...saisie });
  };
  const lecture = t.analyse.etat === 'terminée' ? null : journalDe(etat, t, () => ouvert);
  const ouvert = montrer(
    {
      titre,
      sousTitre: `Ticket #${t.id} · Analyse`,
      contenu: [
        demande,
        ANALYSES[t.analyse.etat](t, phraseDAttente(ticketsDe(etat), t)),
        liste?.element,
      ],
      actions: [
        reponsesDe(etat, t),
        liste?.saisie ? envoi('Enregistrer', enregistrer, true) : null,
        lecture?.element,
        arretDe(etat, t),
      ],
      pied: lecture?.raison,
    },
    t,
  );
}

// Lecture seule : le suivi de sa commande, tant qu'elle avance.
function ouvrirEnCours(etat, t) {
  const { suivi } = etat;
  const x = suivi && !suivi.fin && suivi.debut === t.commande ? suivi : null;
  const { titre, demande } = enTeteDe(t);
  const taches = (x?.taches ?? []).filter((q) => q.debut || q.statut !== 'fait');
  const statut = (q) =>
    q.statut === 'en-cours' && q.phase
      ? q.phase
      : { fait: 'faite', bloquée: 'bloquée', 'à-faire': 'à faire', 'en-cours': 'en cours' }[
          q.statut
        ];
  const avancement = x
    ? [
        barre(x.progression, { libelle: `Progression du ticket #${t.id}`, jauge: true }),
        chiffres([
          x.cout
            ? [
                'Coût',
                texteDeCout(() => prix(coutDe([x.cout]))),
                texteDeCout(() =>
                  precision(
                    coutDe([x.cout]),
                    x.progression >= 10 && x.progression < 100
                      ? `environ ${montant((x.cout.usd * 100) / x.progression)} à la fin`
                      : 'à ce jour',
                  ),
                ),
              ]
            : null,
          ['Depuis', duree(Date.now() - Date.parse(x.debut)), 'réponses attendues comprises'],
        ]),
        t.type === 'demande' && taches.length
          ? [
              titre2('Tâches de la factory'),
              lignes(taches.map((q) => [`${q.id} · ${q.titre}`, statut(q)])),
            ]
          : null,
      ]
    : h('p', { class: 'doux' }, 'Kabiri le reprendra en premier.');
  const lecture = journalDe(etat, t, () => ouvert);
  const ouvert = montrer({
    titre,
    sousTitre: `Ticket #${t.id} · pris le ${quand(t.pris)}`,
    contenu: [
      demande,
      avancement,
      bloque('Interrompu.', t.cause),
      session(etat, t),
    ],
    actions: [
      reponsesDe(etat, t),
      bouton('Voir la commande en cours', {
        action: () => {
          location.hash = `#/en-cours/${t.id}`;
        },
      }),
      lecture.element,
      arretDe(etat, t),
    ],
    pied: lecture.raison,
  }, t);
}

export const DELAIS = [
  ['Dans la file', 'file'],
  ['Travail de la factory', 'travail'],
  ['Tes réponses et pauses', 'reste'],
];

// Ce qu'un ticket fait dit de sa fusion avec le projet qui avait avancé ; rien sans fusion.
function fusionDe({ conflits }) {
  if (!conflits.length) return note('Fusionné avec les changements du projet, sans conflit.');
  const nommes = abreger(conflits);
  // « et N autres » suit le dernier nom sans virgule.
  const autres = nommes === conflits ? '' : ` ${nommes.pop()}`;
  return note(
    `Fusionné avec les changements du projet. Conflit résolu\u00a0: ${nommes.join(', ')}${autres}.`,
  );
}

export function ouvrirBilan(etat, id) {
  const c = commandesDe(etat).find((x) => x.id === id);
  if (!c) return;
  const faites = demandesFaites(commandesDe(etat));
  const rapport = (v, de) => {
    const m = mediane(faites.map(de));
    return m ? `${nombre(v / m, 1)} × la médiane` : '';
  };
  const t = ticketDeCommande(etat, c);
  const attente = delai(etat, c);
  // Le coût de chaque rôle, du plus cher au moins cher.
  const roles = [...grouper(c.agents, (a) => a.agent)]
    .map(([role, agents]) => [role, coutDe(agents)])
    .sort((a, b) => b[1].usd - a[1].usd);
  const nom = nomCommande(etat, c);
  const attendue = c.rienALivrer ? 'Rien à livrer' : 'pas encore livré';
  const corrections = (q) => (q.corrections ? `${q.corrections} corr. · ` : '');
  montrer({
    titre: nom.length > 90 ? `${nom.slice(0, 88)}…` : nom,
    sousTitre: `${t ? `Ticket #${t.id} · ` : ''}${c.produit ? `livré dans la ${c.produit}` : attendue}`,
    contenu: [
      nom !== texteCommande(c) || nom.length > 90
        ? h('p', { class: 'demande' }, texteCommande(c))
        : null,
      t?.fusion ? fusionDe(t.fusion) : null,
      chiffres([
        ['Coût', texteDeCout(() => prix(c)), precision(c, rapport(c.usd, (x) => x.usd))],
        ['Travail', dureeActive(c.actif), rapport(c.actif, (x) => x.actif)],
        c.taches.length
          ? [
              'Corrections',
              nombre(somme(c.taches, (q) => q.corrections)),
              `sur ${pluriel(c.taches.length, 'tâche')}`,
            ]
          : null,
        attente ? ['Délai', dureeActive(attente.total), 'de « Prêt » à « Fait »'] : null,
      ]),
      attente
        ? [
            titre2('Où passe le délai'),
            repartition(
              DELAIS.map(([nomDelai, cle]) => [nomDelai, attente[cle]]),
              dureeActive,
            ),
          ]
        : null,
      roles.length
        ? [
            titre2('Où passe le coût'),
            repartition(
              roles.map(([a, cout]) => [ROLES[a] ?? a, cout.usd]),
              (_, rang) => texteDeCout(() => prixEtTokens(roles[rang][1])),
              { tokens: true },
            ),
          ]
        : null,
      c.taches.length
        ? [
            titre2('Tâches'),
            lignes(
              c.taches.map((q) => [
                `${q.id} · ${q.titre}`,
                texteDeCout(() => `${corrections(q)}${prixEtTokens(q)}`),
              ]),
            ),
          ]
        : null,
    ],
    actions: [
      bouton('Voir tout le détail', {
        action: () => {
          location.hash = `#/d/${c.id}`;
        },
      }),
    ],
  }, t);
}

export function ouvrirVersion(etat, version) {
  const commandes = commandesDe(etat);
  const livrees = demandesFaites(commandes).filter((c) => c.produit === version);
  const livraison = commandes.find((c) => c.version === version);
  const cout = sommeDesCouts(livrees);
  montrer({
    titre: version,
    sousTitre: livraison ? `livrée le ${quand(livraison.fin)}` : null,
    contenu: [
      chiffres([
        [
          'Demandes',
          nombre(livrees.length),
          pluriel(
            somme(livrees, (c) => c.taches.length),
            'tâche',
          ),
        ],
        ['Coût', texteDeCout(() => prix(cout)), precision(cout, 'hors livraison')],
        ['Travail', dureeActive(somme(livrees, (c) => c.actif)), 'hors livraison'],
      ]),
      titre2('Demandes'),
      lignes(
        [...livrees]
          .reverse()
          .map((c) => [
            h('a', { href: `#/d/${c.id}`, class: 'extrait' }, nomCommande(etat, c)),
            texteDeCout(() => prixEtTokens(c)),
          ]),
      ),
    ],
  });
}
