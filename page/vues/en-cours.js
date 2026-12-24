// V-006 — commande en cours : ce que la factory consigne dans suivi.json et tests.js.
import { barre, etapes, h, pastille } from '../composants.js';
import {
  COMMANDES,
  dateHeure,
  duree,
  montant,
  nombre,
  pourcentage,
  tokens,
} from '../format.js';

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
    ['Début', dateHeure(suivi.debut)],
    suivi.fin ? ['Fin', dateHeure(suivi.fin)] : null,
    ['Dernière mise à jour', dateHeure(suivi.mise_a_jour)],
    ['Messages', `${n.info} info · ${n.alerte} alertes · ${n.erreur} erreurs`],
    cout ? ['Coût estimé', `${prix(cout)} · ${tokens(totalTokens(cout))} tokens`] : null,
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
            [dateHeure(m.date), m.source, m.etape].filter(Boolean).join(' · '),
          ),
          h('div', { class: 'texte' }, m.texte),
        ),
      ),
    ),
  );
}

const secondes = (ms) => `${nombre(ms / 1000, 1)} s`;
const colonne = (texte) => h('th', { scope: 'col' }, texte);
// Une ligne qui sépare deux parties d'un tableau.
const section = (texte, colonnes) =>
  h('tr', { class: 'section' }, h('th', { colspan: colonnes, scope: 'colgroup' }, texte));
const tableau = (classe, tetes, lignes) =>
  h('table', { class: classe }, h('thead', null, h('tr', null, tetes)), h('tbody', null, lignes));

function dureeDesTests({ suites, hausses, lents }) {
  const premiere = suites[0];
  const derniere = suites[suites.length - 1];
  let phrase = `Dernière suite verte\u00a0: ${duree(derniere.duree * 1000)}`;
  if (derniere.tests) phrase += ` · ${derniere.tests} tests`;
  phrase += ` · ${dateHeure(derniere.date)}`;
  if (derniere.facteur >= 1.1) {
    phrase += ` · machine ${nombre(derniere.facteur, 1)} fois plus lente que d'habitude (${duree(derniere.corrigee * 1000)} à vitesse habituelle)`;
  }
  if (suites.length > 1 && premiere.corrigee) {
    const ecart = Math.round(((derniere.corrigee - premiere.corrigee) * 100) / premiere.corrigee);
    phrase += ` · ${ecart > 0 ? '+' : ''}${pourcentage(ecart)} depuis le ${dateHeure(premiere.date)}`;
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
  const ligne = (t) =>
    h(
      'tr',
      null,
      h('td', null, t.nom),
      h('td', null, t.avant == null ? '' : secondes(t.avant)),
      h('td', null, secondes(t.apres ?? t.duree)),
      h('td', { class: 'hausse' }, t.pct == null ? '' : `+${pourcentage(t.pct)}`),
    );
  return carte(
    tableau('couts durees', ['Test', 'Avant', 'Maintenant', 'Hausse'].map(colonne), [
      section('En hausse', 4),
      hausses.length
        ? hausses.map(ligne)
        : h(
            'tr',
            null,
            h('td', { class: 'vide', colspan: 4 }, "Aucun test n'a nettement ralenti."),
          ),
      autres.length ? [section('Les plus lents', 4), autres.map(ligne)] : null,
    ]),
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
  const rangee = (nom, cout, classe) =>
    h(
      'tr',
      { class: classe },
      h('td', null, nom),
      h('td', null, cout.appels),
      [cout.entree, cout.cache_ecriture, cout.cache_lecture, cout.sortie].map((v) =>
        h('td', { class: 'detail' }, tokens(v)),
      ),
      h('td', { class: 'court' }, tokens(totalTokens(cout))),
      h('td', { class: 'cout-fort' }, prix(cout)),
    );
  const avecCout = (liste = [], nom) =>
    liste
      .filter((x) => x.cout?.appels)
      .map((x) => rangee(nom(x), x.cout, x.statut === 'en-cours' ? 'en-cours' : null));
  const groupes = [
    ['Étapes', avecCout(suivi.etapes, (e) => e.titre)],
    ['Tâches', avecCout(suivi.taches, (t) => `${t.id} — ${t.titre}`)],
    ['Modèles', avecCout(suivi.modeles, (m) => m.modele)],
  ];
  return h(
    'section',
    null,
    titre('Coûts'),
    h(
      'div',
      { class: 'carte tableau' },
      tableau(
        'couts',
        COLONNES.map(([texte, classe]) => h('th', { class: classe, scope: 'col' }, texte)),
        [
          groupes.map(([nom, lignes]) => (lignes.length ? [section(nom, 8), lignes] : null)),
          rangee('Total de la commande', suivi.cout, 'total'),
        ],
      ),
      h(
        'p',
        { class: 'note' },
        `Prix estimés au tarif public de l'API${suivi.tarifs ? ` relevé le ${suivi.tarifs}` : ''}\u00a0; avec un abonnement, rien n'est facturé à l'appel.`,
      ),
    ),
  );
}

export function vueEnCours({ projet, suivi, tests, arrete }, redessiner) {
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
    tests?.suites?.length ? dureeDesTests(tests) : null,
    suivi.cout ? lesCouts(suivi) : null,
    h(
      'footer',
      null,
      h('span', { class: arrete ? 'point perdu' : 'point' }),
      `Mis à jour ${age < 60_000 ? "à l'instant" : `il y a ${duree(age)}`}`,
    ),
  ].filter(Boolean);
}
