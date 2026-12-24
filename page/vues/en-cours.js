// V-006 — commande en cours : ce que la factory consigne dans suivi.json et tests.js.
import { barre, bouton, enTete, etapes, h, pastille, tableau } from '../composants.js';
import {
  COMMANDES,
  dateHeure,
  dateHeureSeconde,
  duree,
  montant,
  nombre,
  pourcentage,
  tokens,
} from '../format.js';
import { ouvrirNouveau } from './ticket.js';

const STATUTS = {
  'en-cours': ['En cours', 'information'],
  'en-attente': ['En attente de ta réponse', 'alerte'],
  terminé: ['Terminé', 'fait'],
  échec: ['Échec', 'erreur'],
  arrêté: ['Arrêté', 'neutre'],
};
const VARIANTES = { terminé: 'fait', échec: 'échec' };
const PHASES = ['développement', 'contrôles', 'relecture', 'commit'];
const MARQUES = { fait: '✓', bloquée: '!', 'à-faire': '○', 'en-cours': '•' };

// Choix gardés d'une lecture à l'autre.
let filtre = 'tout';
let faitesOuvertes = false;
// Les tests cochés pour les alléger.
const choisis = new Set();

const depuis = (debut, fin) => duree((fin ? Date.parse(fin) : Date.now()) - Date.parse(debut));
const totalTokens = (c) => c.entree + c.cache_ecriture + c.cache_lecture + c.sortie;
// « 1,90 $ », « 1,90 $ + » si des appels n'ont pas de tarif.
function prix(cout) {
  if (cout.appels > 0 && cout.sans_tarif >= cout.appels) return 'tarif manquant';
  return `${montant(cout.usd)}${cout.sans_tarif ? ' +' : ''}`;
}
const titre = (texte) => h('h2', null, texte);

function resume(suivi, projet) {
  const [statut, variante] = STATUTS[suivi.statut] ?? [suivi.statut, 'neutre'];
  const temps = suivi.fin
    ? `en ${depuis(suivi.debut, suivi.fin)}`
    : `depuis ${depuis(suivi.debut)}`;
  const cout = suivi.cout?.appels ? ` · environ ${prix(suivi.cout)}` : '';
  return h(
    'section',
    { class: 'carte' },
    h(
      'div',
      { class: 'entete' },
      h('h1', null, `${COMMANDES[suivi.commande] ?? suivi.commande} · ${projet}`),
      pastille(statut, { variante, pleine: true }),
    ),
    h(
      'div',
      { class: 'global' },
      h('span', { class: 'pct' }, pourcentage(suivi.progression)),
      h('span', { class: 'doux' }, temps + cout),
    ),
    barre(suivi.progression, {
      libelle: 'Progression de la commande',
      variante: VARIANTES[suivi.statut],
      grande: true,
      texte: '',
    }),
  );
}

const lesEtapes = (suivi) =>
  etapes(
    suivi.etapes.map((e) => ({
      titre: e.titre,
      etat: e.statut,
      detail: e.detail,
      droite: [e.total == null ? null : `${e.faits}/${e.total}`, e.debut && dureeDe(e)]
        .filter(Boolean)
        .join(' · '),
    })),
  );
// La durée d'une étape commencée : finie, ou en cours.
const dureeDe = (e) => (e.fin || e.statut === 'en-cours' ? depuis(e.debut, e.fin) : null);

