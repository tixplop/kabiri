// Composants du design system (design-system.md). Tout texte passe par des nœuds texte :
// rien n'est interprété comme du HTML. Styles : styles/tokens.css et styles/composants.css.

const poser = (element, attributs, enfants) => {
  for (const [nom, valeur] of Object.entries(attributs ?? {})) {
    if (valeur == null || valeur === false) continue;
    if (nom === 'on') {
      for (const [type, f] of Object.entries(valeur)) if (f) element.addEventListener(type, f);
    } else element.setAttribute(nom, valeur === true ? '' : valeur);
  }
  element.append(...enfants.flat(9).filter((x) => x != null && x !== false));
  return element;
};
export const h = (balise, attributs, ...enfants) =>
  poser(document.createElement(balise), attributs, enfants);
const svg = (balise, attributs, ...enfants) =>
  poser(document.createElementNS('http://www.w3.org/2000/svg', balise), attributs, enfants);

let compteur = 0;
const identifiant = (prefixe) => `${prefixe}-${++compteur}`;

// Message d'erreur, vide tant qu'il n'y a rien à dire.
const zoneErreur = () => h('p', { class: 'erreur', role: 'alert', id: identifiant('erreur') });

// C-001
export const bouton = (texte, { action, principal = false } = {}) =>
  h(
    'button',
    { type: 'button', class: principal ? 'bouton fort' : 'bouton', on: { click: action } },
    texte,
  );

// Action indisponible : le bouton reste visible, désactivé, sa raison écrite dessous.
export function indisponible(element, raison) {
  const aide = h('p', { class: 'aide', id: identifiant('raison') }, raison);
  element.disabled = true;
  element.setAttribute('aria-describedby', aide.id);
  return h('div', null, element, aide);
}

// Met le bouton en chargement ; rend la fonction qui le remet au repos.
export function chargement(element, texte = 'Envoi…') {
  const avant = [...element.childNodes];
  element.disabled = true;
  element.setAttribute('aria-busy', 'true');
  element.replaceChildren(texte);
  return () => {
    element.disabled = false;
    element.removeAttribute('aria-busy');
    element.replaceChildren(...avant);
  };
}

const ICONES_THEME = {
  soleil: [
    svg('circle', { cx: 12, cy: 12, r: 4 }),
    svg('path', {
      d: 'M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
    }),
  ],
  lune: [svg('path', { d: 'M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z' })],
};

// Bouton de thème : `surTheme` reçoit 'jour' ou 'nuit' après chaque choix.
export function boutonTheme(surTheme) {
  const racine = document.documentElement;
  const element = h(
    'button',
    { type: 'button', class: 'theme' },
    Object.entries(ICONES_THEME).map(([nom, traits]) =>
      svg(
        'svg',
        { class: nom, viewBox: '0 0 24 24', 'aria-hidden': 'true' },
        traits.map((t) => t.cloneNode()),
      ),
    ),
  );
  const nommer = () => {
    const nom = `Passer au thème ${racine.dataset.theme === 'jour' ? 'sombre' : 'clair'}`;
    element.setAttribute('aria-label', nom);
    element.title = nom;
  };
  element.addEventListener('click', () => {
    const jour = racine.dataset.theme !== 'jour';
    if (jour) racine.dataset.theme = 'jour';
    else delete racine.dataset.theme;
    nommer();
    surTheme?.(jour ? 'jour' : 'nuit');
  });
  nommer();
  return element;
}

