// V-007 — Revues : les rapports de revue et d'audit, et les tickets de leurs constats.
import {
  avis,
  bouton,
  champ,
  chargement,
  enLigne,
  h,
  pastille,
  texteMisEnForme,
} from '../composants.js';
import { agir } from '../donnees.js';
import { dureeActive, jour, pluriel } from '../format.js';
import {
  REVUES,
  commandeDe,
  ouvrirConstat,
  ouvrirModele,
  ouvrirTicket,
  prix,
  severite,
  ticketsDe,
} from './ticket.js';

export const VERDICTS = {
  livrable: ['Livrable', 'fait'],
  'livrable avec réserves': ['Livrable avec réserves', 'alerte'],
  'à corriger avant livraison': ['À corriger avant livraison', 'erreur'],
  'non concluant': ['Non concluant', 'neutre'],
};
const SEVERITES = ['critique', 'majeure', 'mineure', 'info'];
export const compte = (constats) =>
  SEVERITES.map((s) => [constats.filter((c) => c.severite === s).length, s])
    .filter(([n]) => n)
    .map(([n, s]) => `${n}\u00a0${s}${n > 1 && s !== 'info' ? 's' : ''}`)
    .join(' · ') || 'aucun constat';

const verdict = (rapport) => {
  const [texte, variante] = VERDICTS[rapport.verdict];
  return pastille(texte, { variante });
};
// « v0.2.0-3-gabc1234 » se lit « v0.2.0 + 3 commits ».
const version = (v) =>
  v.replace(/^(v[\d.]+)-(\d+)-g\w+$/, (_, tag, n) => `${tag} + ${pluriel(Number(n), 'commit')}`);
const portee = (r) =>
  /^dépôt entier/.test(r.perimetre)
    ? 'tout le projet'
    : r.perimetre
        .replace(/^(\S+?)\.\.HEAD/, 'depuis la $1')
        .replace(/^(\S+?)\.\.(\S+)/, 'de $1 à $2');
const titre = (r) =>
  r.type === 'audit' ? portee(r).replace(/^./, (c) => c.toUpperCase()) : r.titre;
const adresse = (r) => `#/revues/${encodeURIComponent(r.fichier)}`;

// Ce que l'humain a choisi, gardé d'une lecture à l'autre.
let montre = 'tout';
const ouverts = new Set();
// Le refus du dernier « Créer les N tickets », avec son rapport.
let echec = null;

const MONTRER = [
  ['tout', 'Tout'],
  ['revue', 'Revues'],
  ['audit', 'Audits de sécurité'],
];
// Les boutons et le filtre gardent leur nœud d'une lecture à l'autre : la liste ouverte ne se
// referme pas.
let outils = null;
function lesOutils(etat, redessiner) {
  if (!outils) {
    const demander = (texte, type, principal = false) => {
      const element = bouton(texte, { principal, action: () => ouvrirModele(etat, type) });
      element.dataset.cle = `demander-${type}`;
      return element;
    };
    const boutons = [
      demander('Demander une revue', 'revue', true),
      demander('Demander un audit de sécurité', 'audit'),
    ];
    const filtre = champ({
      libelle: 'Montrer',
      variante: 'liste',
      options: MONTRER.map(([, t]) => t),
    });
    filtre.element.className = 'montrer doux petit';
    filtre.saisie.dataset.cle = 'montrer';
    filtre.saisie.addEventListener('change', () => {
      montre = MONTRER.find(([, t]) => t === filtre.saisie.value)[0];
      if (location.hash !== '#/revues') location.hash = '#/revues';
      else redessiner();
    });
    const element = h('div', { class: 'outils' }, h('div', { class: 'rang' }, boutons), filtre.element);
    outils = { element, boutons, filtre: filtre.element };
  }
  for (const b of outils.boutons) b.disabled = etat.arrete;
  outils.filtre.hidden = !etat.revues?.length;
  return outils.element;
}

