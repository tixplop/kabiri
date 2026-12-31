// V-006 — commande en cours : ce que la factory consigne dans suivi.json.
import { coutDe, sommeDesCouts } from '../commandes.js';
import {
  attente,
  barre,
  enTete,
  etapes,
  h,
  jeton,
  pastille,
  tableau,
  ticket,
} from '../composants.js';
import {
  ARRETE,
  COMMANDES,
  dateHeure,
  dateHeureSeconde,
  duree,
  pourcentage,
  prix,
  prixEtTokens,
  tokens,
  tokensDits,
} from '../format.js';
import { avanceSur, avancement } from './kanban.js';
import { questionsDe } from './question.js';
import { section } from './tests.js';
import { colonneDe, nomTicket, ticketsDe } from './ticket.js';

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
// Le ticket suivi tant que l'onglet est ouvert : l'adresse qui l'a choisi, son numéro, puis son
// dernier état lu (`ticket`, `suivi`, `rang` dans la colonne).
let choisi = null;
// Le ticket dont `filtre` et `faitesOuvertes` sont les choix.
let filtresDe = null;
export function quitterEnCours() {
  choisi = null;
}
const depuis = (debut, fin) => duree((fin ? Date.parse(fin) : Date.now()) - Date.parse(debut));
// Le coût d'un suivi et ses tokens ; « tarif manquant » quand aucun de ses appels n'a de tarif.
// `ecrire` : `prix` dans le tableau, qui a sa colonne de tokens ; « tarif manquant » les dit partout.
function prixDuSuivi(cout, ecrire = prixEtTokens) {
  const lu = coutDe([cout]);
  if (cout.appels > 0 && cout.sans_tarif >= cout.appels) {
    // « tarif manquant » peut se couper : dans le tableau, la colonne reste étroite.
    return ['tarif manquant', tokensDits(lu)].filter(Boolean).join('\u00a0· ');
  }
  return ecrire(lu);
}
// Le coût à la fin, au rythme d'aujourd'hui : une estimation, sans « + ».
function projection({ cout, progression }) {
  const lu = coutDe([cout]);
  const aLaFin = (n) => (n * 100) / progression;
  const tokens = lu.tokens == null ? null : aLaFin(lu.tokens);
  return `environ ${prixEtTokens({ usd: aLaFin(lu.usd), sans: 0, tokens })}`;
}
const titre = (texte) => h('h2', null, texte);

