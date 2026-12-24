// Dates, durées et montants, écrits de la même façon dans toutes les vues.

export const nombre = (x, decimales = 0) =>
  x.toLocaleString('fr-FR', {
    minimumFractionDigits: decimales,
    maximumFractionDigits: decimales,
  });

export const montant = (usd) =>
  usd > 0 && usd < 0.01 ? '< 0,01\u00a0$' : `${nombre(usd, 2)}\u00a0$`;

export const pourcentage = (valeur) => `${valeur}\u00a0%`;

export const tokens = (n) => {
  if (n >= 1e6) return `${nombre(n / 1e6, 1)}\u00a0M`;
  return n >= 1e3 ? `${nombre(n / 1e3)}\u00a0k` : nombre(n);
};

// « 42 s », « 38 min », « 2 h 05 ».
export function duree(millisecondes) {
  const secondes = Math.max(0, Math.floor(millisecondes / 1000));
  if (secondes < 60) return `${secondes} s`;
  const minutes = Math.floor(secondes / 60);
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, '0')}`;
}

export const dateHeure = (iso) =>
  new Date(iso).toLocaleString('fr-FR', {
    day: '2-digit',
    month: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });

// « 12 décembre à 14:03 ».
export const quand = (iso) =>
  new Date(iso).toLocaleString('fr-FR', {
    day: 'numeric',
    month: 'long',
    hour: '2-digit',
    minute: '2-digit',
  });

export const pluriel = (n, mot) => `${n} ${mot}${n > 1 ? 's' : ''}`;

// Le nom d'une commande de la factory.
export const COMMANDES = {
  build: 'Construction',
  ideate: 'Atelier',
  improve: 'Évolution',
  release: 'Livraison',
  review: 'Revue',
  security: 'Audit de sécurité',
};