function informations(suivi) {
  const { compteurs: n, cout, activite } = suivi;
  const lignes = [
    ['Début', dateHeureSeconde(suivi.debut)],
    suivi.fin ? ['Fin', dateHeureSeconde(suivi.fin)] : null,
    ['Dernière mise à jour', dateHeure(suivi.mise_a_jour)],
    ['Messages', `${n.info} info · ${n.alerte} alertes · ${n.erreur} erreurs`],
    cout
      ? [
          `Coût estimé${suivi.fin ? '' : ' à ce jour'}`,
          `${prix(cout)} · ${tokens(totalTokens(cout))} tokens`,
        ]
      : null,
    cout && !suivi.fin && cout.usd > 0 && suivi.progression >= 10 && suivi.progression < 100
      ? ['Projection à la fin', `environ ${montant((cout.usd * 100) / suivi.progression)}`]
      : null,
  ];
  return h(
    'section',
    { class: 'carte' },
    suivi.arguments ? h('p', { class: 'args' }, suivi.arguments) : null,
    h(
      'dl',
      { class: 'infos' },
      lignes
        .filter(Boolean)
        .map(([nom, valeur]) => h('div', null, h('dt', null, nom), h('dd', null, valeur))),
    ),
    activite && !suivi.fin
      ? h(
          'div',
          { class: 'bandeau' },
          `Surveillance (${dateHeure(activite.date)})\u00a0: ${activite.texte}`,
        )
      : null,
  );
}

function tacheActive(t) {
  const correction = t.phase === 'correction';
  const rang = correction ? 0 : PHASES.indexOf(t.phase);
  const signale = (attention, texte) => h('span', { class: attention ? 'attention' : null }, texte);
  const compteurs = [
    t.corrections
      ? signale(t.corrections >= 2, `Corrections\u00a0: ${t.corrections}/2`)
      : null,
    t.relances ? signale(true, `Relances\u00a0: ${t.relances}/1`) : null,
  ].filter(Boolean);
  return h(
    'div',
    { class: 'carte tache-active' },
    h(
      'div',
      { class: 'haut' },
      h('div', { class: 'titre' }, `${t.id} — ${t.titre}`),
      h(
        'div',
        { class: 'droite' },
        [
          pourcentage(t.progression),
          t.debut ? depuis(t.debut) : null,
          t.cout?.appels ? prix(t.cout) : null,
        ]
          .filter(Boolean)
          .join(' · '),
      ),
    ),
    t.detail ? h('div', { class: 'detail' }, t.detail) : null,
    barre(t.progression, {
      libelle: `Progression de ${t.id}`,
      variante: correction ? 'bloqué' : 'en-cours',
      texte: '',
    }),
    h(
      'div',
      { class: 'phases' },
      PHASES.map((phase, i) => {
        const actuelle = i === rang;
        let classe = i < rang ? 'phase passee' : 'phase';
        if (actuelle) classe = correction ? 'phase actuelle correction' : 'phase actuelle';
        const nom = actuelle && correction ? 'correction' : phase;
        return h(
          'span',
          { class: classe, 'aria-current': actuelle ? 'step' : null },
          nom[0].toUpperCase() + nom.slice(1),
        );
      }),
    ),
    compteurs.length
      ? h(
          'div',
          { class: 'compteurs-tache' },
          compteurs.map((c, i) => [i ? ' · ' : null, c]),
        )
      : null,
  );
}

function listeTaches(taches) {
  const droite = (t) => {
    const etat = {
      bloquée: 'bloquée',
      fait: t.debut && t.fin ? depuis(t.debut, t.fin) : 'faite',
    }[t.statut];
    return [
      etat ?? 'à faire',
      etat && t.corrections ? `${t.corrections} corr.` : null,
      t.cout?.appels ? prix(t.cout) : null,
    ]
      .filter(Boolean)
      .join(' · ');
  };
  return h(
    'ul',
    { class: 'liste-taches carte' },
    taches.map((t) =>
      h(
        'li',
        { class: t.statut },
        h('span', { class: 'marque' }, MARQUES[t.statut]),
        h('span', { class: 'id' }, t.id),
        h('span', { class: 'nom' }, t.titre),
        h('span', { class: 'droite' }, droite(t)),
      ),
    ),
  );
}

