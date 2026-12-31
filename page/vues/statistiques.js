// V-008 — Statistiques : le coût et le temps des commandes passées, et le détail d'une demande ou
// d'une tâche. Repris de simple-factory.
import { ROLES, coutDe, grouper, mediane, parTache, somme, sommeDesCouts } from '../commandes.js';
import {
  bandes,
  champ,
  chiffres,
  enTete,
  graphique,
  h,
  repartition,
  tableau,
} from '../composants.js';
import {
  COMMANDES,
  caseTokens,
  dateEntiere,
  dureeActive,
  enEuros,
  eurosPourUnDollar,
  jourCourt,
  nTokens,
  nombre,
  pluriel,
  prix,
  prixEtTokens,
  quand,
  tauxUtilise,
  tokens,
  tokensDits,
  total,
} from '../format.js';
import { DELAIS, commandesDe, delai, precision, texteCommande as nom } from './ticket.js';

// Un coût cumulé, avec son « + ».
const cumul = (cout) => prix(cout, { ecrire: total });

const GROUPES = {
  demandes: ['build', 'improve'],
  release: ['release'],
  revues: ['review', 'security'],
  ideate: ['ideate'],
};
const ETAPES = {
  verifications: 'Pré-vérifications',
  specifier: 'Spécifier et planifier',
  stack: 'Validation de la stack',
  design: 'Design',
  plan: 'Plan des tâches',
  boucle: 'Réalisation des tâches',
  validation: 'Version et suite complète',
  fusion: 'Fusion',
  controles: 'Contrôles',
  suite: 'Suite complète',
  livraison: 'Tag et push',
  perimetre: 'Périmètre',
  revue: 'Revue',
  rapport: 'Rapport',
  bases: 'Bases de vulnérabilités',
  analyse: 'Analyse',
  probleme: 'Problème et survie',
  comportements: 'Comportements',
  contraintes: 'Contraintes',
  interface: 'Interface',
  relecture: 'Relecture',
  cloture: 'Clôture',
  reperage: 'Repérage',
  tests: 'Tests',
  exigences: 'Exigences',
  version: 'Version',
};
const PHASES = {
  développement: ['Développement', 'Reprise'],
  correction: ['Reprise', 'Reprise'],
  contrôles: ['Contrôles', 'Contrôles'],
  relecture: ['Relecture', 'Relecture'],
};

// « claude-opus-5-6 » se lit « Opus 5.6 ».
const modele = (m) =>
  m
    .replace(/^claude-/, '')
    .replace(/^\w/, (c) => c.toUpperCase())
    .replace(/-(\d)/, ' $1')
    .replace(/-(\d)/, '.$1');
// Les modèles de plus d'un appel, hors Haiku.
const principaux = (c) =>
  [...new Set(c.agents.filter((a) => a.appels > 1).map((a) => a.modele))]
    .filter((m) => !m.includes('haiku'))
    .sort()
    .map(modele);
const factory = (c) => c.factory?.join(' → ') || 'inconnue';
export const derniere = (c) => c.factory?.at(-1) ?? 'inconnue';

// Avec chaque commande, la paire de modèles en service à sa date.
export function preparer(commandes) {
  let paire = '';
  return commandes.map((c) => {
    const lus = principaux(c);
    // Une demande à un seul modèle garde la paire en service.
    if (lus.length > 1 || !paire) paire = lus.join(' + ');
    return { ...c, modeles: paire };
  });
}

const corrections = (c) => somme(c.taches, (t) => t.corrections);
const adresse = (c, tache) => `#/d/${c.id}${tache ? `/${tache.id}` : ''}`;
const aller = (vers) => () => {
  location.hash = vers;
};

// Les choix, gardés d'une lecture à l'autre.
const choisi = {
  per: '0',
  cmd: 'demandes',
  gran: 'demande',
  en: 'euros',
  q: '',
  tri: 'debut',
  sens: -1,
};

