// C-021 — Toasts : la pile `.toasts` de la page annonce ce qui vient d'arriver.
import { h, logo, rendreFocus, toastActif } from './composants.js';

const DUREE = 8000;
const MAXIMUM = 3;
// Les fonctions qui retirent les toasts présents, le plus ancien d'abord.
const presents = [];
// Ce qui avait le focus avant la pile.
let avant = null;

// Ajoute un toast en bas de la pile et rend la fonction qui le retire. `attend` : il attend
// l'humain. Un clic le ferme puis appelle `action`.
export function toast({ titre, texte, attend = false, action }) {
  const element = h(
    'button',
    { type: 'button', class: attend ? 'toast attend' : 'toast' },
    logo({ 'aria-hidden': 'true' }),
    h('span', null, h('b', null, titre), h('span', { class: 'texte' }, texte)),
  );
  let survole = false;
  let cible = false;
  let reste = DUREE;
  let depuis = 0;
  let minuteur = null;
  const retirer = () => {
    const rang = presents.indexOf(retirer);
    if (rang < 0) return;
    presents.splice(rang, 1);
    clearTimeout(minuteur);
    document.removeEventListener('visibilitychange', suivre);
    const actif = document.activeElement === element;
    element.remove();
    if (!actif) return;
    rendreFocus(avant);
    avant = null;
  };
  // Le décompte s'arrête au survol, au focus et page masquée ; il reprend avec le temps restant.
  const suivre = () => {
    if (!presents.includes(retirer)) return;
    const arret = survole || cible || document.hidden;
    if (arret && minuteur !== null) {
      clearTimeout(minuteur);
      minuteur = null;
      reste -= performance.now() - depuis;
    } else if (!arret && minuteur === null) {
      depuis = performance.now();
      minuteur = setTimeout(retirer, reste);
    }
  };
  const survoler = (valeur) => () => {
    survole = valeur;
    suivre();
  };
  element.addEventListener('pointerenter', survoler(true));
  element.addEventListener('pointerleave', survoler(false));
  element.addEventListener('focus', ({ relatedTarget }) => {
    // Sans élément précédent (pile déplacée avec un panneau), l'ancien reste retenu.
    if (relatedTarget && !relatedTarget.closest('.toasts')) avant = relatedTarget;
    // Retenu sur le toast pour un panneau qui s'ouvre pendant qu'il a le focus (C-009).
    element.avantLaPile = avant;
    cible = true;
    suivre();
  });
  element.addEventListener('blur', ({ relatedTarget }) => {
    cible = false;
    suivre();
    if (relatedTarget?.closest('.toasts')) return;
    // Oublié si le focus a vraiment quitté la pile : après un déplacement avec un panneau, un
    // toast l'a repris avant cette microtâche.
    queueMicrotask(() => {
      if (!toastActif()) avant = null;
    });
  });
  // Le focus revient avant l'action : un panneau qu'elle ouvre le rendra au bon endroit.
  element.addEventListener('click', () => {
    retirer();
    action();
  });
  document.addEventListener('visibilitychange', suivre);
  presents.push(retirer);
  document.querySelector('.toasts').append(element);
  suivre();
  if (presents.length > MAXIMUM) presents[0]();
  return retirer;
}