function repli(cle, titreRepli, sous, contenu) {
  return h(
    'details',
    {
      open: ouverts.has(cle),
      on: {
        toggle: (e) => (e.target.open ? ouverts.add(cle) : ouverts.delete(cle)),
      },
    },
    h(
      'summary',
      { 'data-cle': cle },
      titreRepli,
      sous ? h('span', { class: 'doux' }, ` ${sous}`) : null,
    ),
    contenu,
  );
}

const ticketDuConstat = (etat, r, c) =>
  ticketsDe(etat).find((t) => t.constat?.rapport === r.fichier && t.constat.id === c.id);

const STATUTS = { 'à-trier': 'À trier', prêt: 'Prêt', analyse: 'Analyse', 'en-cours': 'Développement', fait: 'Fait' };
const EFFORTS = { S: 'petit', M: 'moyen', L: 'grand' };

// Le ticket d'un constat, ou le bouton qui le crée.
function suite(etat, r, c) {
  const t = ticketDuConstat(etat, r, c);
  if (!t) {
    const creer = bouton('Créer un ticket', { action: () => ouvrirConstat(etat, r, c) });
    creer.dataset.cle = `constat-${c.id}`;
    creer.disabled = etat.arrete;
    return creer;
  }
  const livre = t.statut === 'fait' && commandeDe(etat, t)?.produit;
  return h(
    'a',
    {
      href: '#/',
      class: 'rang',
      'data-cle': `constat-${c.id}`,
      on: {
        click: (e) => {
          e.preventDefault();
          ouvrirTicket(etat, t.id);
        },
      },
    },
    pastille(`Ticket #${t.id}`, { variante: 'information' }),
    h('span', { class: 'doux petit' }, livre ? `Livré, ${livre}` : STATUTS[t.statut]),
  );
}

function leConstat(etat, r, c) {
  const [premiere, ...reste] = c.constat.split(/(?<=[.!?](?:\*\*)?)\s/);
  const rubrique = (nom, texte) =>
    texte ? h('p', null, h('b', null, `${nom} : `), enLigne(texte)) : null;
  const effort = c.effort ? `Effort : ${EFFORTS[c.effort] ?? c.effort}` : '';
  const references = [c.references, effort].filter(Boolean).join(' · ');
  return h(
    'article',
    { class: 'constat' },
    h(
      'div',
      null,
      h(
        'div',
        { class: 'rang' },
        severite(c.severite),
        h('span', { class: 'doux petit' }, c.id + (c.sujet ? ` · ${c.sujet}` : '')),
      ),
      h('h4', null, enLigne(premiere.replace(/\*\*/g, '').replace(/\.$/, ''))),
      reste.length ? h('p', null, enLigne(reste.join(' '))) : null,
      rubrique('Risque', c.risque),
      rubrique('Solution', c.solution),
      c.preuve ? h('p', { class: 'doux petit' }, 'Preuve : ', enLigne(c.preuve)) : null,
      references ? h('p', { class: 'doux petit' }, references) : null,
    ),
    suite(etat, r, c),
  );
}

function lesConstats(etat, r, redessiner) {
  const infos = r.constats.filter((c) => c.severite === 'info');
  const autres = r.constats.filter((c) => c.severite !== 'info');
  const sans = r.constats.filter(
    (c) => SEVERITES.indexOf(c.severite) < 2 && !ticketDuConstat(etat, r, c),
  );
  let tous = null;
  if (sans.length > 1) {
    tous = bouton(`Créer les ${sans.length} tickets critiques et majeurs`, {
      action: (e) => {
        echec = null;
        chargement(e.currentTarget);
        agir({ action: 'constats', rapport: r.fichier }).catch((erreur) => {
          echec = { fichier: r.fichier, message: erreur.message };
          redessiner();
        });
      },
    });
    tous.dataset.cle = 'tous';
    tous.disabled = etat.arrete;
  }
  return [
    h(
      'div',
      { class: 'bord tete-constats' },
      h('h3', null, 'Constats ', h('small', { class: 'doux' }, compte(r.constats))),
      tous,
    ),
    h('p', { class: 'erreur', role: 'alert' }, echec?.fichier === r.fichier ? echec.message : null),
    autres.map((c) => leConstat(etat, r, c)),
    r.constats.length ? null : h('p', { class: 'doux' }, 'Aucun constat.'),
    infos.length
      ? repli(
          `${r.fichier}/info`,
          pluriel(infos.length, 'info'),
          "pistes d'amélioration, sans défaut",
          infos.map((c) => leConstat(etat, r, c)),
        )
      : null,
  ];
}

