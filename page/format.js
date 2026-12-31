// Dates, durées et montants, écrits de la même façon dans toutes les vues. Seul ce module convertit
// les coûts, gardés en dollars, en euros.

export const nombre = (x, decimales = 0) =>
  x.toLocaleString('fr-FR', {
    minimumFractionDigits: decimales,
    maximumFractionDigits: decimales,
  });

// Le taux de Kabiri, en euros pour 1 dollar. Source : Banque centrale européenne, taux de référence
// du 30/12/2026, 1 € = 1,0597 $
// (https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml), inversé : 0.9437.
const TAUX_KABIRI = { valeur: 0.9437, date: '2026-12-30' };
let taux = TAUX_KABIRI;

// `choix` : `{ valeur, date }` des réglages du projet ; sans lui, le taux de Kabiri.
export const reglerLeTaux = (choix) => {
  taux = choix ?? TAUX_KABIRI;
};
export const tauxUtilise = () => ({ ...taux, choisi: taux !== TAUX_KABIRI });
export const ecrireTaux = (valeur) =>
  valeur.toLocaleString('fr-FR', { minimumFractionDigits: 2, maximumFractionDigits: 20 });
export const eurosPourUnDollar = () => `${ecrireTaux(taux.valeur)}\u00a0€ pour 1 dollar`;
export const enEuros = (usd) => usd * taux.valeur;
// Le taux saisi ; `null` quand ce n'est pas un nombre plus grand que 0.
export const lireTaux = (texte) => {
  const saisi = texte.trim();
  // Chiffres et virgule ou point seulement : « 1e3 », « 0x1 » et « Infinity » sont du texte.
  const valeur = /^\d*[.,]?\d+$/.test(saisi) ? Number(saisi.replace(',', '.')) : 0;
  return valeur > 0 && Number.isFinite(valeur) ? valeur : null;
};

export const montant = (usd) => {
  const euros = enEuros(usd);
  return euros > 0 && euros < 0.01 ? '< 0,01\u00a0€' : `${nombre(euros, 2)}\u00a0€`;
};

// Un coût cumulé : sans les centimes à partir de mille euros.
export const total = (usd) =>
  enEuros(usd) >= 1000 ? `${nombre(enEuros(usd))}\u00a0€` : montant(usd);

// Un coût réel : « + » quand des appels n'ont pas de tarif (`sans`), puis `suite`.
export const prix = ({ usd, sans }, { suite, ecrire = montant } = {}) =>
  [`${ecrire(usd)}${sans ? ' +' : ''}`, suite].filter(Boolean).join(' ');

export const pourcentage = (valeur) => `${valeur}\u00a0%`;

export const tokens = (n) => {
  // Dès 999 500, l'arrondi en milliers écrirait « 1 000 k ».
  if (n >= 999_500) return `${nombre(n / 1e6, 1)}\u00a0M`;
  return n >= 1e3 ? `${nombre(n / 1e3)}\u00a0k` : nombre(n);
};

export const nTokens = (n) => `${tokens(n)}\u00a0tokens`;
// Les tokens de ce coût se disent s'ils sont connus, et dès qu'il n'est plus à zéro.
const aDire = ({ usd, sans, tokens: n }) => n != null && Boolean(usd || sans);
// Les tokens à dire à côté de ce coût, sinon `null`.
export const tokensDits = (cout) => (aDire(cout) ? nTokens(cout.tokens) : null);
// Les mêmes dans leur colonne d'un tableau, sinon « – ».
export const caseTokens = (cout) => (aDire(cout) ? tokens(cout.tokens) : '–');
// Un coût réel et ses tokens : la ligne ne se coupe qu'avant ces derniers.
export const prixEtTokens = (cout, options) => {
  const montre = prix(cout, options);
  const dits = tokensDits(cout);
  return dits ? `${montre.replaceAll(' ', '\u00a0')}\u00a0· ${dits}` : montre;
};

