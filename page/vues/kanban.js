// V-004 — le kanban : « Nouveau ticket », chiffres et six colonnes, avec le glisser-déposer.
import {
  coutDe,
  demandesFaites,
  derniereVersion,
  estDemande,
  grouper,
  mediane,
  somme,
  sommeDesCouts,
} from '../commandes.js';
import {
  avis,
  barre,
  bouton,
  chiffres,
  colonne,
  h,
  jeton,
  pastille,
  ticket,
} from '../composants.js';
import { lignesDAttente, retenue } from '../dependances.js';
import { agir } from '../donnees.js';
import {
  COMMANDES,
  dureeActive,
  montant,
  nombre,
  pluriel,
  pourcentage,
  prix,
  prixEtTokens,
  sansPoint,
} from '../format.js';
import { VERDICTS, compte } from './revues.js';
import { questionsDe } from './question.js';
import {
  REVUES,
  closSansDeveloppement,
  colonneDe,
  commandeDe,
  commandesDe,
  coutDeLAnalyse,
  delai,
  nomCommande,
  nomTicket,
  ouvrirBilan,
  ouvrirModele,
  ouvrirNouveau,
  ouvrirTicket,
  ouvrirVersion,
  precision,
  rapportDe,
  ticketsDe,
} from './ticket.js';

const REGLE =
  "Un ticket mis dans «\u00a0Prêt\u00a0» démarre seul. Pendant un développement, les demandes suivantes sont analysées, puis démarrent dès que possible. Un développement qui échoue met en pause.";
const MODELES = [
  ['revue', 'Revue', 'Qualité, stabilité, sécurité'],
  ['audit', 'Audit de sécurité', 'Failles du code et des bibliothèques'],
  ['livraison', 'Livraison', 'Taguer et pousser une version'],
];

// Ce qui est glissé : `{ id }` d'un ticket ou `{ modele }`.
let glisse = null;
export const enGlisse = () => glisse !== null;
// L'échec du dernier glisser-déposer.
let echec = '';

export function outilsKanban(etat) {
  const nouveau = bouton('Nouveau ticket', {
    principal: true,
    action: () => ouvrirNouveau(etat),
  });
  nouveau.dataset.cle = 'nouveau';
  nouveau.disabled = etat.arrete;
  return h('div', { class: 'outils' }, nouveau, h('span', { class: 'doux petit' }, REGLE));
}

const sansMarque = (classe) => {
  for (const e of document.querySelectorAll(`.${classe}`)) e.classList.remove(classe);
};

function finGlisse(redessiner) {
  if (!glisse) return;
  glisse = null;
  for (const classe of ['vise', 'avant', 'glisse']) sansMarque(classe);
  redessiner();
}

const glissable = (etat, chose, redessiner) =>
  etat.arrete
    ? {}
    : {
        draggable: 'true',
        on: {
          dragstart: (e) => {
            glisse = chose;
            e.dataTransfer.effectAllowed = 'move';
            e.dataTransfer.setData('text/plain', 'ticket');
            e.currentTarget.classList.add('glisse');
          },
          dragend: () => finGlisse(redessiner),
        },
      };

// La carte avant laquelle tomberait ce qui est glissé.
const sousPointeur = (zone, y) =>
  [...zone.querySelectorAll('.ticket[data-id]')].find((carte) => {
    const cadre = carte.getBoundingClientRect();
    return y < cadre.top + cadre.height / 2;
  });

function deposer(etat, statut, carte, redessiner) {
  const chose = glisse;
  const avant = carte ? Number(carte.dataset.id) : null;
  // La vue n'est redessinée qu'à la fin du glisser-déposer, sur la carte glissée elle-même.
  if (!chose) return;
  if (chose.modele) {
    if (statut === 'prêt') ouvrirModele(etat, chose.modele, avant);
    return;
  }
  echec = '';
  agir({ action: 'deplacer', id: chose.id, statut, avant }).catch((erreur) => {
    echec = erreur.message;
    redessiner();
  });
}