function lesTaches(taches) {
  const de = (statut) => taches.filter((t) => t.statut === statut);
  const groupes = [
    ['fait', 'faites'],
    ['en-cours', 'en cours'],
    ['bloquée', 'bloquées'],
    ['à-faire', 'à faire'],
  ].map(([statut, nom]) => ({ statut, nom, n: de(statut).length }));
  const autres = taches.filter((t) => t.statut === 'à-faire' || t.statut === 'bloquée');
  const faites = de('fait');
  return h(
    'section',
    null,
    titre('Tâches'),
    h(
      'div',
      { class: 'taches-resume' },
      groupes.map((g) => h('span', null, h('b', null, g.n), ` ${g.nom}`)),
    ),
    h(
      'div',
      {
        class: 'segments',
        role: 'img',
        'aria-label': `${groupes[0].n} faites, ${groupes[1].n} en cours, ${groupes[2].n} bloquées sur ${taches.length}`,
      },
      groupes.slice(0, 3).map((g) => {
        const part = h('div', { class: `seg-${g.statut}` });
        part.style.width = `${(g.n * 100) / taches.length}%`;
        return part;
      }),
    ),
    de('en-cours').map(tacheActive),
    autres.length ? listeTaches(autres) : null,
    faites.length
      ? h(
          'details',
          {
            class: 'faites',
            open: faitesOuvertes,
            on: {
              toggle: (e) => {
                faitesOuvertes = e.target.open;
              },
            },
          },
          h(
            'summary',
            { 'data-cle': 'faites' },
            `${faites.length} ${faites.length > 1 ? 'tâches faites' : 'tâche faite'}`,
          ),
          listeTaches(faites),
        )
      : null,
  );
}

function lesMessages(suivi, redessiner) {
  const { compteurs: n } = suivi;
  const choix = [
    ['tout', 'Tout'],
    ['info', `Info (${n.info})`],
    ['alerte', `Alertes (${n.alerte})`],
    ['erreur', `Erreurs (${n.erreur})`],
  ];
  const messages = suivi.messages
    .filter((m) => filtre === 'tout' || m.niveau === filtre)
    .reverse()
    .slice(0, 300);
  return h(
    'section',
    null,
    titre('Messages'),
    h(
      'div',
      { class: 'filtres' },
      choix.map(([niveau, nom]) =>
        h(
          'button',
          {
            type: 'button',
            'aria-pressed': String(filtre === niveau),
            'data-cle': `filtre-${niveau}`,
            on: {
              click: () => {
                filtre = niveau;
                redessiner();
              },
            },
          },
          nom,
        ),
      ),
    ),
    h(
      'ul',
      { class: 'messages' },
      messages.length ? null : h('li', { class: 'vide' }, 'Aucun message.'),
      messages.map((m) =>
        h(
          'li',
          { class: `msg ${m.niveau}` },
          h(
            'div',
            { class: 'meta' },
            [dateHeureSeconde(m.date), m.source, m.etape].filter(Boolean).join(' · '),
          ),
          h('div', { class: 'texte' }, m.texte),
        ),
      ),
    ),
  );
}

const secondes = (ms) => `${nombre(ms / 1000, 1)} s`;
// Une ligne qui sépare deux parties d'un tableau.
const section = (texte, colonnes) =>
  h('tr', { class: 'section' }, h('th', { colspan: colonnes, scope: 'colgroup' }, texte));
// Les tests cochés deviennent la demande d'un nouveau ticket.
function alleger(etat) {
  if (!choisis.size) {
    return h(
      'p',
      { class: 'note' },
      'Coche les tests à optimiser : «\u00a0Créer le ticket\u00a0» s\'affichera ici.',
    );
  }
  // `;` sépare des commandes dans la demande d'une session.
  const noms = [...choisis].map((n) => `« ${n.replace(/;/g, ',')} »`).join(', ');
  const creer = bouton('Créer le ticket', {
    principal: true,
    action: () => ouvrirNouveau(etat, `Alléger la suite : ${noms}`),
  });
  creer.dataset.cle = 'alleger';
  creer.disabled = etat.arrete;
  return h('div', { class: 'actions' }, creer);
}