function filtrees(commandes) {
  const fin = commandes.length ? Date.parse(commandes.at(-1).fin) : 0;
  const cherche = choisi.q.toLowerCase();
  return commandes.filter((c) => {
    const texte = [nom(c), ...c.taches.map((t) => `${t.id} ${t.titre}`), factory(c), c.produit];
    return (
      (choisi.per === '0' || Date.parse(c.debut) >= fin - choisi.per * 86_400_000) &&
      (choisi.cmd === 'tout' || GROUPES[choisi.cmd].includes(c.commande)) &&
      texte.join(' ').toLowerCase().includes(cherche)
    );
  });
}

const FILTRES = [
  [
    'per',
    'Période',
    [
      ['7', '7 derniers jours'],
      ['14', '14 derniers jours'],
      ['0', 'Depuis le début'],
    ],
  ],
  [
    'cmd',
    'Commandes',
    [
      ['demandes', 'Demandes'],
      ['release', 'Livraisons'],
      ['revues', 'Revues'],
      ['ideate', 'Ateliers'],
      ['tout', 'Toutes'],
    ],
  ],
  [
    'gran',
    'Une barre par',
    [
      ['demande', 'demande'],
      ['jour', 'jour'],
      ['semaine', 'semaine'],
    ],
  ],
  [
    'en',
    'Coût en',
    [
      ['euros', 'euros'],
      ['tokens', 'tokens'],
    ],
  ],
];

// Les filtres gardent leur nœud d'une lecture à l'autre : saisie, focus et liste ouverte restent.
let filtres = null;
function lesFiltres(redessiner) {
  if (filtres) return filtres;
  const listes = FILTRES.map(([cle, libelle, options]) => {
    const liste = champ({ libelle, variante: 'liste', options: options.map(([, t]) => t) });
    liste.saisie.value = options.find(([v]) => v === choisi[cle])[1];
    liste.saisie.dataset.cle = `filtre-${cle}`;
    liste.saisie.addEventListener('change', () => {
      choisi[cle] = options.find(([, t]) => t === liste.saisie.value)[0];
      redessiner();
    });
    return liste.element;
  });
  const recherche = champ({
    libelle: 'Chercher une demande',
    libelleCache: true,
    variante: 'recherche',
    exemple: 'Mot, T-nnn, version…',
  });
  recherche.saisie.dataset.cle = 'recherche';
  recherche.saisie.addEventListener('input', () => {
    choisi.q = recherche.saisie.value;
    redessiner();
  });
  filtres = h('div', { class: 'filtres' }, listes, recherche.element);
  return filtres;
}

const delais = (etat, liste) => liste.map((c) => delai(etat, c)).filter(Boolean);

function lesChiffres(etat, liste) {
  const taches = somme(liste, (c) => c.taches.length);
  const cout = sommeDesCouts(liste);
  const attentes = delais(etat, liste);
  return chiffres(
    [
      [
        'Coût estimé',
        cumul(cout),
        precision(cout, `médiane ${total(mediane(liste.map((c) => c.usd)))} par demande`),
      ],
      [
        'Temps de travail',
        dureeActive(somme(liste, (c) => c.actif)),
        `médiane ${dureeActive(mediane(liste.map((c) => c.actif)))} par demande`,
      ],
      ['Demandes', nombre(liste.length), `${nombre(taches)} tâches livrées`],
      taches
        ? [
            'Coût complet par tâche',
            cumul(parTache(cout, taches)),
            precision(parTache(cout, taches), 'spécification et contrôles compris'),
          ]
        : null,
      taches
        ? [
            'Corrections par tâche',
            nombre(somme(liste, corrections) / taches, 2),
            'passes après relecture ou contrôle',
          ]
        : null,
      attentes.length
        ? [
            'De «\u00a0Prêt\u00a0» à «\u00a0Fait\u00a0»',
            dureeActive(mediane(attentes.map((d) => d.total))),
            "délai médian d'un ticket",
          ]
        : null,
    ],
    { carte: true },
  );
}

// Un point par demande, par jour ou par semaine.
function points(liste) {
  if (choisi.gran === 'demande') return liste.map((c) => ({ ...c, date: c.debut, commandes: [c] }));
  const groupes = grouper(liste, (c) => {
    const debut = new Date(c.debut);
    debut.setHours(0, 0, 0, 0);
    if (choisi.gran === 'semaine') debut.setDate(debut.getDate() - ((debut.getDay() + 6) % 7));
    return debut.toISOString();
  });
  return [...groupes].map(([date, commandes]) => ({
    ...sommeDesCouts(commandes),
    date,
    actif: somme(commandes, (c) => c.actif),
    commandes,
  }));
}

