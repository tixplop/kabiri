// V-016 — La proposition de tickets, entre le fil et la saisie : construite une fois par
// identifiant, ses retouches et ses tickets ouverts restent d'un dessin à l'autre.
import { avis, proposition } from '../composants.js';

// La proposition à l'écran : `{ id, composant, creee }`.
let posee = null;

// À chaque lecture, onglet ouvert ou non : des tickets créés pendant qu'on est ailleurs comptent.
export function suivreProposition(recue) {
  if (recue && recue.id === posee?.id) posee.creee = Boolean(recue.tickets);
}

function remplacer(recue, saisie) {
  const ancienne = posee;
  const composant = proposition({ demandes: recue.demandes, texteMax: recue.texte_max });
  // La création n'est pas encore branchée : le bouton reste inactif.
  composant.arreter(true);
  posee = { id: recue.id, composant, creee: Boolean(recue.tickets) };
  const yEtait = ancienne?.composant.element.contains(document.activeElement);
  if (ancienne && !ancienne.creee && ancienne.composant.retouchee()) {
    composant.avertir(
      avis({
        debut: 'Nouvelle proposition.',
        texte: 'Elle remplace la précédente. Tes retouches sont perdues.',
      }),
    );
  }
  ancienne?.composant.element.remove();
  saisie.before(composant.element);
  if (yEtait) composant.element.querySelector('h2').focus({ preventScroll: true });
}

// Met la proposition lue avant `saisie`, ou retire celle qui n'est plus là.
export function poserProposition(recue, saisie) {
  if (!recue) {
    posee?.composant.element.remove();
    posee = null;
    return;
  }
  if (recue.id !== posee?.id) remplacer(recue, saisie);
  suivreProposition(recue);
  // L'avis de remplacement ne dure que jusqu'à la création.
  if (posee.creee) posee.composant.avertir();
}

// À appeler avant de changer le fil : rend de quoi remettre à sa place à l'écran ce qui a le focus
// dans la proposition.
export function retenirLaPlace() {
  const actif = document.activeElement;
  if (!posee?.composant.element.contains(actif)) return () => {};
  const haut = actif.getBoundingClientRect().top;
  return () => {
    if (actif.isConnected) scrollBy(0, actif.getBoundingClientRect().top - haut);
  };
}
