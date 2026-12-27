// V-015 — le panneau d'un modèle de ticket : le créer, le modifier ou le supprimer (REQ-048).
import { bouton, champ, elementDeListe, h, listeElements } from '../composants.js';
import { enregistrerModele, SANS_REPONSE, supprimerModele } from '../donnees.js';
import { pluriel } from '../format.js';
import { erreursModele, memeNom, parametresDe, TYPES } from '../modeles.js';
import { quandEnvoyable } from './question.js';
import { EXEMPLE_TITRE, envoyer, montrer } from './ticket.js';

const AIDE =
  "Écris ${nom_du_parametre} à la place de ce qui change d'un ticket à l'autre. Le nom prend des lettres sans accent, des chiffres et _.";

const compte = (n) => {
  if (!n) return 'Aucun paramètre.';
  const choisir = n > 1 ? 'Choisis le type de chacun.' : 'Choisis son type.';
  return `${pluriel(n, 'paramètre')} ${n > 1 ? 'trouvés' : 'trouvé'}. ${choisir}`;
};

// `modele` : celui à modifier, absent pour un nouveau. `enregistre` et `supprime` : appelées avec
// son nom, une fois le changement fait et le panneau fermé.
export function ouvrirModeleDeTicket(etat, modele, { enregistre, supprime }) {
  const champs = {
    nom: champ({ libelle: 'Nom du modèle', valeur: modele?.nom }),
    titre: champ({
      libelle: 'Titre du ticket (facultatif)',
      valeur: modele?.titre,
      exemple: EXEMPLE_TITRE,
    }),
    texte: champ({ libelle: 'Demande', variante: 'haute', valeur: modele?.texte, aide: AIDE }),
  };
  const nombre = h('p', { class: 'aide', role: 'status' });
  const liste = listeElements([]);

  // Une ligne par nom rencontré, gardée : retiré puis réécrit, il retrouve son type.
  const rangees = new Map();
  const rangee = (nom, type) => {
    if (!rangees.has(nom)) {
      const { saisie } = champ({
        libelle: `Type de ${nom}`,
        libelleCache: true,
        variante: 'liste-large',
        options: TYPES,
        valeur: type,
      });
      const element = elementDeListe({ nom: h('code', null, nom), controle: saisie });
      rangees.set(nom, { element, saisie });
    }
    return rangees.get(nom);
  };
  for (const { nom, type } of modele?.parametres ?? []) rangee(nom, type);

  let noms = [];
  // La ligne d'un nom qui reste est la même, parfois remontée : sa liste garde son choix.
  function suivreSaisie() {
    noms = parametresDe(champs.titre.saisie.value, champs.texte.saisie.value);
    noms.forEach((nom, i) => {
      const { element } = rangee(nom);
      if (liste.children[i] !== element) liste.insertBefore(element, liste.children[i] ?? null);
    });
    while (liste.children.length > noms.length) liste.lastElementChild.remove();
    liste.hidden = !noms.length;
    const message = compte(noms.length);
    if (nombre.textContent !== message) nombre.textContent = message;
  }
  for (const c of [champs.titre, champs.texte]) c.saisie.addEventListener('input', suivreSaisie);
  suivreSaisie();

  const saisie = () => ({
    nom: champs.nom.saisie.value,
    titre: champs.titre.saisie.value,
    texte: champs.texte.saisie.value,
  });
  // Faux si un champ est en faute : chacun montre son message et le premier a le focus.
  function verifier() {
    const autres = (etat.modeles.modeles ?? [])
      .map((m) => m.nom)
      .filter((nom) => !modele || !memeNom(nom, modele.nom));
    const erreurs = erreursModele(saisie(), autres);
    for (const [cle, c] of Object.entries(champs)) c.montrer(erreurs[cle]);
    const [premier] = Object.keys(erreurs);
    champs[premier]?.saisie.focus();
    return !premier;
  }

  // Attend ce changement, puis appelle `fini` une fois le panneau fermé. `echec` : le début du
  // message quand Kabiri n'a rien répondu.
  async function changer(changement, echec, fini) {
    try {
      await changement;
    } catch (erreur) {
      if (!erreur.sansReponse) throw erreur;
      throw new Error(`${echec}\u00a0: ${SANS_REPONSE}. Réessaie.`);
    }
    // Fermé par Échap pendant l'envoi, il n'annoncera plus sa fermeture.
    if (p.element.open) p.element.addEventListener('close', fini, { once: true });
    else fini();
  }

  function enregistrer() {
    const envoye = saisie();
    const parametres = noms.map((nom) => ({ nom, type: rangee(nom).saisie.value }));
    return changer(
      enregistrerModele({ ancien: modele?.nom, modele: { ...envoye, parametres } }),
      'Modèle non enregistré',
      () => enregistre(envoye.nom.trim()),
    );
  }

  // Aucun champ n'est contrôlé : c'est le modèle enregistré qui part.
  function boutonSupprimer() {
    const envoi = envoyer(() =>
      changer(supprimerModele(modele.nom), 'Modèle non supprimé', () => supprime(modele.nom)),
    );
    const question = `Supprimer le modèle «\u00a0${modele.nom}\u00a0» ? C'est définitif. Les tickets déjà créés ne changent pas.`;
    return quandEnvoyable(
      etat,
      bouton('Supprimer le modèle', {
        action: (evenement) => confirm(question) && envoi(evenement),
      }),
    );
  }

  const envoi = envoyer(enregistrer);
  const action = quandEnvoyable(
    etat,
    bouton('Enregistrer le modèle', {
      principal: true,
      action: (evenement) => {
        p.signaler('');
        if (verifier()) envoi(evenement);
      },
    }),
  );
  const p = montrer({
    titre: modele ? 'Modifier le modèle' : 'Nouveau modèle',
    contenu: [
      champs.nom.element,
      champs.titre.element,
      champs.texte.element,
      h('h2', null, 'Paramètres'),
      nombre,
      liste,
    ],
    actions: [action, modele ? boutonSupprimer() : null],
  });
  champs.nom.saisie.focus();
}