// C-002. Variantes : ligne, motdepasse, zone, courte, liste, recherche.
export function champ({
  libelle,
  libelleCache = false,
  variante = 'ligne',
  valeur,
  exemple,
  aide,
  erreur,
  options = [],
  desactive = false,
  max,
}) {
  const communs = {
    maxlength: max,
    id: identifiant('champ'),
    placeholder: exemple,
    disabled: desactive,
    'aria-label': libelleCache ? libelle : null,
  };
  let saisie;
  if (variante === 'liste') {
    saisie = h(
      'select',
      communs,
      options.map((o) => h('option', null, o)),
    );
  } else if (variante === 'zone' || variante === 'courte') {
    const classe = variante === 'courte' ? 'saisie courte' : 'saisie';
    saisie = h('textarea', { ...communs, class: classe });
  } else {
    const type = { motdepasse: 'password', recherche: 'search' }[variante] ?? 'text';
    const classe = variante === 'recherche' ? null : 'saisie';
    saisie = h('input', { ...communs, type, class: classe });
  }
  if (valeur != null) saisie.value = valeur;

  const texteAide = aide ? h('p', { class: 'aide', id: identifiant('aide') }, aide) : null;
  const texteErreur = zoneErreur();
  const montrer = (message) => {
    texteErreur.textContent = message ?? '';
    const decrit = [texteAide?.id, message ? texteErreur.id : null].filter(Boolean).join(' ');
    if (decrit) saisie.setAttribute('aria-describedby', decrit);
    else saisie.removeAttribute('aria-describedby');
    if (message) saisie.setAttribute('aria-invalid', 'true');
    else saisie.removeAttribute('aria-invalid');
  };
  montrer(erreur);

  let controle = [saisie];
  if (!libelleCache) {
    controle =
      variante === 'liste'
        ? [h('label', null, libelle, saisie)]
        : [h('label', { class: 'lib', for: saisie.id }, libelle), saisie];
  }
  return {
    element: h('div', null, controle, texteAide, texteErreur),
    saisie,
    signaler(message) {
      montrer(message);
      if (message) saisie.focus();
    },
  };
}

// Une ligne à cocher : toute la ligne est cliquable.
const option = (saisie, { libelle, description, apercu }) =>
  h(
    'label',
    { class: 'option' },
    saisie,
    h(
      'span',
      null,
      h('b', null, libelle),
      description ? h('span', null, description) : null,
      apercu ? h('pre', null, apercu) : null,
    ),
  );

// Choix d'un panneau (V-010) : `valeur()` rend celle de l'option cochée.
export function choix({ legende, options, type = 'radio', surChoix }) {
  const nom = identifiant('choix');
  const cases = options.map((o) =>
    h('input', { type, name: nom, value: o.valeur, checked: o.coche }),
  );
  const element = h(
    'fieldset',
    { on: { change: surChoix && ((e) => surChoix(e.target.value)) } },
    legende ? h('legend', null, legende) : null,
    options.map((o, i) => option(cases[i], o)),
  );
  return {
    element,
    valeur: () => cases.find((c) => c.checked)?.value,
    cocher(valeur) {
      cases.find((c) => c.value === valeur).checked = true;
    },
  };
}

// C-017
export const maquettes = (images) =>
  h(
    'div',
    { class: 'images' },
    images.map(({ nom, url }) => {
      const lien = (...contenu) =>
        h('a', { href: url, target: '_blank', rel: 'noopener' }, ...contenu);
      const image = h('img', { src: url, alt: `Maquette ${nom}` });
      const figure = h(
        'figure',
        null,
        lien(image),
        h('figcaption', { class: 'petit' }, lien('Ouvrir en grand')),
      );
      image.addEventListener('error', () =>
        figure.replaceChildren(h('p', { class: 'doux petit' }, `Image introuvable : ${nom}`)),
      );
      return figure;
    }),
  );

// C-003. Aucune option n'est cochée d'avance, sauf `coche` (choix par défaut de V-010).
export function question({
  sujet,
  question: texte,
  images = [],
  options,
  multiple = false,
  libre = true,
}) {
  const nom = identifiant('question');
  const cases = options.map((o) =>
    h('input', { type: multiple ? 'checkbox' : 'radio', name: nom, checked: o.coche }),
  );
  const reponseLibre = libre
    ? h('textarea', {
        class: 'saisie courte',
        'aria-label': 'Autre réponse ou précisions',
        placeholder: 'Autre réponse, ou précisions sur ton choix',
      })
    : null;
  const erreur = zoneErreur();
  const element = h(
    'fieldset',
    { class: 'q', 'aria-describedby': erreur.id },
    h('legend', null, sujet),
    h('p', null, texte),
    images.length ? maquettes(images) : null,
    options.map((o, i) => option(cases[i], o)),
    reponseLibre,
    erreur,
  );
  const reponse = () => ({
    choix: options.filter((_, i) => cases[i].checked).map((o) => o.libelle),
    libre: reponseLibre?.value.trim() ?? '',
  });
  return {
    element,
    reponse,
    // Faux si la question est incomplète : l'erreur s'affiche et la première option a le focus.
    verifier() {
      const { choix, libre: saisi } = reponse();
      const complete = choix.length > 0 || saisi !== '';
      const demande = libre ? 'Choisis une réponse, ou écris la tienne' : 'Choisis une réponse';
      erreur.textContent = complete ? '' : `${demande} : « ${sujet} ».`;
      if (!complete) cases[0]?.focus();
      return complete;
    },
  };
}

