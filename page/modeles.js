// Les règles d'un modèle de ticket, sans DOM : ses paramètres `${…}` et ce qui le fait refuser,
// champ par champ, les mêmes que `src/modeles.rs` (REQ-048) ; puis, pour en faire un ticket, les
// valeurs saisies et leur remplacement (REQ-049).

// Les longueurs se comptent en unités UTF-16, comme dans le programme.
const TITRE_MAX = 80;
const TEXTE_MAX = 4000;
// Ce qui est cité d'un paramètre mal écrit, au plus, en caractères.
const PASSAGE_MAX = 40;
const NOM = '[A-Za-z_][A-Za-z0-9_]*';
const BIEN_ECRIT = new RegExp(`^${NOM}$`);
const PARAMETRE = new RegExp(`\\$\\{(${NOM})\\}`, 'g');
// Chiffres, un `-` devant, une virgule ou un point.
const NOMBRE = /^-?\d+([.,]\d+)?$/;
// Ce que rend un champ date, sauf pour une année de plus de quatre chiffres.
const DATE = /^\d{4}-\d{2}-\d{2}$/;

// Les types d'un paramètre, le premier par défaut.
export const TYPES = [
  { valeur: 'court', libelle: 'Texte court' },
  { valeur: 'long', libelle: 'Texte long' },
  { valeur: 'nombre', libelle: 'Nombre' },
  { valeur: 'date', libelle: 'Date' },
];

export const memeNom = (un, autre) => un.toLowerCase() === autre.toLowerCase();
// Dans l'ordre alphabétique, celui des listes de la page.
export const parNom = (modeles) => [...modeles].sort((a, b) => a.nom.localeCompare(b.nom, 'fr'));
const enUneLigne = (texte) => texte.split(/\s+/).filter(Boolean).join(' ');

// Les paramètres bien écrits de ce texte, et le premier passage mal écrit.
function relever(texte) {
  const noms = [];
  let fautif;
  for (let i = texte.indexOf('${'); i >= 0; i = texte.indexOf('${', i + 2)) {
    const ligne = texte.slice(i).split(/\r?\n/)[0];
    const fin = ligne.indexOf('}');
    const nom = fin < 0 ? '' : ligne.slice(2, fin);
    if (BIEN_ECRIT.test(nom)) noms.push(nom);
    else fautif ??= [...(fin < 0 ? ligne : ligne.slice(0, fin + 1))].slice(0, PASSAGE_MAX).join('');
  }
  return { noms, fautif };
}

// Une fois chacun, dans l'ordre de leur première apparition, le titre avant le texte.
export const parametresDe = (titre, texte) => [
  ...new Set([...relever(enUneLigne(titre)).noms, ...relever(texte.trim()).noms]),
];

const malEcrit = (texte) => {
  const { fautif } = relever(texte);
  return fautif === undefined
    ? undefined
    : `« ${fautif} » est mal écrit. Utilise des lettres sans accent, des chiffres et _, sans commencer par un chiffre.`;
};

// Le message de chaque champ en faute. `autres` : les noms des autres modèles.
export function erreursModele(saisie, autres = []) {
  const nom = saisie.nom.trim();
  const titre = enUneLigne(saisie.titre);
  const texte = saisie.texte.trim();
  const erreurs = {
    nom:
      (!nom && 'Donne un nom au modèle.') ||
      (nom.length > TITRE_MAX && 'Nom trop long : 80 caractères au plus.') ||
      (autres.some((a) => memeNom(a, nom)) && 'Ce nom est déjà pris. Choisis-en un autre.'),
    titre:
      (titre.length > TITRE_MAX && 'Titre trop long : 80 caractères au plus.') || malEcrit(titre),
    texte:
      (!texte && 'Écris la demande du modèle.') ||
      (texte.length > TEXTE_MAX && 'Demande trop longue : 4 000 caractères au plus.') ||
      malEcrit(texte),
  };
  return Object.fromEntries(Object.entries(erreurs).filter(([, message]) => message));
}

// La valeur d'un champ rempli, `{ valeur }`, ou le message qui le refuse, `{ erreur }`. Un texte
// est repris tel quel. `incomplete` : `validity.badInput`, une date commencée sans être finie.
export function lireValeur({ nom, type }, saisie, incomplete = false) {
  const dateIncomplete = { erreur: `« ${nom} » doit être une date complète.` };
  if (incomplete) return dateIncomplete;
  const valeur = type === 'nombre' ? saisie.trim() : saisie;
  if (!valeur.trim()) return { erreur: `Remplis « ${nom} ».` };
  if (type === 'date' && !DATE.test(valeur)) return dateIncomplete;
  if (type === 'nombre' && !NOMBRE.test(valeur)) {
    return { erreur: `« ${nom} » doit être un nombre, par exemple 12 ou -2,5.` };
  }
  return { valeur };
}

// Le titre et le texte d'un modèle, chaque `${nom}` remplacé par sa valeur (`valeurs` : une
// `Map`). Un seul passage, par une fonction : ce qu'une valeur contient n'est pas relu (DEC-035).
export function remplir({ titre, texte }, valeurs) {
  const remplace = (modele) => modele.replace(PARAMETRE, (tout, nom) => valeurs.get(nom) ?? tout);
  return { titre: remplace(titre), texte: remplace(texte) };
}
