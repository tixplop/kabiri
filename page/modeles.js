// Les règles d'un modèle de ticket (REQ-048), les mêmes que `src/modeles.rs` : ses paramètres
// `${…}` et ce qui le fait refuser, champ par champ. Sans DOM.

// Les longueurs se comptent en unités UTF-16, comme dans le programme.
const TITRE_MAX = 80;
const TEXTE_MAX = 4000;
// Ce qui est cité d'un paramètre mal écrit, au plus, en caractères.
const PASSAGE_MAX = 40;
const BIEN_ECRIT = /^[A-Za-z_][A-Za-z0-9_]*$/;

// Les types d'un paramètre, le premier par défaut.
export const TYPES = [
  { valeur: 'court', libelle: 'Texte court' },
  { valeur: 'long', libelle: 'Texte long' },
  { valeur: 'nombre', libelle: 'Nombre' },
  { valeur: 'date', libelle: 'Date' },
];

export const memeNom = (un, autre) => un.toLowerCase() === autre.toLowerCase();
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
