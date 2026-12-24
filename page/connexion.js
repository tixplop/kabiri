// V-001 — connexion : envoi du mot de passe, essais restants et attente. Sans mot de passe, la
// page ne porte que le logo.
import { bouton, champ, chargement, h, marque } from './composants.js';

const carte = document.querySelector('.carte');
carte.prepend(marque(carte.querySelector('h1')));
// Vide sans mot de passe.
if (carte.dataset.attente) poserSaisie(Number(carte.dataset.attente));

function poserSaisie(attente) {
  const motDePasse = champ({ libelle: 'Mot de passe', variante: 'motdepasse' });
  const { saisie } = motDePasse;
  saisie.setAttribute('autocomplete', 'current-password');
  const erreur = motDePasse.element.querySelector('[role=alert]');
  const envoyer = bouton('Ouvrir la page', { principal: true, action: ouvrir });
  saisie.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') ouvrir();
  });
  carte.append(motDePasse.element, h('div', { class: 'actions' }, envoyer));

  // Champ et bouton désactivés le temps du décompte.
  function attendre(secondes) {
    const fin = Date.now() + secondes * 1000;
    const message = () => `Trop d'essais. Réessaie dans ${Math.ceil((fin - Date.now()) / 1000)} s.`;
    saisie.value = '';
    motDePasse.signaler(message());
    saisie.disabled = true;
    envoyer.disabled = true;
    const decompte = setInterval(() => {
      if (Date.now() < fin) {
        // Le lecteur d'écran a annoncé le début : il ne répète pas chaque seconde.
        erreur.setAttribute('aria-live', 'off');
        erreur.textContent = message();
        return;
      }
      clearInterval(decompte);
      erreur.removeAttribute('aria-live');
      motDePasse.signaler();
      saisie.disabled = false;
      envoyer.disabled = false;
      saisie.focus();
    }, 1000);
  }

  async function ouvrir() {
    if (envoyer.disabled) return;
    if (!saisie.value) {
      motDePasse.signaler('Écris le mot de passe.');
      return;
    }
    motDePasse.signaler();
    const finir = chargement(envoyer);
    let statut;
    let texte;
    try {
      const reponse = await fetch('/connexion', { method: 'POST', body: saisie.value });
      statut = reponse.status;
      texte = await reponse.text();
    } catch {
      // Kabiri arrêté : le message ci-dessous le dit.
    }
    if (statut === 204) {
      location.reload();
      return;
    }
    finir();
    if (statut === 401) {
      saisie.value = '';
      const essais = `${texte} essai${texte === '1' ? '' : 's'}`;
      motDePasse.signaler(`Mot de passe faux. Encore ${essais} avant 1 minute d'attente.`);
    } else if (statut === 429) {
      attendre(Number(texte));
    } else {
      motDePasse.signaler("Kabiri ne répond pas. Vérifie qu'il tourne sur ton poste.");
    }
  }

  if (attente > 0) attendre(attente);
  else saisie.focus();
}
