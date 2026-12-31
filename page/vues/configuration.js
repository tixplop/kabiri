// V-014 — Configuration : les recommandations que Kabiri suit seul, le nombre de développements en
// même temps, le taux de l'euro, les modèles de tickets du projet, puis les MCP chargés dans ses
// sessions, ceux des agents et ceux de la discussion.
import {
  attente,
  avis,
  bouton,
  champ,
  chargement,
  h,
  indisponible,
  listeElements,
  piedDeReglage,
  reglage,
  reglageUnique,
  tableauChoix,
} from '../composants.js';
import { choisirMcp, enregistrerReglages, lireMcp, SANS_REPONSE } from '../donnees.js';
import {
  dateEntiere,
  eurosPourUnDollar,
  lireTaux,
  pluriel,
  sansPoint,
  tauxUtilise,
} from '../format.js';
import { parNom } from '../modeles.js';
import { ouvrirModeleDeTicket } from './modele.js';

const INTRO =
  'Choisis les MCP chargés dans les sessions de ce projet, ceux que les agents de la factory peuvent utiliser, et ceux de la discussion.';
const AIDE =
  'Chaque clic est enregistré tout de suite. Il vaut à partir de la prochaine session, et dès le message suivant dans la discussion. Une session en cours garde ses MCP.';
const EN_DISCUSSION =
  "Un MCP coché en discussion s'utilise sans te demander. Il peut aussi modifier ou envoyer des données, si ses outils le permettent.";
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
const DESACTIVE = { texte: 'Désactivé', variante: 'neutre' };

// Le champ que change chaque colonne de cases.
const CHAMPS = ['sessions', 'agents', 'discussion'];

// Les envois des choix, un à la fois.
let envois = Promise.resolve();

// Envoie un choix de `suivi` (une ligne des MCP, ou le réglage) après les précédents. Refusé ou
// sans réponse, `echoue` reçoit le message, et ses choix demandés avant l'échec sont abandonnés :
// ce qui les montre est revenu en arrière.
function envoyerChoix(suivi, envoi, echoue, debut = 'Choix non enregistré') {
  const { echecs } = suivi;
  envois = envois.then(async () => {
    if (echecs !== suivi.echecs) return;
    try {
      await envoi();
    } catch (erreur) {
      const cause = erreur.sansReponse ? SANS_REPONSE : sansPoint(erreur.message);
      suivi.echecs += 1;
      echoue(`${debut}\u00a0: ${cause}. Réessaie.`);
    }
  });
}

