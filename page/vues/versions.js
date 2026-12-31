// V-009 — Versions : le coût et le temps par tâche livrée, par version de la factory et modèles.
import { estDemande, grouper, parTache, somme, sommeDesCouts } from '../commandes.js';
import { enTete, h, tableau } from '../composants.js';
import { caseTokens, dureeActive, jourCourt, nombre, prix, total } from '../format.js';
import { derniere, preparer } from './statistiques.js';
import { commandesDe } from './ticket.js';

// Des groupes [clé, demandes], le plus récent d'abord.
function groupes(commandes, cle) {
  const demandes = commandes.filter((c) => estDemande(c) && c.taches.length);
  return [...grouper(demandes, cle)].reverse();
}

function parGroupe(liste, nom) {
  const lignes = liste.map(([cle, demandes]) => {
    const n = somme(demandes, (c) => c.taches.length);
    return {
      cle,
      demandes,
      n,
      cout: parTache(sommeDesCouts(demandes), n),
      temps: somme(demandes, (c) => c.actif) / n,
      corrections: somme(demandes, (c) => somme(c.taches, (t) => t.corrections)) / n,
    };
  });
  const max = Math.max(...lignes.map((x) => x.cout.usd));
  const rangee = (x) => {
    // Moins de cinq demandes : trop peu pour comparer.
    const peu = x.demandes.length < 5;
    const trace = h('div', { class: 'trace' });
    trace.style.width = `${(x.cout.usd / max) * 110}px`;
    const periode = `${jourCourt(x.demandes[0].debut)} – ${jourCourt(x.demandes.at(-1).debut)}`;
    return h(
      'tr',
      { class: peu ? 'peu' : null },
      h('td', { class: 'g large' }, h('b', null, x.cle)),
      h('td', { class: 'g' }, periode),
      h('td', null, x.demandes.length + (peu ? ' *' : '')),
      h('td', null, x.n),
      h('td', null, prix(x.cout, { ecrire: total })),
      h('td', { class: 'g part-cout' }, trace),
      h('td', null, caseTokens(x.cout)),
      h('td', null, dureeActive(x.temps)),
      h('td', null, nombre(x.corrections, 2)),
    );
  };
  const tetes = [
    enTete(nom, { classe: 'g' }),
    enTete('Période', { classe: 'g' }),
    enTete('Demandes'),
    enTete('Tâches'),
    enTete('Coût complet par tâche', { classe: 'g', colonnes: 2 }),
    enTete('Tokens par tâche'),
    enTete('Temps par tâche'),
    enTete('Corrections par tâche'),
  ];
  return h('div', { class: 'carte defile' }, tableau(tetes, lignes.map(rangee)));
}

export function vueVersions(etat) {
  const commandes = preparer(commandesDe(etat));
  const factory = groupes(commandes, derniere);
  if (!factory.length) {
    return [
      h(
        'p',
        { class: 'doux' },
        "Rien à comparer pour l'instant : les constructions et les évolutions finies s'ajoutent ici.",
      ),
    ];
  }
  return [
    h(
      'p',
      { class: 'doux intro' },
      "Constructions et évolutions seulement. Les demandes n'ont pas la même taille : le coût et le temps sont donc ramenés à la tâche livrée. Une différence entre deux versions peut aussi venir des demandes elles-mêmes.",
    ),
    h('h2', null, 'Par version de la factory'),
    parGroupe(factory, 'Factory'),
    h('h2', null, 'Par modèles'),
    parGroupe(
      groupes(commandes, (c) => c.modeles || 'inconnus'),
      'Modèles',
    ),
    h('p', { class: 'note' }, '* Moins de 5 demandes : trop peu pour comparer.'),
  ];
}