function bulle(point) {
  const { date, actif, commandes } = point;
  const seule = commandes.length === 1;
  const jourLong = new Date(date).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long' });
  const quandPoint =
    seule && choisi.gran === 'demande'
      ? quand(date)
      : `${choisi.gran === 'jour' ? '' : 'Semaine du '}${jourLong} · ${pluriel(commandes.length, 'demande')}`;
  const versions = [...new Set(commandes.flatMap((c) => c.factory ?? []))];
  const modeles = [...new Set(commandes.flatMap(principaux))];
  return [
    h('div', { class: 'doux' }, quandPoint),
    h(
      'div',
      null,
      h('b', null, cumul(point)),
      ' · ',
      tokensDits(point) ? [h('b', null, tokensDits(point)), ' · '] : null,
      h('b', null, dureeActive(actif)),
      ` · ${somme(commandes, (c) => c.taches.length)} tâches`,
    ),
    seule ? h('div', { class: 'extrait' }, nom(commandes[0])) : null,
    h('div', { class: 'doux' }, `Factory ${versions.join(', ')} · ${modeles.join(', ')}`),
  ].filter(Boolean);
}

const LEGENDE_A_PARTIR = 12;

function lesGraphiques(liste) {
  const P = points(liste);
  if (!P.length) return null;
  const tendance = choisi.gran === 'demande' && P.length >= LEGENDE_A_PARTIR;
  const largeur = Math.min(1360, document.documentElement.clientWidth) - 66;
  const enTokens = choisi.en === 'tokens';
  // Le coût d'une barre tel qu'il est lu, dans l'unité choisie.
  const coutLu = (p) => {
    if (!enTokens) return cumul(p);
    return p.tokens === null ? 'tokens inconnus' : nTokens(p.tokens);
  };
  // La médiane des valeurs connues, `null` s'il n'y en a aucune.
  const medianeConnue = (valeurs) => {
    const connues = valeurs.filter((v) => v !== null);
    return connues.length ? mediane(connues) : null;
  };
  const trace = (unite, valeur, titre, abreger = false) => [
    h('h3', null, `${titre} par ${choisi.gran}, en ${unite}`),
    graphique(
      P.map((p) => ({
        valeur: valeur(p),
        nom: `${jourCourt(p.date)} : ${coutLu(p)}, ${dureeActive(p.actif)}`,
        bulle: () => bulle(p),
        clic: p.commandes.length === 1 ? aller(adresse(p.commandes[0])) : null,
      })),
      {
        largeur,
        abreger,
        nom: `${titre} dans l'ordre des demandes ; mêmes valeurs dans la liste`,
        tendance: tendance
          ? P.map((_, i) => (i < 9 ? null : medianeConnue(P.slice(i - 9, i + 1).map(valeur))))
          : [],
      },
    ),
  ];
  const rangee = (nomRangee, valeurs, court) => ({
    nom: nomRangee,
    valeurs,
    court,
    bulle: (valeur, n) => [
      h('b', null, `${nomRangee} ${valeur}`),
      h('div', { class: 'doux' }, pluriel(n, choisi.gran)),
    ],
  });
  return h(
    'section',
    { class: 'carte graphiques' },
    tendance
      ? h(
          'div',
          { class: 'legende' },
          h('span', null, h('i', { class: 'demande-l' }), 'une demande'),
          h('span', null, h('i', { class: 'mediane-l' }), 'médiane des 10 dernières'),
        )
      : null,
    trace(choisi.en, (p) => (enTokens ? p.tokens : enEuros(p.usd)), 'Coût', enTokens),
    trace('heures', (p) => p.actif / 3600, 'Temps de travail'),
    bandes(
      P.map((p) => jourCourt(p.date)),
      [
        rangee(
          'Factory',
          P.map((p) => derniere(p.commandes.at(-1))),
          (v) => v,
        ),
        rangee(
          'Modèles',
          P.map((p) => p.commandes.at(-1).modeles || 'inconnus'),
          (v) => v.match(/[\d.]+/)?.[0] ?? '',
        ),
      ],
      { largeur, nom: 'Versions de la factory et modèles au fil des demandes' },
    ),
  );
}

