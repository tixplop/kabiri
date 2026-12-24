// Lecture à intervalle court de ce que Kabiri donne de la mémoire du projet.

const PERIODE = 1000;
// Au-delà, Kabiri est tenu pour arrêté.
const DELAI = 5000;
const SOURCES = {
  projet: 'projet.json',
  kanban: 'kanban.json',
  suivi: 'suivi.json',
  tests: 'tests.js',
};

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
  try {
    // `tests.js` entoure son JSON d'un appel : testsRecus(…);
    return JSON.parse(texte.replace(/^testsRecus\(|\);\s*$/g, ''));
  } catch {
    return undefined;
  }
}

// Appelle `recevoir` après chaque lecture avec le dernier état connu ; `arrete` quand Kabiri ne
// répond plus.
export function suivre(recevoir) {
  const etat = { arrete: false };
  async function tour() {
    try {
      const valeurs = await Promise.all(Object.values(SOURCES).map(lire));
      Object.keys(SOURCES).forEach((cle, i) => {
        if (valeurs[i] !== undefined) etat[cle] = valeurs[i];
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