const cibles = (etat, statut, redessiner) =>
  etat.arrete
    ? {}
    : {
        dragover: (e) => {
          if (!glisse) return;
          e.preventDefault();
          sansMarque('vise');
          sansMarque('avant');
          e.currentTarget.classList.add('vise');
          sousPointeur(e.currentTarget, e.clientY)?.classList.add('avant');
        },
        drop: (e) => {
          e.preventDefault();
          deposer(etat, statut, sousPointeur(e.currentTarget, e.clientY), redessiner);
        },
      };

const cliquer = (action) => ({
  click: () => {
    echec = '';
    action();
  },
});

const coutDAnalyse = (t) => {
  const cout = coutDeLAnalyse(t);
  return cout ? `Analyse\u00a0: ${prixEtTokens(cout)}` : null;
};

// Ce que montre un ticket de « Analyse », d'après l'état de son analyse.
const ANALYSES = {
  'en-cours': () => [pastille('Analyse en cours', { variante: 'information' })],
  terminée: (t) => [pastille('Analyse terminée', { variante: 'fait' }), coutDAnalyse(t)],
  échouée: (t) => [
    pastille('Analyse échouée', { variante: 'erreur' }),
    `${sansPoint(t.analyse.cause)}. Il sera développé sans cette analyse.`,
    coutDAnalyse(t),
  ],
  interrompue: () => [jeton('Analyse interrompue'), 'Elle recommencera en premier.'],
};

// Un ticket du kanban ; `suite` s'écrit sous ses détails, puis ce qu'il attend.
export function carteTicket(etat, t, redessiner, ...suite) {
  const mobile = t.statut === 'à-trier' || t.statut === 'prêt';
  const { on, ...attributs } = mobile ? glissable(etat, { id: t.id }, redessiner) : {};
  const enCours = t.statut === 'en-cours';
  const analyse = t.statut === 'analyse' ? t.analyse.etat : null;
  const actif = enCours || analyse === 'en-cours';
  // Le travail gardé dans la copie ne se dit que dans « À trier ».
  const travail = t.statut === 'à-trier' ? t.travail : undefined;
  const nonRealise = t.cause && !enCours ? `Non réalisé : ${t.cause}` : null;
  const classes = [t.type === 'livraison' ? 'livraison' : '', actif ? 'actif' : ''];
  return ticket({
    cle: `t${t.id}`,
    classe: classes.join(' ').trim(),
    'data-id': t.id,
    titre: nomTicket(t),
    numero: t.id,
    alerte: travail === 'fini' ? 'Fini, pas encore dans le projet' : nonRealise,
    details: [
      analyse ? ANALYSES[analyse](t) : null,
      questionsDe(etat, t).length ? jeton('Attend ta réponse') : null,
      t.cause && enCours ? [jeton('Interrompu'), t.cause] : null,
      // Clos sans développement, un constat n'est plus « à corriger ».
      t.constat && !closSansDeveloppement(t)
        ? `${t.constat.bloquant ? 'À corriger avant livraison · ' : ''}constat ${t.constat.id}`
        : null,
      ...suite,
      lignesDAttente(ticketsDe(etat), t),
      travail === 'gardé' ? 'Travail gardé' : null,
    ].filter(Boolean),
    ...attributs,
    on: { ...on, ...cliquer(() => ouvrirTicket(etat, t.id)) },
  });
}

// La progression d'une commande en cours, sur sa carte. `questions` : la carte en a déjà une à
// répondre ; `testsDe` : le ticket dont elle attend la fin des tests.
export function avancement(suivi, { questions, testsDe }) {
  const etape = suivi.etapes?.find((e) => e.id === suivi.etape_courante);
  const ou = testsDe ? `Attend la fin des tests de #${testsDe}` : etape?.titre;
  return [
    suivi.statut === 'en-attente' && !questions ? jeton('Attend ta réponse') : null,
    barre(suivi.progression, { libelle: 'Progression', jauge: true, texte: '' }),
    `${pourcentage(suivi.progression)}${ou ? ` · ${ou}` : ''}`,
  ].filter(Boolean);
}

const coutACeJour = ({ cout }) =>
  cout ? prixEtTokens(coutDe([cout]), { suite: 'à ce jour' }) : null;

const enCommande = (suivi) => (suivi && !suivi.fin ? suivi : null);