const bloc = (titre, ...contenu) => h('section', null, h('h2', null, titre), ...contenu);

function blocDelai(etat, liste) {
  const attentes = delais(etat, liste);
  return bloc(
    'Où passe le délai',
    h(
      'div',
      { class: 'carte' },
      attentes.length
        ? [
            h(
              'p',
              { class: 'doux petit' },
              `Moyenne par ticket, de «\u00a0Prêt\u00a0» à «\u00a0Fait\u00a0», sur ${pluriel(attentes.length, 'ticket')}.`,
            ),
            repartition(
              DELAIS.map(([libelle, cle]) => [
                libelle,
                somme(attentes, (d) => d[cle]) / attentes.length,
              ]),
              dureeActive,
            ),
          ]
        : h(
            'p',
            { class: 'doux' },
            "Mesuré pour les demandes passées par le kanban : aucune n'est encore faite.",
          ),
    ),
  );
}

function blocVersions(liste) {
  const finies = liste.filter((c) => c.statut === 'terminé');
  const par = grouper(finies, (c) => c.produit || 'Pas encore livré');
  const rangee = ([version, commandes]) => {
    const n = somme(commandes, (c) => c.taches.length);
    const cout = sommeDesCouts(commandes);
    return h(
      'tr',
      null,
      h('td', { class: 'g' }, h('b', null, version)),
      h('td', null, commandes.length),
      h('td', null, n || '–'),
      h('td', null, dureeActive(somme(commandes, (c) => c.actif))),
      h('td', null, cumul(cout)),
      h('td', null, n ? cumul(parTache(cout, n)) : '–'),
      h('td', null, caseTokens(cout)),
    );
  };
  const tetes = [
    enTete('Version', { classe: 'g' }),
    ['Demandes', 'Tâches', 'Temps', 'Coût', 'Par tâche', 'Tokens'].map((t) => enTete(t)),
  ];
  const lignes = par.size
    ? [...par].reverse().map(rangee)
    : h('tr', null, h('td', { class: 'g doux', colspan: 7 }, 'Rien de terminé sur cette période.'));
  return bloc(
    'Par version du produit',
    h('div', { class: 'carte defile' }, tableau(tetes, lignes)),
  );
}

const TRIS = {
  debut: (c) => Date.parse(c.debut),
  taches: (c) => c.taches.length,
  actif: (c) => c.actif,
  usd: (c) => c.usd,
  tokens: (c) => c.tokens,
};
const ligneCliquable = (vers, ...cellules) =>
  h('tr', { class: 'lien', on: { click: aller(vers) } }, cellules);

function tableDemandes(liste, redessiner) {
  const tri = TRIS[choisi.tri];
  const triees = [...liste].sort((a, b) => (tri(a) - tri(b)) * choisi.sens);
  const colonne = (cle, texte, classe) =>
    enTete(texte, {
      classe,
      cle: `tri-${cle}`,
      sens: choisi.tri === cle ? (choisi.sens > 0 ? 'ascending' : 'descending') : null,
      trier: () => {
        if (choisi.tri === cle) choisi.sens *= -1;
        else Object.assign(choisi, { tri: cle, sens: -1 });
        redessiner();
      },
    });
  const tetes = [
    colonne('debut', 'Date', 'g'),
    enTete('Demande', { classe: 'g' }),
    colonne('taches', 'Tâches'),
    colonne('actif', 'Temps'),
    colonne('usd', 'Coût'),
    colonne('tokens', 'Tokens'),
    ['Livrée dans', 'Factory', 'Modèles'].map((t) => enTete(t, { classe: 'g' })),
  ];
  const rangee = (c) =>
    ligneCliquable(
      adresse(c),
      h('td', { class: 'g doux' }, jourCourt(c.debut)),
      h(
        'td',
        { class: 'g large' },
        h('a', { href: adresse(c), class: 'extrait' }, nom(c)),
        c.statut === 'terminé'
          ? null
          : h('span', { class: 'petit inacheve' }, c.statut === 'arrêté' ? 'Arrêtée' : 'Échec'),
      ),
      h('td', null, c.taches.length || '–'),
      h('td', null, dureeActive(c.actif)),
      h('td', null, prix(c)),
      h('td', null, caseTokens(c)),
      h('td', { class: 'g' }, c.produit || '–'),
      h('td', { class: 'g' }, factory(c)),
      h(
        'td',
        { class: 'g' },
        principaux(c).map((m) => h('div', null, m)),
      ),
    );
  const lignes = triees.length
    ? triees.map(rangee)
    : h('tr', null, h('td', { class: 'g doux', colspan: 9 }, 'Aucune demande ne correspond.'));
  return h('div', { class: 'carte defile' }, tableau(tetes, lignes));
}