function leRapport(etat, r, redessiner) {
  const retour = h('p', { class: 'retour' }, h('a', { href: '#/revues' }, '← Tous les rapports'));
  const pied = h(
    'p',
    { class: 'note' },
    'Fichier : ',
    h('code', null, `.kabiri/reviews/${r.fichier}`),
  );
  if (r.type === 'autre') {
    return [
      retour,
      h('h2', null, r.titre),
      h('p', { class: 'doux petit' }, jour(r.date)),
      texteMisEnForme(r.texte),
      pied,
    ];
  }
  const t = ticketsDe(etat).find((x) => x.rapport === r.fichier);
  const commande = t && commandeDe(etat, t);
  const audit = r.type === 'audit';
  const details = [
    jour(r.date),
    version(r.version),
    audit ? null : portee(r),
    commande ? `${dureeActive(commande.actif)} · ${prix(commande)}` : null,
  ];
  return [
    retour,
    h(
      'div',
      { class: 'bord' },
      h(
        'div',
        null,
        h('h2', null, `${REVUES[r.type]} · ${audit ? portee(r) : titre(r)}`),
        h('div', { class: 'doux petit' }, details.filter(Boolean).join(' · ')),
      ),
      verdict(r),
    ),
    r.incomplet
      ? avis({
          debut: 'Audit incomplet.',
          texte: "L'absence d'autres failles n'est pas prouvée : voir « Limites », plus bas.",
        })
      : null,
    r.synthese ? h('div', { class: 'synthese' }, texteMisEnForme(r.synthese)) : null,
    lesConstats(etat, r, redessiner),
    r.details.map((x) => repli(`${r.fichier}/${x.titre}`, x.titre, '', texteMisEnForme(x.texte))),
    pied,
  ];
}

const entree = (r, courant) =>
  h(
    'a',
    {
      class: 'rapport',
      href: adresse(r),
      'data-cle': `rapport-${r.fichier}`,
      'aria-current': courant ? 'true' : null,
    },
    h(
      'span',
      { class: 'doux' },
      h('span', null, REVUES[r.type] ?? 'Autre document'),
      h('span', null, jour(r.date)),
    ),
    h('b', { class: 'extrait' }, titre(r)),
    r.type === 'autre'
      ? null
      : [
          h('span', { class: 'rang' }, verdict(r), r.incomplet ? pastille('Incomplet') : null),
          h('span', { class: 'doux' }, compte(r.constats)),
        ],
  );

function nomDemande(fichier) {
  try {
    return fichier && decodeURIComponent(fichier);
  } catch {
    return fichier;
  }
}

export function vueRevues(etat, redessiner, [fichier]) {
  const tous = etat.revues ?? [];
  const nom = nomDemande(fichier);
  const liste = tous.filter((r) => montre === 'tout' || r.type === montre);
  const courant = nom ? tous.find((r) => r.fichier === nom) : liste[0];
  const vide = tous.length
    ? 'Aucun rapport de ce type.'
    : "Aucun rapport pour l'instant. Une revue relit la qualité, la stabilité et la sécurité du projet ; un audit cherche les failles du code et des bibliothèques.";
  return [
    lesOutils(etat, redessiner),
    !liste.length && !courant
      ? h('p', { class: 'doux' }, vide)
      : h(
          'div',
          { class: nom ? 'revues un' : 'revues liste' },
          h(
            'nav',
            { 'aria-label': 'Rapports' },
            liste.map((r) => entree(r, r === courant)),
          ),
          h(
            'section',
            { class: 'carte', 'aria-label': 'Rapport' },
            courant
              ? leRapport(etat, courant, redessiner)
              : h('p', { class: 'doux' }, "Ce rapport n'est plus dans .kabiri/reviews/."),
          ),
        ),
  ];
}