// C-004. `action` : un bouton, facultatif ; `debut`, en gras, aussi.
export const avis = ({ debut, texte, fichiers = [], action, echec = false }) =>
  h(
    'div',
    { class: action ? 'avis appel' : 'avis', role: echec ? 'alert' : 'status' },
    h(
      'span',
      null,
      debut ? [h('b', null, debut), ' '] : null,
      texte,
      fichiers.length
        ? h(
            'ul',
            { class: 'fichiers' },
            fichiers.map((f) => h('li', null, f)),
          )
        : null,
    ),
    action,
  );

// C-005 : [classe claire, classe pleine] de chaque variante.
const PASTILLES = {
  neutre: ['', ''],
  information: ['mineure', 'en-cours'],
  fait: ['oui', 'terminé'],
  alerte: ['majeure', 'en-attente'],
  erreur: ['critique', 'échec'],
};
export function pastille(texte, { variante = 'neutre', pleine = false } = {}) {
  const classe = [pleine ? 'pastille' : 'pastille-s', PASTILLES[variante][pleine ? 1 : 0]];
  return h('span', { class: classe.filter(Boolean).join(' ') }, texte);
}
export const jeton = (texte) => h('span', { class: 'jeton' }, texte);

// C-006
const ONGLETS = [
  ['atelier', '#/atelier', 'Atelier'],
  ['kanban', '#/', 'Kanban'],
  ['revues', '#/revues', 'Revues'],
  ['statistiques', '#/statistiques', 'Statistiques'],
  ['versions', '#/versions', 'Versions'],
  ['en-cours', '#/en-cours', 'Commande en cours'],
];
export const entete = (projet, actif, { surTheme, onglets = true } = {}) =>
  h(
    'div',
    { class: 'haut' },
    h('h1', null, projet),
    h(
      'div',
      { class: 'reglages' },
      onglets
        ? h(
            'nav',
            { class: 'onglets', 'aria-label': 'Vues' },
            ONGLETS.map(([cle, href, texte]) =>
              h('a', { href, 'aria-current': cle === actif ? 'page' : null }, texte),
            ),
          )
        : null,
      boutonTheme(surTheme),
    ),
  );

// C-007. États : à-faire, en-cours, fait, bloquée, échec, ignorée.
const SIGNES = { fait: ['✓', 'fait'], bloquée: ['!'], échec: ['✕', 'échec'] };
const signe = (etat, rang) => {
  const [texte, lu] = SIGNES[etat] ?? [String(rang)];
  return lu ? h('span', { role: 'img', 'aria-label': lu }, texte) : texte;
};
export function etapes(liste, { courte = false } = {}) {
  const items = liste.map(({ titre, etat, detail, droite }, i) => {
    const courante = etat === 'en-cours' ? 'step' : null;
    if (courte) {
      const classe = { fait: 'f', 'en-cours': 'c' }[etat];
      return h(
        'li',
        { class: classe, 'aria-current': courante },
        h('i', null, signe(etat, i + 1)),
        titre,
      );
    }
    return h(
      'li',
      { class: `etape ${etat}`, 'aria-current': courante },
      h('span', { class: 'icone' }, signe(etat, i + 1)),
      h('div', null, h('div', { class: 'titre' }, titre), h('div', { class: 'detail' }, detail)),
      h('div', { class: 'droite' }, droite),
    );
  });
  return h('ol', { class: courte ? 'phases-a' : 'carte etapes' }, items);
}
export const attente = (texte) => h('p', { class: 'attente', role: 'status' }, texte);

// C-008. `texte` : ce qui est écrit sous la barre ('' si la vue l'écrit déjà ailleurs).
const BARRES = { 'en-cours': '', fait: 'ok', bloqué: 'bloque', échec: 'ko' };
export function barre(
  pourcentage,
  { libelle, variante = 'en-cours', grande = false, jauge = false, texte },
) {
  const valeur = Number.isFinite(pourcentage)
    ? Math.round(Math.min(100, Math.max(0, pourcentage)))
    : 0;
  const classes = jauge ? ['jauge'] : ['barre', grande ? 'grande' : '', BARRES[variante]];
  const trait = h(jauge ? 'i' : 'div');
  trait.style.width = `${valeur}%`;
  const ecrit = texte ?? `${valeur} %`;
  return h(
    'div',
    null,
    h(
      'div',
      {
        class: classes.filter(Boolean).join(' '),
        role: 'progressbar',
        'aria-label': libelle,
        'aria-valuemin': 0,
        'aria-valuemax': 100,
        'aria-valuenow': valeur,
      },
      trait,
    ),
    ecrit ? h('small', { class: 'doux petit' }, ecrit) : null,
  );
}