function liste(etat, commandes, redessiner) {
  const choisies = filtrees(commandes);
  const sansTarif = commandes.some((c) => c.sans);
  return [
    lesFiltres(redessiner),
    lesChiffres(etat, choisies),
    lesGraphiques(choisies),
    choisi.cmd === 'demandes'
      ? h('div', { class: 'duo' }, blocDelai(etat, choisies), blocVersions(choisies))
      : null,
    h('h2', null, 'Demandes'),
    tableDemandes(choisies, redessiner),
    h(
      'p',
      { class: 'note' },
      `Coût : tokens au tarif public de l'API, convertis en euros au taux de ${eurosPourUnDollar()} (${dateEntiere(tauxUtilise().date)}). Avec un abonnement, rien n'est facturé à l'appel. Tokens : la lecture du cache en fait la plus grande part, mais coûte peu. Temps de travail : pauses de plus de 15 minutes entre deux appels exclues, donc sans l'attente de tes réponses.${sansTarif ? ' « + » : des appels d\u2019un modèle sans tarif, non comptés dans le prix.' : ''}`,
    ),
  ].filter(Boolean);
}

export function vueStatistiques(etat, redessiner) {
  const commandes = preparer(commandesDe(etat));
  if (commandes.length) return liste(etat, commandes, redessiner);
  return [
    h(
      'p',
      { class: 'doux' },
      "Aucune commande terminée pour l'instant : chacune s'ajoute ici à sa fin.",
    ),
  ];
}

const TOUTES = '#/statistiques';
const fil = (...contenu) => h('div', { class: 'fil' }, ...contenu);
const introuvable = (texte) => [
  fil(h('a', { href: TOUTES }, '← Toutes les demandes')),
  h('p', null, texte),
];

// Par son début ; à défaut, la commande qui couvrait cette heure.
const trouver = (commandes, id) =>
  commandes.find((c) => c.id === id) ??
  commandes.find((c) => c.debut <= id && id < c.fin);

const ecart = (v, m) =>
  v > m * 1.1 || v < m * 0.9 ? `${nombre(v / m, 1)} × la médiane` : 'proche de la médiane';

const fiche = (paires) => chiffres(paires, { carte: true });

function tableAgents(agents) {
  const colonnes = ['appels', 'entree', 'cache_ecriture', 'cache_lecture', 'sortie', 'usd'];
  const totaux = {
    ...Object.fromEntries(colonnes.map((k) => [k, somme(agents, (a) => a[k])])),
    sans_tarif: somme(agents, (a) => a.sans_tarif ?? 0),
  };
  const rangee = (role, m, a, classe) => {
    const cout = coutDe([a]);
    return h(
      'tr',
      { class: classe },
      h('td', { class: 'g' }, role),
      h('td', { class: 'g' }, m),
      h('td', null, nombre(a.appels)),
      h('td', null, tokens(a.entree + a.cache_ecriture)),
      h('td', null, tokens(a.cache_lecture)),
      h('td', null, tokens(a.sortie)),
      h('td', null, cumul(cout)),
      h('td', null, caseTokens(cout)),
    );
  };
  const tetes = [
    enTete('Agent', { classe: 'g' }),
    enTete('Modèle', { classe: 'g' }),
    ['Appels', 'Entrée et cache écrit', 'Cache lu', 'Sortie', 'Coût', 'Tokens'].map((t) =>
      enTete(t),
    ),
  ];
  const lignes = [...agents]
    .sort((a, b) => b.usd - a.usd)
    .map((a) => rangee(ROLES[a.agent] ?? a.agent, modele(a.modele), a));
  return h(
    'div',
    { class: 'carte defile' },
    tableau(tetes, [lignes, rangee('Total', '', totaux, 'total')]),
  );
}

