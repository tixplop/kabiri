// Lecture de ce que Kabiri donne de la mémoire du projet, quand il annonce un changement, et envoi
// des actions sur les tickets.
import { lireCommandes } from './commandes.js';
import { reglerLeTaux } from './format.js';

// Entre deux dessins de la page, sans lecture : les durées affichées avancent.
const PERIODE = 1000;
// Au-delà, Kabiri est tenu pour arrêté.
const DELAI = 5000;
// Le flux envoie un signe de vie toutes les 2 secondes : muet aussi longtemps, il est perdu.
const SILENCE = 10_000;
// Avant de rouvrir un flux perdu.
const REPRISE = 1000;
const SOURCES = {
  projet: 'projet.json',
  kanban: 'kanban.json',
  suivi: 'suivi.json',
  suiviProjet: 'suivi-projet.json',
  suivis: 'suivis.json',
  tests: 'tests.js',
  historique: 'historique.js',
  revues: 'revues.json',
  traitement: 'traitement.json',
  atelier: 'atelier.json',
  budget: 'budget.json',
  modeles: 'modeles.json',
  reglages: 'reglages.json',
  discussions: 'discussions.json',
};
// Ce que rend aussi une action : une lecture partie avant elle ne le défait pas.
const RENDUES = [
  'projet',
  'kanban',
  'traitement',
  'atelier',
  'modeles',
  'reglages',
];
// Le fil vide, qui n'est pas encore une discussion : la page le fait, Kabiri ne le lit pas.
export const NOUVELLE = 'nouvelle';
export const SANS_REPONSE = 'Kabiri ne répond pas';
const ARRET = `${SANS_REPONSE}. Relance kabiri, puis réessaie.`;
// L'envoi attend le verrou des tickets : plus longtemps qu'une lecture.
const DELAI_ENVOI = 30_000;

// `fils` : chaque discussion lue, par identifiant ; `null` quand aucune ne l'a.
const etat = { arrete: false, fils: new Map() };
let recevoir = () => {};
// Compte les actions : une lecture partie avant l'une d'elles ne la défait pas.
let actions = 0;
// L'historique ne fait que grandir : il n'est relu que s'il change.
let historique = { texte: '', commandes: [] };

function commandes(texte) {
  if (texte !== historique.texte) historique = { texte, commandes: lireCommandes(texte) };
  return historique.commandes;
}

// `delai` : `null` pour attendre la réponse aussi longtemps qu'il le faut.
async function chercher(chemin, delai = DELAI) {
  const reponse = await fetch(`/donnees/${chemin}`, {
    cache: 'no-store',
    signal: delai === null ? undefined : AbortSignal.timeout(delai),
  });
  // L'appareil n'est plus connecté : la page de saisie le remplace.
  if (reponse.status === 401) location.reload();
  return reponse;
}

// Le JSON que rend `demande`. Un échec est une erreur : `perdue`, marquée `sansReponse`, quand
// Kabiri n'a rien répondu, sinon la cause de son refus. Au statut `absent`, `null`.
async function repondu(demande, { perdue = ARRET, absent } = {}) {
  let reponse;
  let recu;
  try {
    reponse = await demande;
    if (reponse.status === absent) return null;
    recu = await reponse.json();
  } catch {
    throw Object.assign(new Error(perdue), { sansReponse: true });
  }
  if (!reponse.ok) throw new Error(recu.erreur);
  return recu;
}

// Le journal d'un ticket en cours (`ticket`, `agent`, `depuis`) ; `null` quand sa session ne
// tourne plus.
export const lireJournal = (parametres) =>
  repondu(chercher(`journal.json?${new URLSearchParams(parametres)}`), { absent: 404 });

// L'analyse d'un ticket : `{ commit, texte }`.
export const lireAnalyse = (ticket) =>
  repondu(chercher(`analyse.json?${new URLSearchParams({ ticket })}`), { perdue: SANS_REPONSE });