// Le tableau des MCP, et de quoi redessiner ses lignes ; `figees` quand Kabiri est arrêté.
function choix(mcp, figees) {
  const rangees = [...mcp]
    .sort((a, b) => a.nom.localeCompare(b.nom, 'fr'))
    .map(({ nom, etat, sessions, agents, discussion }) => {
      const garde = { sessions, agents, discussion };
      // `garde` : le dernier choix enregistré ; `voulu` : celui que montrent les cases.
      return { nom, etat, garde, voulu: garde, erreur: '', echecs: 0 };
    });
  const ligne = ({ nom, etat, voulu, erreur }) => ({
    nom,
    pastille: !voulu.sessions ? DESACTIVE : Object.hasOwn(ETATS, etat) ? ETATS[etat] : INCONNU,
    erreur,
    cases: [
      { nom: `Activer ${nom} dans les sessions`, coche: voulu.sessions },
      {
        nom: `Rendre ${nom} utilisable par les agents`,
        coche: voulu.agents,
        raison: voulu.sessions ? null : 'Désactivé dans les sessions',
      },
      { nom: `Rendre ${nom} utilisable en discussion`, coche: voulu.discussion },
    ],
  });
  const confirmation = h('p', { class: 'aide', role: 'status' });
  const table = tableauChoix({
    colonnes: [
      'MCP',
      'Actif dans les sessions',
      'Utilisable par les agents',
      'Utilisable en discussion',
    ],
    lignes: rangees.map(ligne),
    action: (i, colonne, coche) => {
      const rangee = rangees[i];
      const voulu = { ...rangee.voulu, [CHAMPS[colonne]]: coche };
      // Désactivé dans les sessions, un MCP est aussi retiré aux agents.
      voulu.agents &&= voulu.sessions;
      rangee.voulu = voulu;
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
    const { voulu } = rangee;
    envoyerChoix(
      rangee,
      async () => {
        confirmation.textContent = '';
        await choisirMcp({ nom: rangee.nom, ...voulu });
        // Désactivé à l'ouverture, le MCP n'a pas été démarré : son état n'est pas connu.
        const aRelire = rangee.etat === null && voulu.sessions && !rangee.garde.sessions;
        rangee.garde = voulu;
        const suite = aRelire ? ' Rouvre cet onglet pour voir son état.' : '';
        confirmation.textContent = `Choix enregistré pour ${rangee.nom}.${suite}`;
      },
      (message) => {
        rangee.voulu = rangee.garde;
        rangee.erreur = message;
        dessiner(i);
      },
    );
  }
  return {
    carte: h(
      'div',
      { class: 'carte' },
      h('p', null, INTRO),
      h('p', { class: 'aide' }, AIDE),
      h('p', { class: 'avant-tableau' }, EN_DISCUSSION),
      table.element,
      confirmation,
      mcp.some((m) => m.nom === 'playwright') ? h('p', { class: 'aide' }, DESIGNER) : null,
    ),
    redessiner: () => {
      for (const i of rangees.keys()) dessiner(i);
    },
  };
}

// La carte d'un réglage, toujours là. `monter` pose son contrôle (`reglage` ou `reglageUnique`),
// qui montre le champ `champ` des réglages lus, sauf pendant un envoi ; `illisible` et `confirmer`
// donnent ses messages.
function carteReglage({ champ, illisible, confirmer, monter }) {
  // `echecs` : voir `envoyerChoix` ; `attendus` : les choix pas encore enregistrés.
  const suivi = { echecs: 0, attendus: 0 };
  let lu;
  // Le dernier choix fait ici : sa valeur confirmée, ou le message de son échec.
  let confirme = null;
  let echec = '';
  // Le message affiché : réécrit à chaque dessin, il serait annoncé de nouveau.
  let affiche = 'null';
  const { element, maj } = monter(choisir);

  function message(abime) {
    if (echec) return { texte: echec, echec: true };
    if (abime) return { texte: illisible, echec: true };
    if (confirme === null || suivi.attendus) return null;
    return { texte: confirmer(confirme) };
  }

  function dessiner() {
    const abime = lu.reglages?.etat === 'illisible';
    // `null` : illisible, ou pas encore lu.
    const choix = lu.reglages?.[champ] ?? null;
    // Changé ailleurs, le choix confirmé ici n'est plus vrai.
    if (!suivi.attendus && choix !== confirme) confirme = null;
    const neuf = message(abime);
    const cle = JSON.stringify(neuf);
    maj({
      choix: suivi.attendus ? undefined : choix,
      desactive: lu.arrete,
      message: cle === affiche ? undefined : neuf,
    });
    affiche = cle;
  }

  function choisir(choix) {
    suivi.attendus += 1;
    confirme = null;
    echec = '';
    dessiner();
    envoyerChoix(
      suivi,
      async () => {
        await enregistrerReglages({ [champ]: choix });
        suivi.attendus -= 1;
        confirme = choix;
        dessiner();
      },
      (texte) => {
        suivi.attendus = 0;
        echec = texte;
        dessiner();
      },
    );
  }

  // `etat` est toujours le même objet : il est gardé pour les dessins entre deux lectures.
  function suivre(etat) {
    lu = etat;
    dessiner();
  }

  return { element, suivre };
}

const carteQuestions = () =>
  carteReglage({
    champ: 'accepterRecommandations',
    illisible:
      'Le fichier de ce réglage est illisible\u00a0: toutes les questions te sont posées. Coche la case pour activer de nouveau le réglage\u00a0: le fichier sera remplacé.',
    confirmer: (accepte) =>
      accepte
        ? 'Réglage activé. Kabiri suit les recommandations dès la prochaine question.'
        : 'Réglage désactivé. Kabiri te pose toutes les prochaines questions.',
    monter: (surChoix) => {
      const { elements, maj } = reglage({
        libelle: 'Accepter automatiquement les recommandations',
        description:
          'Kabiri choisit pour toi la réponse marquée «\u00a0(Recommandé)\u00a0», sans te montrer la question. Cela vaut aussi pour les choix techniques et les maquettes.',
        suite: [
          h(
            'p',
            { class: 'aide' },
            "Les questions sans recommandation claire et les demandes d'autorisation te sont toujours posées.",
          ),
        ],
        surChoix,
      });
      const element = h(
        'div',
        { class: 'carte' },
        h('h3', null, 'Questions des sessions'),
        h(
          'p',
          { class: 'aide' },
          "Ce choix vaut pour toutes les sessions du projet. Il est enregistré tout de suite et s'applique dès la prochaine question, même dans une session en cours.",
        ),
        ...elements,
      );
      // La case est cochée ou non ; illisible ou pas encore lue, elle ne l'est pas.
      const montrer = ({ choix, ...reste }) =>
        maj({ coche: choix === undefined ? undefined : choix === true, ...reste });
      return { element, maj: montrer };
    },
  });

const carteDeveloppements = () =>
  carteReglage({
    champ: 'developpements',
    illisible:
      'Le fichier de ce réglage est illisible\u00a0: un seul développement à la fois. Choisis 1 ou 2\u00a0: le fichier sera remplacé.',
    confirmer: (nombre) =>
      nombre === 1
        ? 'Choix enregistré\u00a0: 1 développement à la fois.'
        : 'Choix enregistré\u00a0: 2 développements en même temps.',
    monter: (surChoix) => {
      const { elements, maj } = reglageUnique({
        options: [
          {
            valeur: 1,
            libelle: '1 développement',
            description: "Les demandes sont développées l'une après l'autre.",
          },
          {
            valeur: 2,
            libelle: '2 développements',
            description:
              "Deux demandes avancent ensemble si aucune n'attend l'autre. Le budget Claude part plus vite.",
          },
        ],
        suite: [
          h(
            'p',
            { class: 'aide' },
            "Sans dépôt git, sans commit ou avec des sous-modules, Kabiri n'en développe qu'une, quel que soit ton choix.",
          ),
        ],
        surChoix,
      });
      const element = h(
        'div',
        { class: 'carte', role: 'radiogroup', 'aria-labelledby': 'titre-developpements' },
        h('h3', { id: 'titre-developpements' }, 'Développements en même temps'),
        h(
          'p',
          { class: 'aide' },
          "Ce choix vaut pour ce projet. Il est enregistré tout de suite et s'applique au prochain départ. Les tickets en cours vont jusqu'au bout.",
        ),
        ...elements,
      );
      return { element, maj };
    },
  });

const TAUX_REFUSE = 'Écris un nombre plus grand que 0, par exemple 0,92.';
const TAUX_ILLISIBLE =
  'Le fichier de ce réglage est illisible\u00a0: Kabiri utilise son propre taux. Enregistre un taux\u00a0: le fichier sera remplacé.';
// Le taux choisi que montrent des réglages, à comparer.
const choixDeTaux = (reglages) => JSON.stringify(reglages?.taux ?? null);

// La carte du taux de l'euro (REQ-109), toujours là. Une lecture ne touche pas au champ.
function carteTaux() {
  const utilise = h('p', { class: 'taux' });
  const saisie = champ({
    libelle: 'Nouveau taux, en euros pour 1 dollar',
    exemple: 'Par exemple 0,92',
  });
  saisie.saisie.inputMode = 'decimal';
  saisie.saisie.autocomplete = 'off';
  const enregistrer = h('button', { type: 'submit', class: 'bouton' }, 'Enregistrer le taux');
  const revenir = bouton('Revenir au taux de Kabiri', { action: () => envoyer(null, revenir) });
  const raison = h(
    'p',
    { class: 'aide', id: 'raison-taux' },
    'Le taux de Kabiri est déjà utilisé.',
  );
  const pied = piedDeReglage();
  const formulaire = h(
    'form',
    {
      on: {
        submit: (e) => {
          e.preventDefault();
          const valeur = lireTaux(saisie.saisie.value);
          if (valeur === null) {
            oublier();
            saisie.signaler(TAUX_REFUSE);
          } else envoyer(valeur, enregistrer);
        },
      },
    },
    saisie.element,
    h('div', { class: 'actions' }, enregistrer, revenir),
    raison,
  );
  const element = h(
    'div',
    { class: 'carte' },
    h('h3', null, 'Taux de l\'euro'),
    h(
      'p',
      { class: 'aide' },
      'Claude donne les coûts en dollars. Kabiri les montre en euros, avec ce taux. Un nouveau taux change tout de suite tous les coûts du projet, même les anciens.',
    ),
    utilise,
    formulaire,
    pied.elements,
  );
  // `echecs` : voir `envoyerChoix`.
  const suivi = { echecs: 0 };
  let lu;
  let enCours = false;
  // Le dernier choix fait ici : sa confirmation et le taux qu'elle annonce, ou son échec.
  let confirme = null;
  let echec = '';
  // Ce qui est affiché : réécrit à chaque dessin, un message serait annoncé de nouveau.
  let montre = '';
  let affiche = 'null';

  // Les messages du choix précédent partent.
  function oublier() {
    confirme = null;
    echec = '';
    saisie.montrer();
    dessiner();
  }

  function message() {
    if (echec) return { texte: echec, echec: true };
    if (lu.reglages?.etat === 'illisible') return { texte: TAUX_ILLISIBLE, echec: true };
    return confirme && { texte: confirme.texte };
  }

  function dessiner() {
    const { valeur, date, choisi } = tauxUtilise();
    const fin = choisi
      ? `, choisi le ${dateEntiere(date)}.`
      : `, relevé le ${dateEntiere(date)} par la Banque centrale européenne.`;
    const cle = `${valeur} ${fin}`;
    if (cle !== montre) {
      utilise.replaceChildren('Taux utilisé\u00a0: ', h('b', null, eurosPourUnDollar()), fin);
      montre = cle;
    }
    // Pendant l'envoi, les boutons sont à `chargement`.
    if (!enCours) {
      enregistrer.disabled = lu.arrete;
      revenir.disabled = lu.arrete || !choisi;
    }
    raison.hidden = choisi;
    if (choisi) revenir.removeAttribute('aria-describedby');
    else revenir.setAttribute('aria-describedby', raison.id);
    // Changé ailleurs, le taux confirmé ici n'est plus celui utilisé.
    if (!enCours && confirme && confirme.taux !== choixDeTaux(lu.reglages)) confirme = null;
    const neuf = message();
    if (JSON.stringify(neuf) !== affiche) {
      pied.dire(neuf);
      affiche = JSON.stringify(neuf);
    }
  }

  // `taux` : un nombre, ou `null` pour revenir à celui de Kabiri.
  function envoyer(taux, clique) {
    enCours = true;
    oublier();
    const remettre = chargement(clique);
    (clique === enregistrer ? revenir : enregistrer).disabled = true;
    const finir = () => {
      enCours = false;
      remettre();
      dessiner();
    };
    envoyerChoix(
      suivi,
      async () => {
        const recu = await enregistrerReglages({ taux });
        const texte = taux === null ? 'Taux de Kabiri rétabli.' : 'Taux enregistré.';
        confirme = { texte: `${texte} Tous les coûts sont à jour.`, taux: choixDeTaux(recu) };
        finir();
        saisie.saisie.value = '';
        saisie.saisie.focus();
      },
      (texte) => {
        echec = texte;
        finir();
        clique.focus();
      },
      'Taux non enregistré',
    );
  }

  function suivre(etat) {
    lu = etat;
    dessiner();
  }

  return { element, suivre };
}

// La carte des modèles, toujours là. `suivre` la redessine quand ce qu'elle montre change.
function carteModeles() {
  const corps = h('div');
  const confirmation = h('p', { class: 'aide', role: 'status' });
  const element = h(
    'div',
    { class: 'carte modeles' },
    h('h3', null, 'Modèles de tickets'),
    h(
      'p',
      { class: 'aide' },
      'Un modèle garde une demande que tu fais souvent. Tu le choisis dans « Nouveau ticket ».',
    ),
    corps,
    confirmation,
  );
  // Ce que la carte montre.
  let montre;

  const annoncer = (message, cle) => {
    confirmation.textContent = message;
    corps.querySelector(`[data-cle="${CSS.escape(cle)}"]`)?.focus();
  };
  // Le focus va à « Modifier » après une modification, à « Nouveau modèle » après une création ou
  // une suppression.
  const ouvrir = (etat, modele) =>
    ouvrirModeleDeTicket(etat, modele, {
      enregistre: (nom) =>
        annoncer(`Modèle « ${nom} » enregistré.`, modele ? `modele-${nom}` : 'nouveau-modele'),
      supprime: (nom) => annoncer(`Modèle « ${nom} » supprimé.`, 'nouveau-modele'),
    });
  const boutonModele = (etat, texte, cle, modele, nom) => {
    const b = bouton(texte, { nom, action: () => ouvrir(etat, modele) });
    b.dataset.cle = cle;
    b.disabled = etat.arrete;
    return b;
  };

  function liste(etat, modeles) {
    if (!modeles.length) return h('p', null, "Aucun modèle pour l'instant.");
    return listeElements(
      parNom(modeles).map((modele) => {
        const n = modele.parametres.length;
        return {
          nom: modele.nom,
          detail: n ? pluriel(n, 'paramètre') : 'Aucun paramètre',
          controle: boutonModele(
            etat,
            'Modifier',
            `modele-${modele.nom}`,
            modele,
            `Modifier le modèle ${modele.nom}`,
          ),
        };
      }),
    );
  }

  function suivre(etat) {
    const { modeles } = etat.modeles;
    const neuf = JSON.stringify([etat.modeles, etat.arrete]);
    if (neuf === montre) return;
    montre = neuf;
    const nouveau = boutonModele(etat, 'Nouveau modèle', 'nouveau-modele');
    const focus = corps.contains(document.activeElement) && document.activeElement.dataset.cle;
    if (modeles) {
      corps.replaceChildren(liste(etat, modeles), h('div', { class: 'actions' }, nouveau));
    } else {
      corps.replaceChildren(
        avis({
          debut: 'Les modèles de tickets ne peuvent pas être lus.',
          texte:
            "Le fichier .kabiri/modeles.json est illisible. Kabiri n'y touche pas\u00a0: répare-le ou supprime-le. Tes tickets se créent et se traitent comme avant.",
          echec: true,
        }),
        h(
          'div',
          { class: 'actions' },
          indisponible(nouveau, "Répare ou supprime d'abord le fichier des modèles."),
        ),
      );
    }
    if (focus) corps.querySelector(`[data-cle="${CSS.escape(focus)}"]`)?.focus();
  }

  return { element, suivre };
}

// Une ouverture de l'onglet : la liste est lue une fois, puis à chaque « Réessayer ». Sa réponse,
// arrivée après un changement d'onglet, ne dessine que dans les nœuds quittés.
function ouvrir() {
  const titre = h('h2', { tabindex: '-1' }, 'Configuration du projet');
  const questions = carteQuestions();
  const developpements = carteDeveloppements();
  const taux = carteTaux();
  const modeles = carteModeles();
  // Tout ce qui concerne les MCP, sous les autres cartes.
  const zone = h('div');
  const element = h(
    'section',
    null,
    titre,
    h(
      'div',
      { class: 'pile' },
      questions.element,
      developpements.element,
      taux.element,
      modeles.element,
      zone,
    ),
  );
  let arrete = false;
  // `à lire`, `lecture`, `perdue` (Kabiri n'a pas répondu) ou `montrée`.
  let liste = 'à lire';
  // La lecture attendue : la réponse d'une autre est ignorée.
  let attendue = 0;
  let redessiner = () => {};

  const montrer = (...blocs) => {
    redessiner = () => {};
    zone.replaceChildren(...blocs);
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
  function suivre(etat) {
    questions.suivre(etat);
    developpements.suivre(etat);
    taux.suivre(etat);
    modeles.suivre(etat);
    const arretee = etat.arrete;
    const change = arretee !== arrete;
    arrete = arretee;
    if (arrete && liste !== 'montrée') {
      attendue += 1;
      liste = 'à lire';
      montrer();
    } else if (!arrete && liste === 'à lire') {
      lire();
    } else if (change) {
      for (const b of zone.querySelectorAll('button')) b.disabled = arrete;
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
  ouverte.suivre(etat);
  return [ouverte.element];
}