// Les commandes en cours : `suivi.json` et celle de chaque ticket en développement, une fois
// chacune.
function commandesEnCours(etat) {
  const desTickets = Object.values(etat.suivis ?? {}).map(({ suivi }) => suivi);
  const lues = [etat.suivi, ...desTickets].map(enCommande).filter(Boolean);
  return [...new Map(lues.map((s) => [s.debut, s])).values()];
}

// La commande de ce suivi avance sur ce ticket.
export const avanceSur = (t, suivi) => enCommande(suivi)?.debut === t.commande && !t.cause;

function carteEnCours(etat, t, redessiner) {
  const { suivi, attend_tests: testsDe } = etat.suivis?.[t.id] ?? {};
  const avance = avanceSur(t, suivi);
  const questions = questionsDe(etat, t).length > 0;
  return carteTicket(
    etat,
    t,
    redessiner,
    ...(avance
      ? [...avancement(suivi, { questions, testsDe }), coutACeJour(suivi)]
      : ['Kabiri le reprendra en premier.']),
    coutDAnalyse(t),
  );
}

// Une commande qui avance sans ticket a sa carte dans « Développement ».
function carteLibre(etat) {
  const suivi = enCommande(etat.suivi);
  // Un ticket tout juste pris n'a pas encore sa commande, alors que le suivi est déjà ouvert.
  const porte = (t) =>
    t.commande === suivi?.debut || (t.statut === 'en-cours' && !t.commande && !t.cause);
  if (!suivi || ticketsDe(etat).some(porte)) return null;
  const nom =
    suivi.arguments && suivi.commande !== 'release' ? suivi.arguments : COMMANDES[suivi.commande];
  return ticket({
    cle: 'cours',
    classe: 'actif',
    titre: nom ?? suivi.commande,
    details: [
      'Lancé sans ticket',
      ...avancement(suivi, { questions: etat.kanban?.questions?.length > 0 }),
      coutACeJour(suivi),
    ].filter(Boolean),
    on: cliquer(() => {
      location.hash = '#/en-cours';
    }),
  });
}

// Revue faite : son verdict ; un clic ouvre le rapport.
function carteRevue(etat, t) {
  const rapport = rapportDe(etat, t);
  const [verdict, variante] = VERDICTS[rapport?.verdict] ?? [];
  return ticket({
    cle: `t${t.id}`,
    titre: nomTicket(t),
    numero: t.id,
    details: rapport
      ? [
          verdict ? pastille(verdict, { variante }) : null,
          compte(rapport.constats ?? []),
          'Lire le rapport',
        ].filter(Boolean)
      : ['Rapport introuvable'],
    on: cliquer(() => ouvrirTicket(etat, t.id)),
  });
}

function carteDemande(etat, c) {
  const t = ticketsDe(etat).find((x) => x.commande === c.id);
  const taches = c.taches.length ? `${pluriel(c.taches.length, 'tâche')} · ` : '';
  return ticket({
    cle: `d${c.id}`,
    titre: nomCommande(etat, c),
    numero: t?.id,
    details: [
      `${taches}${dureeActive(c.actif)} · ${prixEtTokens(c)}`,
      c.rienALivrer ? 'Rien à livrer' : [],
    ],
    on: cliquer(() => ouvrirBilan(etat, c.id)),
  });
}