function dureeDesTests(etat, redessiner) {
  const { suites, hausses, lents } = etat.tests;
  const premiere = suites[0];
  const derniere = suites[suites.length - 1];
  let phrase = `Dernière suite verte\u00a0: ${duree(derniere.duree * 1000)}`;
  if (derniere.tests) phrase += ` · ${derniere.tests} tests`;
  phrase += ` · ${dateHeureSeconde(derniere.date)}`;
  if (derniere.facteur >= 1.1) {
    phrase += ` · machine ${nombre(derniere.facteur, 1)} fois plus lente que d'habitude (${duree(derniere.corrigee * 1000)} à vitesse habituelle)`;
  }
  if (suites.length > 1 && premiere.corrigee) {
    const ecart = Math.round(((derniere.corrigee - premiere.corrigee) * 100) / premiere.corrigee);
    phrase += ` · ${ecart > 0 ? '+' : ''}${pourcentage(ecart)} depuis le ${new Date(premiere.date).toLocaleDateString('fr-FR')}`;
    if (derniere.tests && premiere.tests) {
      const de = derniere.tests - premiere.tests;
      phrase += ` (${de >= 0 ? '+' : ''}${de} tests)`;
    }
  }
  const carte = (...contenu) =>
    h(
      'section',
      null,
      titre('Durée des tests'),
      h('div', { class: 'carte tableau' }, h('p', null, phrase), ...contenu),
    );
  if (!derniere.tests) {
    return carte(
      h(
        'p',
        { class: 'note' },
        "Durée de chaque test inconnue\u00a0: les commandes de test n'écrivent pas de rapport JUnit dans .test-data/junit/.",
      ),
    );
  }
  const enHausse = new Set(hausses.map((t) => t.nom));
  const autres = lents.filter((t) => !enHausse.has(t.nom));
  const noms = new Set([...enHausse, ...autres.map((t) => t.nom)]);
  for (const n of choisis) if (!noms.has(n)) choisis.delete(n);
  const caseDe = (t) =>
    h(
      'label',
      null,
      h('input', {
        type: 'checkbox',
        checked: choisis.has(t.nom),
        'data-cle': `test-${t.nom}`,
        on: {
          change: (e) => {
            if (e.target.checked) choisis.add(t.nom);
            else choisis.delete(t.nom);
            redessiner();
          },
        },
      }),
      h('span', null, t.nom),
    );
  const ligne = (t) =>
    h(
      'tr',
      null,
      h('td', null, caseDe(t)),
      h('td', null, t.avant == null ? '' : secondes(t.avant)),
      h('td', null, secondes(t.apres ?? t.duree)),
      h('td', { class: 'hausse' }, t.pct == null ? '' : `+${pourcentage(t.pct)}`),
    );
  return carte(
    tableau(
      ['Test', 'Avant', 'Maintenant', 'Hausse'].map((t) => enTete(t)),
      [
        section('En hausse', 4),
        hausses.length
          ? hausses.map(ligne)
          : h(
              'tr',
              null,
              h('td', { class: 'vide', colspan: 4 }, "Aucun test n'a nettement ralenti."),
            ),
        autres.length ? [section('Les plus lents', 4), autres.map(ligne)] : null,
      ],
      'couts durees',
    ),
    h('div', { 'aria-live': 'polite' }, alleger(etat)),
    h(
      'p',
      { class: 'note' },
      "En hausse\u00a0: au moins 30\u00a0% et 0,3 s de plus que la durée habituelle du test (médiane des dernières suites vertes). La vitesse de la machine est corrigée d'après le ralentissement commun à tous les tests\u00a0: un ralentissement général du produit n'apparaît donc pas ici.",
    ),
  );
}

// Sur un écran étroit, les quatre colonnes de tokens se résument en une.
const COLONNES = [
  ['', null],
  ['Appels', null],
  ['Entrée', 'detail'],
  ['Cache écrit', 'detail'],
  ['Cache lu', 'detail'],
  ['Sortie', 'detail'],
  ['Tokens', 'court'],
  ['Prix', null],
];