function tableTaches(c) {
  const tetes = [
    enTete('Tâche', { classe: 'g' }),
    enTete('', { classe: 'g' }),
    ['Corrections', 'Temps', 'Coût', 'Tokens'].map((t) => enTete(t)),
  ];
  const rangee = (t) =>
    ligneCliquable(
      adresse(c, t),
      h('td', { class: 'g doux' }, t.id),
      h('td', { class: 'g large' }, h('a', { href: adresse(c, t) }, t.titre)),
      h('td', null, t.corrections || '–'),
      h('td', null, dureeActive(t.actif)),
      h('td', null, prix(t)),
      h('td', null, caseTokens(t)),
    );
  const deTout = sommeDesCouts(c.taches);
  const totalDes = h(
    'tr',
    { class: 'total' },
    h('td', { class: 'g', colspan: 3 }, 'Total des tâches'),
    h('td', null, dureeActive(somme(c.taches, (t) => t.actif))),
    h('td', null, cumul(deTout)),
    h('td', null, caseTokens(deTout)),
  );
  return h('div', { class: 'carte defile' }, tableau(tetes, [c.taches.map(rangee), totalDes]));
}

// Le coût d'une étape ou d'une phase ; ses tokens manquent aux lignes d'avant.
const coutDeLaPart = ({ usd, tokens }) => ({ usd, sans: 0, tokens });

// La répartition d'un coût : des lignes [nom, coût, durée], chacune avec ses tokens.
const repartitionDuCout = (lignes) =>
  repartition(
    lignes.map(([n, cout, duree]) => [n, cout.usd, duree]),
    (_, rang) => prixEtTokens(lignes[rang][1], { ecrire: total }),
    { tokens: true },
  );

function coutParEtape(c) {
  const etapes = c.etapes ?? [];
  const montrees = etapes.filter((e) => e.usd > 0.005);
  if (!montrees.length) return null;
  const lignes = montrees.map((e) => [ETAPES[e.id] ?? e.id, coutDeLaPart(e), dureeActive(e.actif)]);
  const dites = sommeDesCouts(montrees.map(coutDeLaPart));
  const reste = c.usd - dites.usd;
  if (reste > 0.02) {
    // Le reste comprend les étapes trop petites pour être montrées : une seule sans tokens, et
    // les siens sont inconnus.
    const connus = c.tokens != null && sommeDesCouts(etapes.map(coutDeLaPart)).tokens != null;
    const restants = connus ? c.tokens - dites.tokens : null;
    lignes.push(['Hors étapes', coutDeLaPart({ usd: reste, tokens: restants }), '']);
  }
  return [
    h('h2', null, 'Où passe le coût'),
    h('div', { class: 'carte' }, repartitionDuCout(lignes)),
  ];
}

function demande(commandes, c) {
  const soeurs = commandes.filter((x) => x.commande === c.commande);
  const rang = soeurs.indexOf(c);
  const voisine = (d, texte) =>
    soeurs[rang + d] ? h('a', { href: adresse(soeurs[rang + d]) }, texte) : null;
  const passees = corrections(c);
  const attente = (Date.parse(c.fin) - Date.parse(c.debut)) / 1000 - c.actif;
  const statut = { échec: 'en échec', arrêté: 'arrêtée' }[c.statut] ?? 'terminée';
  let livraison = null;
  if (c.produit) livraison = `${c.version ? 'a livré ' : 'livrée dans '}${c.produit}`;
  else if (c.commande === 'improve') {
    livraison = c.rienALivrer ? 'Rien à livrer' : 'pas encore livrée';
  }
  return [
    fil(
      h('a', { href: TOUTES }, '← Toutes les demandes'),
      h('span', null, voisine(-1, '← Précédente'), '  ', voisine(1, 'Suivante →')),
    ),
    h('div', { class: 'doux' }, `${COMMANDES[c.commande]} du ${quand(c.debut)} · ${statut}`),
    h('h1', { class: nom(c).length > 160 ? 'demande longue' : 'demande' }, nom(c)),
    h(
      'p',
      { class: 'versions' },
      h('span', null, h('b', null, `Factory ${factory(c)}`)),
      livraison ? h('span', null, livraison) : null,
    ),
    fiche([
      ['Coût estimé', prix(c), precision(c, ecart(c.usd, mediane(soeurs.map((x) => x.usd))))],
      ['Temps de travail', dureeActive(c.actif), ecart(c.actif, mediane(soeurs.map((x) => x.actif)))],
      [
        'Durée totale',
        dureeActive(attente + c.actif),
        attente > 600 ? `dont ${dureeActive(attente)} d'attente` : 'sans longue pause',
      ],
      c.taches.length
        ? ['Tâches', c.taches.length, `${passees} correction${passees > 1 ? 's' : ''}`]
        : null,
    ]),
    h('h2', null, 'Agents et modèles'),
    tableAgents(c.agents),
    c.taches.length ? [h('h2', null, 'Tâches'), tableTaches(c)] : null,
    coutParEtape(c),
  ];
}