function lesChiffres(etat) {
  const faites = demandesFaites(commandesDe(etat));
  const cours = commandesEnCours(etat).filter(estDemande);
  if (!faites.length && !cours.length) return null;
  const usdDe = (c) => c.cout?.usd ?? 0;
  const depense = sommeDesCouts([
    ...faites.filter((c) => !c.produit),
    ...cours.map((c) => coutDe(c.cout ? [c.cout] : [])),
  ]);
  const usdMedian = mediane(faites.map((c) => c.usd));
  // La médiane des tokens se calcule à part de celle du coût, sur les demandes qui les donnent.
  const connus = faites.map((c) => c.tokens).filter((n) => n != null);
  const median = { usd: usdMedian, tokens: connus.length ? mediane(connus) : null };
  const pret = colonneDe(etat, 'prêt');
  const livraison = pret.findIndex((t) => t.type === 'livraison');
  const avant = livraison < 0 ? pret : pret.slice(0, livraison);
  const demandes = [...colonneDe(etat, 'analyse'), ...avant].filter(
    (t) => t.type === 'demande',
  ).length;
  // Sous 10 %, une demande ne dit pas encore ce qu'il lui reste à coûter.
  const reste = somme(cours, (c) =>
    c.progression >= 10 ? (usdDe(c) * 100) / c.progression - usdDe(c) : 0,
  );
  const prevu = montant(depense.usd + reste + demandes * usdMedian);
  const delais = faites.map((c) => delai(etat, c)).filter(Boolean);
  const taches = somme(faites, (c) => c.taches.length);
  const corrections = somme(faites, (c) => somme(c.taches, (t) => t.corrections));
  return chiffres(
    [
      [
        `Coût depuis ${derniereVersion(commandesDe(etat)) || 'le début'}`,
        prix(depense),
        precision(
          depense,
          demandes || cours.length
            ? `environ ${prevu}${livraison < 0 ? ' avec «\u00a0Analyse\u00a0» et «\u00a0Prêt\u00a0»' : ' à la livraison'}`
            : 'pas encore livré',
        ),
      ],
      faites.length
        ? [
            "Coût d'une demande",
            montant(usdMedian),
            precision(median, `médiane sur ${pluriel(faites.length, 'demande')}`),
          ]
        : null,
      faites.length
        ? ['Temps de travail', dureeActive(mediane(faites.map((c) => c.actif))), 'médiane par demande']
        : null,
      delais.length
        ? [
            'De «\u00a0Prêt\u00a0» à «\u00a0Fait\u00a0»',
            dureeActive(mediane(delais.map((d) => d.total))),
            "délai médian d'un ticket",
          ]
        : null,
      taches
        ? [
            'Corrections par tâche',
            nombre(corrections / taches, 2),
            `${nombre(corrections)} pour ${pluriel(taches, 'tâche')}`,
          ]
        : null,
    ],
    { carte: true },
  );
}

function colonneATrier(etat, redessiner) {
  const tickets = colonneDe(etat, 'à-trier');
  const modeles = MODELES.map(([modele, titre, detail]) => {
    const { on, ...attributs } = glissable(etat, { modele }, redessiner);
    return ticket({
      cle: `modele-${modele}`,
      classe: 'modele',
      titre,
      details: [detail],
      disabled: etat.arrete,
      ...attributs,
      on: { ...on, ...cliquer(() => ouvrirModele(etat, modele)) },
    });
  });
  return colonne(
    {
      cle: 'à-trier',
      titre: 'À trier',
      nombre: tickets.length,
      sous: "Tes idées. La factory n'y touche pas.",
      cibles: cibles(etat, 'à-trier', redessiner),
    },
    h('small', { class: 'doux petit' }, h('b', null, 'Modèles : glisse-les dans «\u00a0Prêt\u00a0».')),
    modeles,
    tickets.map((t) => carteTicket(etat, t, redessiner)),
  );
}

function colonnePret(etat, redessiner) {
  const tickets = colonneDe(etat, 'prêt');
  const demandes = tickets.filter((t) => t.type === 'demande').length;
  const median = mediane(demandesFaites(commandesDe(etat)).map((c) => c.usd));
  const livre = (t) =>
    t.type === 'livraison'
      ? `Livre tout ce qui est au-dessus.${t.local ? ' Sans pousser.' : ''}`
      : null;
  // Une livraison, une revue ou un audit n'avance que « Analyse » et « Développement » vides.
  const occupe = colonneDe(etat, 'analyse').length || colonneDe(etat, 'en-cours').length;
  const attend = (t, rang) => {
    if (rang || t.type === 'demande') return null;
    const fin = occupe
      ? 'Attend que «\u00a0Analyse\u00a0» et «\u00a0Développement\u00a0» soient vides.'
      : null;
    return retenue(ticketsDe(etat)) ?? fin;
  };
  return colonne(
    {
      cle: 'prêt',
      titre: 'Prêt',
      nombre: tickets.length,
      sous:
        demandes && median
          ? `Dans l'ordre. Environ ${montant(demandes * median)} pour ${pluriel(demandes, 'demande')}.`
          : "Pris dans l'ordre, de haut en bas.",
      cibles: cibles(etat, 'prêt', redessiner),
    },
    tickets.map((t, rang) => carteTicket(etat, t, redessiner, livre(t), attend(t, rang))),
  );
}

