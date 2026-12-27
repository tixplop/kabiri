// V-014 — Configuration : les MCP chargés dans les sessions du projet, et ceux des agents.
import { attente, avis, bouton, h, tableauChoix } from '../composants.js';
import { choisirMcp, lireMcp, SANS_REPONSE } from '../donnees.js';
import { sansPoint } from '../format.js';

const INTRO =
  'Choisis les MCP chargés dans les sessions de ce projet, et ceux que les agents de la factory peuvent utiliser.';
const AIDE =
  'Chaque clic est enregistré tout de suite et vaut à partir de la prochaine session. Une session en cours garde ses MCP.';
const DESIGNER =
  'Le designer peut toujours utiliser playwright pour ses maquettes, sauf si tu le désactives dans les sessions.';
const ETATS = {
  connected: { texte: 'Connecté', variante: 'fait' },
  'needs-auth': { texte: 'À connecter', variante: 'alerte' },
  failed: { texte: 'En échec', variante: 'erreur' },
  pending: { texte: 'Connexion en cours', variante: 'information' },
  disabled: { texte: 'Désactivé dans Claude Code', variante: 'neutre' },
};
const INCONNU = { texte: 'État inconnu', variante: 'neutre' };

// Les envois des choix, un à la fois.
let envois = Promise.resolve();

// Le tableau des MCP, et de quoi redessiner ses lignes ; `figees` quand Kabiri est arrêté.
function choix(mcp, figees) {
  const rangees = [...mcp]
    .sort((a, b) => a.nom.localeCompare(b.nom, 'fr'))
    .map(({ nom, etat, sessions, agents }) => {
      const garde = { sessions, agents };
      // `garde` : le dernier choix enregistré ; `voulu` : celui que montrent les cases.
      return { nom, etat, garde, voulu: garde, erreur: '', echecs: 0 };
    });
  const ligne = ({ nom, etat, voulu, erreur }) => ({
    nom,
    pastille: Object.hasOwn(ETATS, etat) ? ETATS[etat] : INCONNU,
    erreur,
    cases: [
      { nom: `Activer ${nom} dans les sessions`, coche: voulu.sessions },
      {
        nom: `Rendre ${nom} utilisable par les agents`,
        coche: voulu.agents,
        raison: voulu.sessions ? null : 'Désactivé dans les sessions',
      },
    ],
  });
  const confirmation = h('p', { class: 'aide', role: 'status' });
  const table = tableauChoix({
    colonnes: ['MCP', 'Actif dans les sessions', 'Utilisable par les agents'],
    lignes: rangees.map(ligne),
    action: (i, colonne, coche) => {
      const rangee = rangees[i];
      // Désactivé dans les sessions, un MCP est aussi retiré aux agents.
      rangee.voulu =
        colonne === 0
          ? { sessions: coche, agents: coche && rangee.voulu.agents }
          : { ...rangee.voulu, agents: coche };
      rangee.erreur = '';
      dessiner(i);
      envoyer(i);
    },
  });
  // Le tableau rend `disabled` aux seules cases qui ont une raison : à refaire après lui.
  const figer = () => {
    if (!figees()) return;
    for (const saisie of table.element.querySelectorAll('input')) saisie.disabled = true;
  };
  function dessiner(i) {
    table.maj(i, ligne(rangees[i]));
    figer();
  }
  function envoyer(i) {
    const rangee = rangees[i];
    const { voulu, echecs } = rangee;
    envois = envois.then(async () => {
      // Demandé avant un échec de la ligne : ses cases sont revenues en arrière.
      if (echecs !== rangee.echecs) return;
      confirmation.textContent = '';
      try {
        await choisirMcp({ nom: rangee.nom, ...voulu });
        rangee.garde = voulu;
        confirmation.textContent = `Choix enregistré pour ${rangee.nom}.`;
      } catch (erreur) {
        const cause = erreur.sansReponse ? SANS_REPONSE : sansPoint(erreur.message);
        rangee.echecs += 1;
        rangee.voulu = rangee.garde;
        rangee.erreur = `Choix non enregistré\u00a0: ${cause}. Réessaie.`;
        dessiner(i);
      }
    });
  }
  return {
    carte: h(
      'div',
      { class: 'carte' },
      h('p', null, INTRO),
      h('p', { class: 'aide' }, AIDE),
      table.element,
      confirmation,
      mcp.some((m) => m.nom === 'playwright') ? h('p', { class: 'aide' }, DESIGNER) : null,
    ),
    redessiner: () => {
      for (const i of rangees.keys()) dessiner(i);
    },
  };
}

// Une ouverture de l'onglet : la liste est lue une fois, puis à chaque « Réessayer ». Sa réponse,
// arrivée après un changement d'onglet, ne dessine que dans les nœuds quittés.
function ouvrir() {
  const titre = h('h2', { tabindex: '-1' }, 'Configuration du projet');
  const element = h('section', null, titre);
  let arrete = false;
  // `à lire`, `lecture`, `perdue` (Kabiri n'a pas répondu) ou `montrée`.
  let liste = 'à lire';
  // La lecture attendue : la réponse d'une autre est ignorée.
  let attendue = 0;
  let redessiner = () => {};

  const montrer = (...blocs) => {
    redessiner = () => {};
    while (titre.nextSibling) titre.nextSibling.remove();
    element.append(...blocs);
  };
  const reessayer = (texte) =>
    avis({
      ...texte,
      echec: true,
      action: bouton('Réessayer', {
        action: () => {
          lire();
          titre.focus();
        },
      }),
    });

  function resultat({ etat, cause, mcp }) {
    if (etat === 'illisible') {
      montrer(reessayer({ debut: 'Aucune session ne démarre.', texte: cause }));
    } else if (etat !== 'lu') {
      const texte = `${sansPoint(cause)}. Tes choix enregistrés n'ont pas changé.`;
      montrer(reessayer({ debut: "La liste des MCP n'a pas pu être lue.", texte }));
    } else if (!mcp.length) {
      const vide =
        'Aucun MCP dans ce projet. Ajoute-en un dans Claude Code, puis rouvre cet onglet.';
      montrer(h('p', { class: 'doux' }, vide));
    } else {
      const tableau = choix(mcp, () => arrete);
      montrer(tableau.carte);
      redessiner = tableau.redessiner;
    }
  }

  async function lire() {
    attendue += 1;
    const rang = attendue;
    liste = 'lecture';
    montrer(attente('Lecture des MCP dans Claude Code…'));
    const vue = await lireMcp();
    if (rang !== attendue) return;
    liste = vue.etat === 'perdue' ? 'perdue' : 'montrée';
    resultat(vue);
  }

  // À chaque dessin de la page. Kabiri arrêté, la liste affichée reste, sans rien à actionner ;
  // pas encore lue, il n'en reste que le titre et elle part à son retour.
  function suivre(arretee) {
    const change = arretee !== arrete;
    arrete = arretee;
    if (arrete && liste !== 'montrée') {
      attendue += 1;
      liste = 'à lire';
      montrer();
    } else if (!arrete && liste === 'à lire') {
      lire();
    } else if (change) {
      for (const b of element.querySelectorAll('button')) b.disabled = arrete;
      redessiner();
    }
  }

  return { element, suivre };
}

// L'ouverture affichée.
let ouverte;

export function vueConfiguration(etat) {
  // Ses nœuds sortis de la page, l'onglet a été quitté : il est rouvert.
  if (!ouverte?.element.isConnected) ouverte = ouvrir();
  ouverte.suivre(etat.arrete);
  return [ouverte.element];
}
