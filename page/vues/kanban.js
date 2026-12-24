// V-004 — le kanban : « Nouveau ticket », chiffres et cinq colonnes, avec le glisser-déposer.
import { demandesFaites, derniereVersion, estDemande, mediane, somme } from '../commandes.js';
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
import { agir } from '../donnees.js';
import { COMMANDES, montant, nombre, pluriel, pourcentage } from '../format.js';
import {
  REVUES,
  colonneDe,
  commandeDe,
  commandesDe,
  delai,
  dureeActive,
  nomCommande,
  nomTicket,
  ouvrirBilan,
  ouvrirModele,
  ouvrirNouveau,
  ouvrirTicket,
  ouvrirVersion,
  prix,
  rapportDe,
  ticketsDe,
} from './ticket.js';

const REGLE =
  'Kabiri traite «\u00a0Prêt\u00a0» de haut en bas, un ticket à la fois. Un ticket mis dans «\u00a0Prêt\u00a0» démarre seul\u00a0; un échec met en pause.';
const MODELES = [
  ['revue', 'Revue', 'Qualité, stabilité, sécurité'],
  ['audit', 'Audit de sécurité', 'Failles du code et des bibliothèques'],
  ['livraison', 'Livraison', 'Taguer et pousser une version'],
];
const VERDICTS = {
  livrable: ['Livrable', 'fait'],
  'livrable avec réserves': ['Livrable avec réserves', 'alerte'],
  'à corriger avant livraison': ['À corriger avant livraison', 'erreur'],
  'non concluant': ['Non concluant', 'neutre'],
};
const SEVERITES = ['critique', 'majeure', 'mineure', 'info'];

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

const questionsDe = (etat, t) => (etat.kanban?.questions ?? []).filter((q) => q.ticket === t.id);

const cliquer = (action) => ({
  click: () => {
    echec = '';
    action();
  },
});

// Un ticket du kanban ; `suite` s'écrit sous ses détails.
function carteTicket(etat, t, redessiner, ...suite) {
  const mobile = t.statut === 'à-trier' || t.statut === 'prêt';
  const { on, ...attributs } = mobile ? glissable(etat, { id: t.id }, redessiner) : {};
  const enCours = t.statut === 'en-cours';
  const classes = [t.type === 'livraison' ? 'livraison' : '', enCours ? 'actif' : ''];
  return ticket({
    cle: `t${t.id}`,
    classe: classes.join(' ').trim(),
    'data-id': t.id,
    titre: nomTicket(t),
    numero: t.id,
    alerte: t.cause && !enCours ? `Non réalisé : ${t.cause}` : null,
    details: [
      questionsDe(etat, t).length ? jeton('Attend ta réponse') : null,
      t.cause && enCours ? [jeton('Interrompu'), t.cause] : null,
      t.constat
        ? `${t.constat.bloquant ? 'À corriger avant livraison · ' : ''}constat ${t.constat.id}`
        : null,
      ...suite,
    ].filter(Boolean),
    ...attributs,
    on: { ...on, ...cliquer(() => ouvrirTicket(etat, t.id)) },
  });
}

// La progression de la commande en cours, sur sa carte.
function avancement(etat) {
  const { suivi } = etat;
  const etape = suivi.etapes?.find((e) => e.id === suivi.etape_courante);
  const attend = suivi.statut === 'en-attente' && !etat.kanban?.questions?.length;
  return [
    attend ? jeton('Attend ta réponse') : null,
    barre(suivi.progression, { libelle: 'Progression', jauge: true, texte: '' }),
    `${pourcentage(suivi.progression)}${etape ? ` · ${etape.titre}` : ''}`,
    suivi.cout ? `${montant(suivi.cout.usd)} à ce jour` : null,
  ].filter(Boolean);
}

const enCommande = (etat) => (etat.suivi && !etat.suivi.fin ? etat.suivi : null);

function carteEnCours(etat, t, redessiner) {
  const suivi = enCommande(etat);
  const avance = suivi?.debut === t.commande && !t.cause;
  return carteTicket(
    etat,
    t,
    redessiner,
    ...(avance ? avancement(etat) : ['Kabiri le reprendra en premier.']),
  );
}

