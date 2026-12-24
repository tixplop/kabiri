// Lecture à intervalle court de ce que Kabiri donne de la mémoire du projet, et envoi des actions
// sur les tickets.
import { lireCommandes } from './commandes.js';

const PERIODE = 1000;
// Au-delà, Kabiri est tenu pour arrêté.
const DELAI = 5000;
const SOURCES = {
  projet: 'projet.json',
  kanban: 'kanban.json',
  suivi: 'suivi.json',
  tests: 'tests.js',
  historique: 'historique.js',
  revues: 'revues.json',
  traitement: 'traitement.json',
  atelier: 'atelier.json',
  budget: 'budget.json',
};
// Ce que rend aussi une action : une lecture partie avant elle ne le défait pas.
const RENDUES = ['projet', 'kanban', 'traitement', 'atelier'];
const ARRET = 'Kabiri ne répond pas. Relance kabiri, puis réessaie.';
// L'envoi attend le verrou des tickets : plus longtemps qu'une lecture.
const DELAI_ENVOI = 30_000;

const etat = { arrete: false };
let recevoir = () => {};
// Compte les actions : une lecture partie avant l'une d'elles ne la défait pas.
let actions = 0;
// L'historique ne fait que grandir : il n'est relu que s'il change.
let historique = { texte: '', commandes: [] };

function commandes(texte) {
  if (texte !== historique.texte) historique = { texte, commandes: lireCommandes(texte) };
  return historique.commandes;
}

// La valeur d'un fichier, `null` s'il n'existe pas, `undefined` s'il est illisible.
async function lire(nom) {
  const reponse = await fetch(`/donnees/${nom}`, {
    cache: 'no-store',
    signal: AbortSignal.timeout(DELAI),
  });
  // L'appareil n'est plus connecté : la page de saisie le remplace.
  if (reponse.status === 401) location.reload();
  if (reponse.status === 403) throw new Error('accès fermé');
  if (reponse.status === 204) return null;
  if (!reponse.ok) return undefined;
  const texte = await reponse.text();
  if (nom === SOURCES.historique) return commandes(texte);
  try {
    // `tests.js` entoure son JSON d'un appel : testsRecus(…);
    return JSON.parse(texte.replace(/^testsRecus\(|\);\s*$/g, ''));
  } catch {
    return undefined;
  }
}

// Appelle `surLecture` après chaque lecture avec le dernier état connu, toujours le même objet ;
// `arrete` quand Kabiri ne répond plus.
export function suivre(surLecture) {
  recevoir = surLecture;
  async function tour() {
    const avant = actions;
    try {
      const valeurs = await Promise.all(Object.values(SOURCES).map(lire));
      Object.keys(SOURCES).forEach((cle, i) => {
        const depassee = RENDUES.includes(cle) && actions !== avant;
        if (valeurs[i] !== undefined && !depassee) etat[cle] = valeurs[i];
      });
      etat.arrete = false;
    } catch {
      etat.arrete = true;
    }
    // Programmée avant : une vue en erreur n'arrête pas la lecture.
    setTimeout(tour, PERIODE);
    if (etat.projet) recevoir(etat);
  }
  tour();
}

// Une action sur les tickets ou leur traitement ; la page montre aussitôt l'état rendu.
// Un refus est une erreur ; `sansReponse` la distingue quand Kabiri n'a rien répondu.
// `delai` : `null` pour attendre la réponse aussi longtemps qu'il le faut.
export async function agir(corps, { delai = DELAI_ENVOI } = {}) {
  let reponse;
  let recu;
  try {
    reponse = await fetch('/api/kanban', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(corps),
      signal: delai === null ? undefined : AbortSignal.timeout(delai),
    });
    if (reponse.status === 401) location.reload();
    recu = await reponse.json();
  } catch {
    throw Object.assign(new Error(ARRET), { sansReponse: true });
  }
  if (!reponse.ok) throw new Error(recu.erreur);
  actions += 1;
  for (const cle of RENDUES) if (cle in recu) etat[cle] = recu[cle];
  recevoir(etat);
}