// `nom` : le numéro du ticket suivi, sinon le nom du projet.
function resume(suivi, nom, testsDe) {
  const [statut, variante] = STATUTS[suivi.statut] ?? [suivi.statut, 'neutre'];
  const temps = suivi.fin
    ? `en ${depuis(suivi.debut, suivi.fin)}`
    : `depuis ${depuis(suivi.debut)}`;
  const cout = suivi.cout?.appels ? ` · environ ${prixDuSuivi(suivi.cout)}` : '';
  return h(
    'section',
    { class: 'carte' },
    h(
      'div',
      { class: 'entete' },
      h('h1', null, `${COMMANDES[suivi.commande] ?? suivi.commande} · ${nom}`),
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
    testsDe ? attente(`Attend la fin des tests de #${testsDe}.`) : null,
  );
}

const FINS = ['terminé', 'échec', 'arrêté'];

// Comment a fini un ticket qui a quitté « Développement ».
function issueDe(t) {
  if (t.statut === 'fait') return 'terminé';
  return t.cause === ARRETE ? 'arrêté' : 'échec';
}

// Le ticket que suit l'onglet et ce qu'il en montre ; `adresse` : le numéro demandé, ou ''.
function ticketSuivi(etat, adresse) {
  const enCours = colonneDe(etat, 'en-cours');
  if (choisi?.adresse !== adresse) {
    // Le lien du ticket déjà suivi ne change que l'adresse : fini, il garde son résultat.
    choisi = String(choisi?.id) === adresse ? { ...choisi, adresse } : { adresse };
  }
  // Sans ticket en développement, une autre commande qui démarre reprend l'onglet, comme avant.
  const autre = !enCours.length && etat.suivi && !etat.suivi.fin;
  if (autre && choisi.suivi && etat.suivi.debut !== choisi.suivi.debut) choisi = { adresse };
  if (!choisi.suivi && !enCours.some((t) => t.id === choisi.id)) {
    choisi.id = (enCours.find((t) => String(t.id) === adresse) ?? enCours[0])?.id;
  }
  const { id } = choisi;
  if (id === undefined) return { suivi: etat.suivi };
  if (filtresDe !== null && filtresDe !== id) {
    filtre = 'tout';
    faitesOuvertes = false;
  }
  filtresDe = id;

  const rang = enCours.findIndex((t) => t.id === id);
  const t = enCours[rang] ?? ticketsDe(etat).find((x) => x.id === id) ?? choisi.ticket;
  const sien = (s) => (t.commande && s?.debut === t.commande ? s : null);
  const liste = [...enCours];
  if (rang < 0) liste.splice(choisi.rang, 0, t);
  const choix = liste.length > 1 ? liste : null;
  let suivi;
  if (rang >= 0) {
    Object.assign(choisi, { ticket: t, rang, issue: undefined });
    const lu = sien(etat.suivis?.[id]?.suivi) ?? sien(etat.suivi);
    if (lu) choisi.suivi = lu;
    // Seul, le ticket se suit dans `suivi.json`, comme une commande sans ticket ; au choix, un
    // suivi illisible un instant laisse le dernier lu.
    suivi = choix ? sien(choisi.suivi) : etat.suivi;
  } else {
    // Fini : `suivi.json`, ou celui du projet quand `suivi.json` sert l'autre ticket, s'il est le
    // sien ; sinon le dernier suivi lu. Encore en cours, il prend son résultat du ticket, lu une
    // fois. Renvoyé, le ticket n'a plus son heure de départ : celle du dernier suivi lu la garde.
    const { debut } = choisi.suivi;
    choisi.suivi = [etat.suivi, etat.suiviProjet].find((s) => s?.debut === debut) ?? choisi.suivi;
    choisi.issue ??= issueDe(t);
    suivi = choisi.suivi;
    if (!FINS.includes(suivi.statut)) {
      const fin = suivi.fin ?? t.fini ?? suivi.mise_a_jour;
      suivi = { ...suivi, statut: choisi.issue, fin };
    }
  }
  return { suivi, choix, id, testsDe: rang >= 0 ? etat.suivis?.[id]?.attend_tests : null };
}

// La carte d'un ticket au choix : où il en est, ou son résultat.
function carteAuChoix(etat, t, id, montre) {
  const enDeveloppement = colonneDe(etat, 'en-cours').some((x) => x.id === t.id);
  const { suivi, attend_tests: testsDe } = etat.suivis?.[t.id] ?? {};
  let details;
  if (!enDeveloppement) {
    // Seul le ticket suivi reste au choix après sa fin.
    const [statut, variante] = STATUTS[montre.statut];
    details = [pastille(statut, { variante })];
  } else {
    const questions = questionsDe(etat, t).length > 0;
    details = [
      questions ? jeton('Attend ta réponse') : null,
      t.cause ? jeton('Interrompu') : null,
      avanceSur(t, suivi) ? avancement(suivi, { questions, testsDe }) : null,
    ];
  }
  return ticket({
    href: `#/en-cours/${t.id}`,
    cle: `suivi-${t.id}`,
    'aria-current': t.id === id ? 'true' : null,
    titre: nomTicket(t),
    numero: t.id,
    details: details.flat().filter(Boolean),
  });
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
    cout ? [`Coût estimé${suivi.fin ? '' : ' à ce jour'}`, prixDuSuivi(cout)] : null,
    cout && !suivi.fin && cout.usd > 0 && suivi.progression >= 10 && suivi.progression < 100
      ? ['Projection à la fin', projection(suivi)]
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
          t.cout?.appels ? prixDuSuivi(t.cout) : null,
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
      t.cout?.appels ? prixDuSuivi(t.cout) : null,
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

// Sur un écran étroit, les quatre colonnes de tokens cèdent la place à leur total, toujours montré.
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
      h('td', { class: 'court' }, tokens(coutDe([cout]).tokens)),
      h(
        'td',
        { class: 'cout-fort' },
        avecPart && max ? part(cout.usd) : null,
        prixDuSuivi(cout, prix),
      ),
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
  const desEtapes = sommeDesCouts(groupes[0][1].map(([, c]) => coutDe([c])));
  const tout = coutDe([suivi.cout]);
  const horsEtapes = {
    usd: tout.usd - desEtapes.usd,
    sans: tout.sans - desEtapes.sans,
    tokens: tout.tokens == null || desEtapes.tokens == null ? null : tout.tokens - desEtapes.tokens,
  };
  const note = [
    "Tokens des appels de la session Claude Code et de ses sous-agents, rattachés à l'étape et à la tâche en cours à leur heure",
    horsEtapes.usd >= 0.01 ? ` (${prixEtTokens(horsEtapes)} hors étapes)` : '',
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

export function vueEnCours(etat, redessiner, [adresse = ''] = []) {
  const { projet, arrete } = etat;
  const { suivi, choix, id, testsDe } = ticketSuivi(etat, adresse);
  const liens = choix
    ? h(
        'nav',
        { class: 'grille-t', 'aria-label': 'Tickets en développement' },
        choix.map((t) => carteAuChoix(etat, t, id, suivi)),
      )
    : null;
  if (!suivi) {
    return [
      liens,
      h(
        'p',
        { class: 'vide' },
        "Aucune commande pour l'instant. Elle apparaîtra ici dès qu'un atelier, une construction ou un ticket démarre.",
      ),
    ].filter(Boolean);
  }
  const age = Date.now() - Date.parse(suivi.mise_a_jour);
  return [
    liens,
    resume(suivi, choix ? `#${id}` : projet.nom, testsDe),
    titre('Étapes'),
    lesEtapes(suivi),
    titre('Informations'),
    informations(suivi),
    suivi.taches?.length ? lesTaches(suivi.taches) : null,
    lesMessages(suivi, redessiner),
    suivi.cout ? (suivi.fin ? lienCouts(suivi) : lesCouts(suivi)) : null,
    h(
      'footer',
      null,
      h('span', { class: arrete ? 'point perdu' : 'point' }),
      `Mis à jour ${age < 60_000 ? "à l'instant" : `il y a ${duree(age)}`}`,
    ),
  ].filter(Boolean);
}