// C-010. Une chaîne de `details` s'écrit en petit ; `alerte` est la pastille au-dessus du titre.
export const ticket = ({ cle, titre, numero, alerte, details = [], classe, ...attributs }) =>
  h(
    'button',
    {
      type: 'button',
      class: classe ? `ticket ${classe}` : 'ticket',
      'data-cle': cle,
      ...attributs,
    },
    alerte ? jeton(alerte) : null,
    h('span', { class: 't' }, titre),
    numero ? h('small', null, `#${numero}`) : null,
    details.flat().map((d) => (typeof d === 'string' ? h('small', null, d) : d)),
  );

// C-011. `cibles` : les écouteurs d'une colonne qui reçoit un glisser-déposer.
export const colonne = ({ cle, titre, nombre, sous, cibles }, ...contenu) =>
  h(
    'section',
    { class: 'col-k', 'data-col': cle, 'aria-label': titre, on: cibles },
    h('div', null, h('h2', null, `${titre} `, h('small', null, nombre)), h('p', null, sous)),
    contenu,
  );

// C-013. Des triplets [libellé, valeur, précision] ; les absents sont ignorés.
export const chiffres = (liste, { carte = false } = {}) =>
  h(
    'dl',
    { class: carte ? 'chiffres carte' : 'chiffres' },
    liste
      .filter(Boolean)
      .map(([libelle, valeur, precision]) =>
        h(
          'div',
          null,
          h('dt', null, libelle),
          h('dd', null, valeur, precision ? h('small', null, precision) : null),
        ),
      ),
  );

// Listes d'un panneau : des paires [nom, valeur].
export const lignes = (paires) =>
  h(
    'ul',
    null,
    paires.map(([nom, valeur]) => h('li', null, h('span', null, nom), h('span', null, valeur))),
  );
export function repartition(paires, ecrire) {
  const max = Math.max(...paires.map(([, v]) => v), 0.001);
  return h(
    'div',
    { class: 'rep' },
    paires.map(([nom, valeur]) => {
      const trace = h('div', { class: 'trace' });
      trace.style.width = `${(valeur * 100) / max}%`;
      return [
        h('span', null, nom),
        h('div', { class: 'piste' }, trace),
        h('span', { class: 'n' }, ecrire(valeur)),
      ];
    }),
  );
}

// C-009. Fermeture : « Fermer », Échap, clic sur le voile ; le focus revient à l'origine.
export function panneau({
  titre,
  sousTitre,
  contenu = [],
  actions = [],
  pied = [],
  ample = false,
}) {
  const idTitre = identifiant('panneau');
  const erreur = zoneErreur();
  let origine = null;
  const element = h(
    'dialog',
    { class: ample ? 'panneau ample' : 'panneau', 'aria-labelledby': idTitre },
    h(
      'div',
      { class: 'tete' },
      h(
        'div',
        null,
        h('h1', { id: idTitre }, titre),
        sousTitre ? h('div', { class: 'doux petit' }, sousTitre) : null,
      ),
      bouton('Fermer', { action: () => element.close() }),
    ),
    contenu,
    erreur,
    actions.length ? h('div', { class: 'actions' }, actions) : null,
    pied,
  );
  element.addEventListener('click', (e) => {
    // Un clic sur le voile vise le dialogue lui-même, à gauche de son bord.
    if (e.target === element && e.offsetX < 0) element.close();
  });
  element.addEventListener('close', () => {
    element.remove();
    // La vue a pu redessiner le bouton d'origine depuis l'ouverture.
    const cle = origine?.dataset.cle;
    const retour =
      !origine?.isConnected && cle
        ? document.querySelector(`[data-cle="${CSS.escape(cle)}"]`)
        : origine;
    retour?.focus();
  });
  return {
    element,
    get origine() {
      return origine;
    },
    // `depuis` : le bouton d'origine, quand ce panneau en remplace un autre.
    ouvrir(depuis) {
      if (element.open) return;
      origine = depuis ?? document.activeElement;
      erreur.textContent = '';
      document.body.append(element);
      element.showModal();
    },
    fermer: () => element.close(),
    signaler(message) {
      erreur.textContent = message;
    },
  };
}