// « 42 s », « 38 min », « 2 h 05 ».
export function duree(millisecondes) {
  const secondes = Math.max(0, Math.floor(millisecondes / 1000));
  if (secondes < 60) return `${secondes} s`;
  const minutes = Math.floor(secondes / 60);
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, '0')}`;
}

// Le temps d'une commande, en secondes, arrondi à la minute la plus proche.
export function dureeActive(secondes) {
  const minutes = Math.round(secondes / 60);
  return duree((minutes < 1 ? Math.round(secondes) : minutes * 60) * 1000);
}

// « 08/12 ».
export const jourCourt = (iso) =>
  new Date(iso).toLocaleDateString('fr-FR', { day: '2-digit', month: '2-digit' });

// « 18 déc. », avec l'année si ce n'est pas celle en cours ; `date` : AAAA-MM-JJ.
export function jour(date) {
  if (!date) return '';
  const annee = date.startsWith(String(new Date().getFullYear())) ? undefined : 'numeric';
  return new Date(`${date}T12:00:00`).toLocaleDateString('fr-FR', {
    day: 'numeric',
    month: 'short',
    year: annee,
  });
}

// « 31 décembre 2026 » ; `date` : AAAA-MM-JJ.
export const dateEntiere = (date) =>
  new Date(`${date}T12:00:00`).toLocaleDateString('fr-FR', {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
  });

// L'heure à celle de l'appareil, et avant elle le jour, vide pour aujourd'hui.
function jourEtHeure(iso) {
  const date = new Date(iso);
  const heure = date.toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' });
  const aujourdhui = date.toDateString() === new Date().toDateString();
  // « fr-CA » écrit AAAA-MM-JJ.
  return [aujourdhui ? '' : jour(date.toLocaleDateString('fr-CA')), heure];
}

// « 14:02 » ; un autre jour : « 26 déc., 14:02 ».
export function heureMessage(iso) {
  const [autreJour, heure] = jourEtHeure(iso);
  return autreJour ? `${autreJour}, ${heure}` : heure;
}

// « à 20:00 » ; un autre jour : « le 2 janv. à 09:00 ».
export function heureDeRetour(iso) {
  const [autreJour, heure] = jourEtHeure(iso);
  return autreJour ? `le ${autreJour} à ${heure}` : `à ${heure}`;
}

// La limite d'usage d'une activité coupée : son nom, et la fin quand elle est connue.
export const finDeLimite = ({ nom, fin }) => (fin ? `${nom}, fin ${heureDeRetour(fin)}` : nom);

// Ce qui a interrompu une activité que seul un clic reprend.
export const rienNeReprend = (constat) => `${constat}. Rien ne reprend sans toi.`;

export const dateHeure = (iso, second) =>
  new Date(iso).toLocaleString('fr-FR', {
    day: '2-digit',
    month: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second,
  });
// « 14:20:51 », à l'heure de l'appareil.
export const heureSeconde = (iso) => new Date(iso).toLocaleTimeString('fr-FR');

export const dateHeureSeconde = (iso) => dateHeure(iso, '2-digit');

// « 12 décembre à 14:03 ».
export const quand = (iso) =>
  new Date(iso).toLocaleString('fr-FR', {
    day: 'numeric',
    month: 'long',
    hour: '2-digit',
    minute: '2-digit',
  });

export const pluriel = (n, mot) => `${n} ${mot}${n > 1 ? 's' : ''}`;
// La longueur permise au titre d'un ticket, et son écriture sur une ligne : comme Kabiri.
export const TITRE_MAX = 80;
export const enUneLigne = (texte) => texte.split(/\s+/).filter(Boolean).join(' ');
// Une cause sans son point final, pour la placer dans une phrase.
export const sansPoint = (cause) => cause.replace(/[.\s]+$/, '');

// Les premiers fichiers d'une liste, puis « et N autres ».
const FICHIERS = 5;
export function abreger(fichiers) {
  const autres = fichiers.length - FICHIERS;
  return autres > 0 ? [...fichiers.slice(0, FICHIERS), `et ${pluriel(autres, 'autre')}`] : fichiers;
}

// Le nom d'une commande de la factory.
export const COMMANDES = {
  build: 'Construction',
  ideate: 'Atelier',
  improve: 'Évolution',
  release: 'Livraison',
  review: 'Revue',
  security: 'Audit de sécurité',
  adopt: 'Prise en charge',
};

// Le nom de la colonne du kanban où est un ticket.
export const STATUTS = {
  'à-trier': 'À trier',
  prêt: 'Prêt',
  analyse: 'Analyse',
  'en-cours': 'Développement',
  fait: 'Fait',
};

// La cause d'un ticket arrêté à la main (`tickets::ARRETE`).
export const ARRETE = 'arrêté à ta demande';