function colonneAnalyse(etat, redessiner) {
  const tickets = colonneDe(etat, 'analyse');
  return colonne(
    {
      cle: 'analyse',
      titre: 'Analyse',
      nombre: tickets.length,
      sous: tickets.length ? 'Kabiri prépare la suite.' : 'Rien à analyser.',
    },
    tickets.map((t) => carteTicket(etat, t, redessiner)),
  );
}

function colonneEnCours(etat, redessiner) {
  const tickets = colonneDe(etat, 'en-cours');
  const libre = carteLibre(etat);
  const nombreCartes = tickets.length + (libre ? 1 : 0);
  return colonne(
    {
      cle: 'en-cours',
      titre: 'Développement',
      nombre: nombreCartes,
      sous: nombreCartes ? 'Avancement en direct.' : 'Rien en cours.',
    },
    tickets.map((t) => carteEnCours(etat, t, redessiner)),
    libre,
  );
}

function colonneFait(etat, redessiner) {
  const commandes = commandesDe(etat);
  const faits = colonneDe(etat, 'fait');
  const sansLigne = faits.filter(
    (t) => t.type === 'demande' && !closSansDeveloppement(t) && !commandeDe(etat, t),
  );
  const demandes = demandesFaites(commandes)
    .filter((c) => !c.produit)
    .map((c) => ({ fin: c.fin, carte: () => carteDemande(etat, c) }));
  // Une revue, ou un ticket clos par son analyse, quitte « Fait » avec la version livrée après.
  const sansCommande = faits
    .filter((t) => REVUES[t.type] || closSansDeveloppement(t))
    .filter((t) => !commandes.some((c) => c.version && c.fin >= t.fini))
    .map((t) => ({
      fin: t.fini,
      carte: () =>
        REVUES[t.type]
          ? carteRevue(etat, t)
          : carteTicket(etat, t, redessiner, 'Rien à développer', coutDAnalyse(t)),
    }));
  const datees = [...demandes, ...sansCommande].sort((a, b) => String(b.fin).localeCompare(a.fin));
  return colonne(
    {
      cle: 'fait',
      titre: 'Fait',
      nombre: sansLigne.length + datees.length,
      sous: 'Terminé, pas encore livré.',
    },
    sansLigne.map((t) => carteTicket(etat, t, redessiner)),
    datees.map((d) => d.carte()),
  );
}

function colonneLivre(etat) {
  const livrees = demandesFaites(commandesDe(etat)).filter((c) => c.produit);
  const versions = grouper(livrees, (c) => c.produit);
  const recentes = [...versions].reverse();
  return colonne(
    {
      cle: 'livré',
      titre: 'Livré',
      nombre: somme(recentes, ([, demandes]) => demandes.length),
      sous: recentes.length ? 'Demandes et coût par version.' : 'Rien de livré.',
    },
    recentes.slice(0, 6).map(([version, demandes], i) =>
      ticket({
        cle: `v${version}`,
        classe: i ? '' : 'livraison',
        titre: version,
        details: [
          `${pluriel(demandes.length, 'demande')} · ${prixEtTokens(sommeDesCouts(demandes))}`,
        ],
        on: cliquer(() => ouvrirVersion(etat, version)),
      }),
    ),
    recentes.length > 6
      ? h('a', { href: '#/statistiques', class: 'petit' }, 'Toutes les versions')
      : null,
  );
}

export function vueKanban(etat, redessiner) {
  // L'avis de ce que Kabiri ne peut pas lire suffit : l'échec d'un glisser-déposer est oublié.
  if (etat.empechement) echec = '';
  return [
    echec ? avis({ texte: echec, echec: true }) : null,
    lesChiffres(etat),
    h(
      'div',
      { class: 'tableau-k' },
      colonneATrier(etat, redessiner),
      colonnePret(etat, redessiner),
      colonneAnalyse(etat, redessiner),
      colonneEnCours(etat, redessiner),
      colonneFait(etat, redessiner),
      colonneLivre(etat),
    ),
  ];
}