// Une commande qui avance sans ticket a sa carte dans « En cours ».
function carteLibre(etat) {
  const suivi = enCommande(etat);
  if (!suivi || ticketsDe(etat).some((t) => t.commande === suivi.debut)) return null;
  const nom =
    suivi.arguments && suivi.commande !== 'release' ? suivi.arguments : COMMANDES[suivi.commande];
  return ticket({
    cle: 'cours',
    classe: 'actif',
    titre: nom ?? suivi.commande,
    details: ['Lancé sans ticket', ...avancement(etat)],
    on: cliquer(() => {
      location.hash = '#/en-cours';
    }),
  });
}

const compte = (constats) =>
  SEVERITES.map((s) => [constats.filter((c) => c.severite === s).length, s])
    .filter(([n]) => n)
    .map(([n, s]) => `${n}\u00a0${s}${n > 1 && s !== 'info' ? 's' : ''}`)
    .join(' · ') || 'aucun constat';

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
    details: [`${taches}${dureeActive(c.actif)} · ${prix(c)}`],
    on: cliquer(() => ouvrirBilan(etat, c.id)),
  });
}

function lesChiffres(etat) {
  const faites = demandesFaites(commandesDe(etat));
  const suivi = enCommande(etat);
  const cours = suivi && estDemande(suivi) ? suivi : null;
  if (!faites.length && !cours) return null;
  const enCoursUsd = cours?.cout?.usd ?? 0;
  const cout = somme(
    faites.filter((c) => !c.produit),
    (c) => c.usd,
  );
  const depense = cout + enCoursUsd;
  const usdMedian = mediane(faites.map((c) => c.usd));
  const pret = colonneDe(etat, 'prêt');
  const livraison = pret.findIndex((t) => t.type === 'livraison');
  const avant = livraison < 0 ? pret : pret.slice(0, livraison);
  const demandes = avant.filter((t) => t.type === 'demande').length;
  const reste =
    cours?.progression >= 10 ? (enCoursUsd * 100) / cours.progression - enCoursUsd : 0;
  const prevu = montant(depense + reste + demandes * usdMedian);
  const delais = faites.map((c) => delai(etat, c)).filter(Boolean);
  const taches = somme(faites, (c) => c.taches.length);
  const corrections = somme(faites, (c) => somme(c.taches, (t) => t.corrections));
  return chiffres(
    [
      [
        `Coût depuis ${derniereVersion(commandesDe(etat)) || 'le début'}`,
        montant(depense),
        demandes || cours
          ? `environ ${prevu}${livraison < 0 ? ' avec tout «\u00a0Prêt\u00a0»' : ' à la livraison'}`
          : 'pas encore livré',
      ],
      faites.length
        ? ["Coût d'une demande", montant(usdMedian), `médiane sur ${pluriel(faites.length, 'demande')}`]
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
    tickets.map((t) => carteTicket(etat, t, redessiner, livre(t))),
  );
}

function colonneEnCours(etat, redessiner) {
  const tickets = colonneDe(etat, 'en-cours');
  const libre = carteLibre(etat);
  const nombreCartes = tickets.length + (libre ? 1 : 0);
  return colonne(
    {
      cle: 'en-cours',
      titre: 'En cours',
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
  const sansLigne = faits.filter((t) => t.type === 'demande' && !commandeDe(etat, t));
  const demandes = demandesFaites(commandes)
    .filter((c) => !c.produit)
    .map((c) => ({ fin: c.fin, carte: () => carteDemande(etat, c) }));
  // Une revue quitte « Fait » avec la version livrée après elle.
  const revues = faits
    .filter((t) => REVUES[t.type] && !commandes.some((c) => c.version && c.fin >= t.fini))
    .map((t) => ({ fin: t.fini, carte: () => carteRevue(etat, t) }));
  const datees = [...demandes, ...revues].sort((a, b) => String(b.fin).localeCompare(a.fin));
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
  const versions = new Map();
  for (const c of demandesFaites(commandesDe(etat)).filter((c) => c.produit)) {
    versions.set(c.produit, [...(versions.get(c.produit) ?? []), c]);
  }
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
          `${pluriel(demandes.length, 'demande')} · ${montant(somme(demandes, (c) => c.usd))}`,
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
  return [
    echec ? avis({ texte: echec, echec: true }) : null,
    lesChiffres(etat),
    h(
      'div',
      { class: 'tableau-k' },
      colonneATrier(etat, redessiner),
      colonnePret(etat, redessiner),
      colonneEnCours(etat, redessiner),
      colonneFait(etat, redessiner),
      colonneLivre(etat),
    ),
  ];
}