function lesCouts(suivi) {
  const avecCout = (liste = [], nom) =>
    liste
      .filter((x) => x.cout?.appels)
      .map((x) => [nom(x), x.cout, x.statut === 'en-cours' ? 'en-cours' : null]);
  const groupes = [
    ['Étapes', avecCout(suivi.etapes, (e) => e.titre)],
    ['Tâches', avecCout(suivi.taches, (t) => `${t.id} — ${t.titre}`)],
    ['Modèles', avecCout(suivi.modeles, (m) => m.modele)],
  ];
  const max = Math.max(0, ...groupes.flatMap(([, lignes]) => lignes.map(([, c]) => c.usd)));
  // Sa part du plus gros coût, en barre.
  const part = (usd) => {
    const barreDe = h('span', { class: 'part', 'aria-hidden': 'true' });
    barreDe.style.width = `${Math.max(2, Math.round((usd * 40) / max))}px`;
    return barreDe;
  };
  const rangee = ([nom, cout, classe], avecPart) =>
    h(
      'tr',
      { class: classe },
      h('td', null, nom),
      h('td', null, cout.appels),
      [cout.entree, cout.cache_ecriture, cout.cache_lecture, cout.sortie].map((v) =>
        h('td', { class: 'detail' }, tokens(v)),
      ),
      h('td', { class: 'court' }, tokens(totalTokens(cout))),
      h('td', { class: 'cout-fort' }, avecPart && max ? part(cout.usd) : null, prix(cout)),
    );
  const corps = groupes.map(([nom, lignes], i) => {
    if (i && !lignes.length) return null;
    return [
      section(nom, 8),
      lignes.length
        ? lignes.map((l) => rangee(l, true))
        : h(
            'tr',
            null,
            h('td', { class: 'vide', colspan: 8 }, "Aucun appel compté pour l'instant."),
          ),
    ];
  });
  const hors = suivi.cout.usd - groupes[0][1].reduce((t, [, c]) => t + c.usd, 0);
  const note = [
    "Tokens des appels de la session Claude Code et de ses sous-agents, rattachés à l'étape et à la tâche en cours à leur heure",
    hors >= 0.01 ? ` (${montant(hors)} hors étapes)` : '',
    `. Prix estimés au tarif public de l'API${suivi.tarifs ? ` relevé le ${suivi.tarifs}` : ''}\u00a0; avec un abonnement, rien n'est facturé à l'appel.`,
    suivi.cout.sans_tarif
      ? ` « + » ou « tarif manquant » : ${suivi.cout.sans_tarif} appel(s) d'un modèle sans tarif, comptés en tokens seulement.`
      : '',
  ].join('');
  return h(
    'section',
    null,
    titre('Coûts'),
    h(
      'div',
      { class: 'carte tableau' },
      tableau(
        COLONNES.map(([texte, classe]) => enTete(texte, { classe })),
        [corps, rangee(['Total de la commande', suivi.cout, 'total'], false)],
        'couts',
      ),
      h('p', { class: 'note' }, note),
    ),
  );
}

// Une commande finie a ses coûts dans les statistiques.
const lienCouts = (suivi) =>
  h('p', null, h('a', { href: `#/d/${suivi.debut}` }, 'Détail des coûts de cette demande'));

export function vueEnCours(etat, redessiner) {
  const { projet, suivi, tests, arrete } = etat;
  if (!suivi) {
    return [
      h(
        'p',
        { class: 'vide' },
        "Aucune commande pour l'instant. Elle apparaîtra ici dès qu'un atelier, une construction ou un ticket démarre.",
      ),
    ];
  }
  const age = Date.now() - Date.parse(suivi.mise_a_jour);
  return [
    resume(suivi, projet.nom),
    titre('Étapes'),
    lesEtapes(suivi),
    titre('Informations'),
    informations(suivi),
    suivi.taches?.length ? lesTaches(suivi.taches) : null,
    lesMessages(suivi, redessiner),
    tests?.suites?.length ? dureeDesTests(etat, redessiner) : null,
    suivi.cout ? (suivi.fin ? lienCouts(suivi) : lesCouts(suivi)) : null,
    h(
      'footer',
      null,
      h('span', { class: arrete ? 'point perdu' : 'point' }),
      `Mis à jour ${age < 60_000 ? "à l'instant" : `il y a ${duree(age)}`}`,
    ),
  ].filter(Boolean);
}
