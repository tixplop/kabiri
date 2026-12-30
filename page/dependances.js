// Ce qu'un ticket attend (REQ-084), sans DOM.

const parNumero = (a, b) => a.id - b.id;
const numeros = (liste) => liste.map((t) => `#${t.id}`).join(', ');

export const attendus = (tickets, t) =>
  tickets.filter((a) => a.statut !== 'fait' && t.depend_de?.includes(a.id)).sort(parNumero);

export function aDeplacer(liste) {
  const aTrier = liste.filter((t) => t.statut === 'à-trier');
  if (!aTrier.length) return null;
  const [sont, les] = aTrier.length > 1 ? ['sont', 'les'] : ['est', 'le'];
  return `${numeros(aTrier)} ${sont} dans «\u00a0À trier\u00a0»\u00a0: mets-${les} dans «\u00a0Prêt\u00a0».`;
}

// Une demande le dit dans « À trier », « Prêt », et dans « Analyse » une fois analysée.
const ditSonAttente = (t) =>
  t.statut === 'à-trier' ||
  t.statut === 'prêt' ||
  (t.statut === 'analyse' && ['terminée', 'échouée'].includes(t.analyse.etat));

export function lignesDAttente(tickets, t) {
  const liste = ditSonAttente(t) ? attendus(tickets, t) : [];
  return liste.length ? [`Attend ${numeros(liste)}`, aDeplacer(liste)].filter(Boolean) : [];
}

// Les lignes d'une livraison, d'une revue ou d'un audit en tête de « Prêt » quand rien n'est en
// développement et que « Analyse » ne contient que des tickets analysés qui en attendent d'autres.
export function retenue(tickets) {
  if (tickets.some((t) => t.statut === 'en-cours')) return null;
  const analyses = tickets
    .filter((t) => t.statut === 'analyse')
    .map((t) => ({ t, liste: ditSonAttente(t) ? attendus(tickets, t) : [] }));
  if (!analyses.length || analyses.some(({ liste }) => !liste.length)) return null;
  const debloquants = [...new Set(analyses.flatMap(({ liste }) => liste))]
    .filter((t) => t.statut === 'à-trier' || t.statut === 'prêt')
    .sort(parNumero);
  return [
    ...analyses.map(({ t, liste }) => `Attend #${t.id}, qui attend ${numeros(liste)}.`),
    ...(debloquants.length
      ? [
          `Pour débloquer, mets ${numeros(debloquants)} dans «\u00a0Prêt\u00a0», au-dessus de ce ticket.`,
        ]
      : []),
  ];
}