// Les MCP du projet et leurs choix. Kabiri interroge Claude Code : jusqu'à 30 s, sans limite ici.
// `perdue` quand Kabiri ne répond pas.
export async function lireMcp() {
  try {
    return await (await chercher('mcp.json', null)).json();
  } catch {
    return { etat: 'perdue', cause: SANS_REPONSE };
  }
}

// Ce que l'adresse demande à l'onglet « Discussion » : un identifiant, `NOUVELLE`, ou '' pour la
// plus récente ; `null` hors de l'onglet.
export function discussionDeLAdresse() {
  const [, nom, ...reste] = location.hash.split('/');
  return nom === 'discussion' ? reste.join('/') : null;
}

// Le fil d'une discussion ; `null` quand aucune n'a cet identifiant, `undefined` s'il n'est pas lu.
async function lireLeFil(id) {
  const reponse = await chercher(`discussion.json?id=${encodeURIComponent(id)}`);
  if (reponse.status === 403) throw new Error('accès fermé');
  if (reponse.status === 404) return null;
  if (!reponse.ok) return undefined;
  return reponse.json().catch(() => undefined);
}

// La valeur d'un fichier, `null` s'il n'existe pas, `undefined` s'il est illisible.
async function lire(nom) {
  const reponse = await chercher(nom);
  if (reponse.status === 403) throw new Error('accès fermé');
  if (reponse.status === 204) return null;
  // Du traitement, le refus se lit aussi : il dit pourquoi Kabiri ne sait pas ce qui retient.
  if (!reponse.ok && nom !== SOURCES.traitement) return undefined;
  const texte = await reponse.text();
  if (nom === SOURCES.historique) return commandes(texte);
  try {
    // `tests.js` entoure son JSON d'un appel : testsRecus(…);
    return JSON.parse(texte.replace(/^testsRecus\(|\);\s*$/g, ''));
  } catch {
    return undefined;
  }
}

// Une seule lecture à la fois ; `demandee` en veut une autre à la fin de celle-ci.
let enLecture = false;
let demandee = false;

// Tout dessin se fait au taux des réglages lus ; illisibles, à celui de Kabiri.
function transmettre() {
  reglerLeTaux(etat.reglages?.taux);
  recevoir(etat);
}

function montrer() {
  if (etat.projet) transmettre();
}

export async function relire() {
  if (enLecture) {
    demandee = true;
    return;
  }
  enLecture = true;
  demandee = false;
  const avant = actions;
  // Seul le fil de l'adresse est lu, et rangé sous l'identifiant demandé.
  const id = discussionDeLAdresse();
  try {
    const [fil, ...valeurs] = await Promise.all([
      id && id !== NOUVELLE ? lireLeFil(id) : undefined,
      ...Object.values(SOURCES).map(lire),
    ]);
    if (fil !== undefined && actions === avant) etat.fils.set(id, fil);
    Object.keys(SOURCES).forEach((cle, i) => {
      // L'historique d'avant un import n'est pas repris non plus.
      const depassee = (RENDUES.includes(cle) || cle === 'historique') && actions !== avant;
      if (valeurs[i] === undefined || depassee) return;
      if (cle === 'traitement') {
        // Refusée, elle garde le dernier état connu : le perdre ferait réannoncer une pause.
        etat.empechement = valeurs[i].erreur;
        if (etat.empechement) return;
      }
      etat[cle] = valeurs[i];
    });
    etat.arrete = false;
  } catch {
    etat.arrete = true;
  }
  enLecture = false;
  // Dépassée par une action, qui ne rend pas tout : à refaire. Avant le dessin : une vue en
  // erreur n'arrête pas la lecture.
  if (demandee || actions !== avant) relire();
  montrer();
}