function tache(commandes, c, id) {
  const i = c.taches.findIndex((t) => t.id === id);
  if (i < 0) return introuvable("Tâche introuvable dans l'historique.");
  const t = c.taches[i];
  const toutes = commandes.flatMap((x) => x.taches);
  const voisine = (d, texte) => {
    const v = c.taches[i + d];
    return v ? h('a', { href: adresse(c, v) }, texte(v.id)) : null;
  };
  const jourDe = new Date(c.debut).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long' });
  const vues = {};
  const deroulement = (t.phases ?? []).map((p) => {
    vues[p.phase] = (vues[p.phase] ?? 0) + 1;
    const n = vues[p.phase];
    const [premiere, suivante] = PHASES[p.phase] ?? [p.phase, p.phase];
    const libelle = n === 1 ? premiere : `${suivante} ${p.phase === 'développement' ? n - 1 : n}`;
    return [libelle, coutDeLaPart(p), dureeActive(p.duree)];
  });
  return [
    fil(
      h(
        'span',
        null,
        h('a', { href: TOUTES }, 'Demandes'),
        ' / ',
        h('a', { href: adresse(c) }, `Demande du ${jourDe}`),
        ` / ${t.id}`,
      ),
      h(
        'span',
        null,
        voisine(-1, (v) => `← ${v}`),
        '  ',
        voisine(1, (v) => `${v} →`),
      ),
    ),
    h('h1', null, `${t.id} — ${t.titre}`),
    h(
      'p',
      { class: 'versions' },
      t.statut === 'fait'
        ? h('span', null, `terminée le ${quand(t.fin)}`)
        : h('span', { class: 'inacheve' }, t.statut === 'bloquée' ? 'bloquée' : 'non terminée'),
      t.commit ? h('span', null, 'commit ', h('code', null, t.commit)) : null,
    ),
    fiche([
      ['Coût estimé', prix(t), precision(t, ecart(t.usd, mediane(toutes.map((x) => x.usd))))],
      ['Temps de travail', dureeActive(t.actif), ecart(t.actif, mediane(toutes.map((x) => x.actif)))],
      ['Corrections', t.corrections, 'passes après relecture ou contrôle'],
      ['Part de la demande', `${nombre((t.usd / c.usd) * 100)}\u00a0%`, 'du coût total'],
    ]),
    h('h2', null, 'Agents et modèles'),
    tableAgents(t.agents),
    h('h2', null, 'Déroulement'),
    deroulement.length
      ? h('div', { class: 'carte' }, repartitionDuCout(deroulement))
      : h('p', { class: 'doux' }, 'Phases non enregistrées par cette version de la factory.'),
  ];
}

// `#/d/<début>` et `#/d/<début>/<tâche>`.
export function vueDetail(etat, _, [id, idTache]) {
  const commandes = preparer(commandesDe(etat));
  const c = trouver(commandes, id);
  if (!c) {
    return introuvable(
      idTache ? "Tâche introuvable dans l'historique." : "Demande introuvable dans l'historique.",
    );
  }
  return (idTache ? tache(commandes, c, idTache) : demande(commandes, c))
    .flat()
    .filter(Boolean);
}