// Le flux par lequel Kabiri annonce les changements, le premier dès son ouverture. Perdu ou
// muet, il est rouvert ici : le navigateur abandonne après un refus.
function ecouter() {
  const flux = new EventSource('/donnees/changements');
  let silence;
  const perdu = () => {
    clearTimeout(silence);
    flux.close();
    relire();
    setTimeout(ecouter, REPRISE);
  };
  const entendu = () => {
    clearTimeout(silence);
    silence = setTimeout(perdu, SILENCE);
  };
  flux.onmessage = () => {
    entendu();
    relire();
  };
  flux.addEventListener('vie', () => {
    entendu();
    // Une lecture a échoué alors que le flux tient : sans changement, rien d'autre ne la refait.
    if (etat.arrete) relire();
  });
  flux.onerror = perdu;
  entendu();
}

// Appelle `surLecture` après chaque lecture, et chaque seconde, avec le dernier état connu,
// toujours le même objet ; `arrete` quand Kabiri ne répond plus.
export function suivre(surLecture) {
  recevoir = surLecture;
  ecouter();
  setInterval(montrer, PERIODE);
  addEventListener('hashchange', () => {
    if (discussionDeLAdresse()) relire();
  });
}

// Les tickets que visent les actions envoyées d'ici, jusqu'à ce que leur réponse soit appliquée
// ou refusée.
const vises = [];
export const viseIci = (id) => vises.includes(id);

// Une action sur les tickets ou leur traitement ; la page montre aussitôt l'état rendu.
// Un refus est une erreur ; `sansReponse` la distingue quand Kabiri n'a rien répondu.
// `delai` : `null` pour attendre la réponse aussi longtemps qu'il le faut.
export async function agir(corps, options) {
  vises.push(corps.id);
  try {
    await envoyer(corps, options);
  } finally {
    vises.splice(vises.indexOf(corps.id), 1);
  }
}

// Envoie une action et rend la réponse. Un refus est une erreur ; `sansReponse` la distingue quand
// Kabiri n'a rien répondu.
async function poster(chemin, corps, delai = DELAI_ENVOI) {
  const envoi = fetch(chemin, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(corps),
    signal: delai === null ? undefined : AbortSignal.timeout(delai),
  }).then((reponse) => {
    if (reponse.status === 401) location.reload();
    return reponse;
  });
  return repondu(envoi);
}

// Le choix d'un MCP : `{ nom, sessions, agents, discussion }`, ses trois cases ensemble.
export const choisirMcp = (ligne) => poster('/api/mcp', ligne);

// Un changement d'une valeur lue : celle que rend Kabiri remplace aussitôt l'ancienne.
async function remplacer(cle, chemin, corps) {
  const recu = await poster(chemin, corps);
  actions += 1;
  etat[cle] = recu;
  transmettre();
  return recu;
}

// Un modèle créé ou modifié : `{ ancien, modele }`.
export const enregistrerModele = (corps) => remplacer('modeles', '/api/modeles', corps);
export const supprimerModele = (nom) => remplacer('modeles', '/api/modeles/supprimer', { nom });

// Les réglages du projet : les seuls champs changés, `{ accepterRecommandations }` ou
// `{ developpements }`.
export const enregistrerReglages = (corps) => remplacer('reglages', '/api/reglages', corps);

// Une action d'une discussion : envoyer, renvoyer, arrêter, répondre, créer les tickets. La vue
// rendue est rangée sous son identifiant, neuf pour un premier message.
export async function agirSurLaDiscussion(corps) {
  const recu = await poster('/api/discussion', corps);
  actions += 1;
  etat.fils.set(recu.id, recu);
  transmettre();
  return recu;
}

async function envoyer(corps, { delai } = {}) {
  const recu = await poster('/api/kanban', corps, delai);
  actions += 1;
  for (const cle of RENDUES) if (cle in recu) etat[cle] = recu[cle];
  if ('traitement' in recu) delete etat.empechement;
  // L'import apporte aussi un historique, que la réponse ne rend pas : il est relu.
  if (corps.action === 'importer') {
    delete etat.historique;
    relire();
  }
  transmettre();
}
