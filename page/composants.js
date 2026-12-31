// Composants du design system (design-system.md). Tout texte passe par des nœuds texte :
// rien n'est interprété comme du HTML. Styles : styles/tokens.css et styles/composants.css.
import {
  enUneLigne,
  heureMessage,
  heureSeconde,
  nombre,
  pluriel,
  TITRE_MAX,
  sansPoint,
} from './format.js';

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

// Un texte de coût d'un panneau ouvert, qui n'est pas redessiné : `reecrireLesCouts` le refait,
// seul, quand le taux change.
export function texteDeCout(ecrire) {
  const element = h('span', { 'data-cout': 'panneau' }, ecrire());
  element.ecrire = ecrire;
  return element;
}
export function reecrireLesCouts() {
  for (const element of document.querySelectorAll('[data-cout]')) {
    const texte = element.ecrire();
    if (element.textContent !== texte) element.textContent = texte;
  }
}

// Message d'erreur, vide tant qu'il n'y a rien à dire.
export const zoneErreur = () => h('p', { class: 'erreur', role: 'alert', id: identifiant('erreur') });

// C-001. `nom` : le nom accessible, quand le texte ne dit pas sur quoi le bouton agit.
export const bouton = (texte, { action, principal = false, nom } = {}) =>
  h(
    'button',
    {
      type: 'button',
      class: principal ? 'bouton fort' : 'bouton',
      'aria-label': nom,
      on: { click: action },
    },
    texte,
  );

const listeDeFichiers = (fichiers) =>
  h(
    'ul',
    { class: 'fichiers' },
    fichiers.map((f) => h('li', null, f)),
  );

// Action indisponible : le bouton reste visible, désactivé, sa raison écrite dessous, avec les
// fichiers en cause s'il y en a : le tout décrit le bouton.
export function indisponible(element, raison, fichiers = []) {
  const aide = h('p', { class: 'aide' }, raison);
  const description = fichiers.length ? h('div', null, aide, listeDeFichiers(fichiers)) : aide;
  description.id = identifiant('raison');
  element.disabled = true;
  element.setAttribute('aria-describedby', description.id);
  return h('div', null, element, description);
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

// Créées à la demande : le module se charge sans document.
const iconesTheme = () => ({
  soleil: [
    svg('circle', { cx: 12, cy: 12, r: 4 }),
    svg('path', {
      d: 'M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
    }),
  ],
  lune: [svg('path', { d: 'M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z' })],
});

// Bouton de thème : `surTheme` reçoit 'jour' ou 'nuit' après chaque choix.
export function boutonTheme(surTheme) {
  const racine = document.documentElement;
  const element = h(
    'button',
    { type: 'button', class: 'theme' },
    Object.entries(iconesTheme()).map(([nom, traits]) =>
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

// C-002. Variantes : ligne, motdepasse, zone, courte, haute (la demande d'un modèle, V-015), longue (un texte à relire, V-016), liste (libellé sur la même ligne),
// liste-large (en pleine largeur, sous son libellé), recherche, date. Une option de liste est un
// texte, ou `{ valeur, libelle }`. `montrer` affiche une erreur sans prendre le focus.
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
  if (variante === 'liste' || variante === 'liste-large') {
    saisie = h(
      'select',
      { ...communs, class: variante === 'liste-large' ? 'saisie' : null },
      options.map((o) =>
        typeof o === 'string'
          ? h('option', null, o)
          : h('option', { value: o.valeur }, o.libelle),
      ),
    );
  } else if (['zone', 'courte', 'haute', 'longue'].includes(variante)) {
    const classe = variante === 'zone' ? 'saisie' : `saisie ${variante}`;
    saisie = h('textarea', { ...communs, class: classe });
  } else {
    const type = { motdepasse: 'password', recherche: 'search', date: 'date' }[variante] ?? 'text';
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
    montrer,
    signaler(message) {
      montrer(message);
      if (message) saisie.focus();
    },
  };
}

// C-023. Une ligne par élément : `nom` (texte ou nœud), `detail` facultatif, et son `controle`,
// un bouton ou une liste de choix dont le nom accessible contient celui de l'élément.
export const elementDeListe = ({ nom, detail, controle }) =>
  h('li', null, h('span', null, nom, detail ? h('small', null, detail) : null), controle);
export const listeElements = (elements) =>
  h('ul', { class: 'elements' }, elements.map(elementDeListe));

// Une ligne à cocher : toute la ligne est cliquable.
const option = (saisie, { libelle, description, apercu, idDescription }) =>
  h(
    'label',
    { class: 'option' },
    saisie,
    h(
      'span',
      null,
      h('b', null, libelle),
      description ? h('span', { id: idDescription }, description) : null,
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

// C-003, variante `liste` : des cases nombreuses, qui défilent seules ; `valeurs()` rend toutes les
// cochées. `aide` avant la liste, `suite` après ; `vide` remplace les deux et la liste sans option.
export function choixListe({ legende, aide, suite, vide, options }) {
  const cases = options.map((o) =>
    h('input', { type: 'checkbox', value: o.valeur, checked: o.coche, disabled: o.desactive }),
  );
  const id = identifiant('aide');
  const texte = (contenu) => (contenu ? h('p', { class: 'aide', id }, contenu) : null);
  const corps =
    !options.length && vide
      ? [texte(vide)]
      : [
          texte(aide),
          options.length
            ? h(
                'div',
                { class: 'liste-choix' },
                options.map((o, i) => option(cases[i], o)),
              )
            : null,
          texte(suite),
        ];
  // Kabiri arrêté, ni aide ni suite : rien à désigner.
  const decrit = aide || suite || (!options.length && vide) ? id : null;
  return {
    element: h('fieldset', { 'aria-describedby': decrit }, h('legend', null, legende), corps),
    valeurs: () => cases.filter((c) => c.checked).map((c) => c.value),
  };
}

// Sous les options d'un réglage : `suite` (l'aide de la vue), puis le message du dernier choix.
// `dire` reçoit `{ texte, echec }`, confirmation ou erreur, ou rien.
export function piedDeReglage(suite = []) {
  const confirmation = h('p', { class: 'aide', role: 'status' });
  const erreur = zoneErreur();
  return {
    elements: [...suite, confirmation, erreur],
    dire: (message) => {
      confirmation.textContent = message?.echec ? '' : (message?.texte ?? '');
      erreur.textContent = message?.echec ? message.texte : '';
    },
  };
}

// C-003, variante `réglage` : une case à cocher seule. `surChoix` reçoit son nouvel état au clic.
// `elements` se pose tel quel dans la carte. Mise à jour en place, la case garde le focus : ce qui
// n'est pas donné à `maj` (`coche`, `desactive`, `message`) ne change pas.
export function reglage({
  libelle,
  description,
  coche = false,
  desactive = false,
  message,
  suite = [],
  surChoix,
}) {
  const idDescription = identifiant('description');
  const saisie = h('input', {
    type: 'checkbox',
    'aria-label': libelle,
    'aria-describedby': idDescription,
    on: { change: surChoix && ((e) => surChoix(e.target.checked)) },
  });
  const pied = piedDeReglage(suite);
  const maj = ({ coche, desactive, message }) => {
    if (coche !== undefined) saisie.checked = coche;
    if (desactive !== undefined) saisie.disabled = desactive;
    if (message !== undefined) pied.dire(message);
  };
  maj({ coche, desactive, message });
  const ligne = option(saisie, { libelle, description, idDescription });
  return { elements: [ligne, ...pied.elements], maj };
}

// C-003, variante `réglage`, choix unique : comme `reglage`, avec un bouton radio par option
// (`{ valeur, libelle, description }`). Un `choix` de `null` n'en coche aucun. La carte qui reçoit
// `elements` est le `radiogroup`.
export function reglageUnique({ options, suite = [], surChoix }) {
  const nom = identifiant('reglage');
  const boutons = options.map(({ valeur, libelle, description }) => {
    const idDescription = identifiant('description');
    const saisie = h('input', {
      type: 'radio',
      name: nom,
      'aria-label': libelle,
      'aria-describedby': idDescription,
      on: { change: () => surChoix(valeur) },
    });
    return { valeur, saisie, ligne: option(saisie, { libelle, description, idDescription }) };
  });
  const pied = piedDeReglage(suite);
  const maj = ({ choix, desactive, message }) => {
    for (const { valeur, saisie } of boutons) {
      if (choix !== undefined) saisie.checked = valeur === choix;
      if (desactive !== undefined) saisie.disabled = desactive;
    }
    if (message !== undefined) pied.dire(message);
  };
  return { elements: [...boutons.map((b) => b.ligne), ...pied.elements], maj };
}

// C-017. `capture` : la variante du guide, dont le lien dit quelle image il ouvre.
export const maquettes = (images, { capture = false } = {}) =>
  h(
    'div',
    { class: capture ? 'images capture' : 'images' },
    images.map(({ nom, url, alt = `Maquette ${nom}` }) => {
      const lien = (contenu, nomAccessible) =>
        h(
          'a',
          { href: url, target: '_blank', rel: 'noopener', 'aria-label': nomAccessible },
          contenu,
        );
      const image = h('img', { src: url, alt });
      const figure = h(
        'figure',
        null,
        lien(image),
        h(
          'figcaption',
          { class: 'petit' },
          lien('Ouvrir en grand', capture ? `Ouvrir en grand : ${nom}` : null),
        ),
      );
      image.addEventListener('error', () => {
        // Un lien retiré qui avait le focus le passe au message : la tabulation reprend là.
        const focus = figure.contains(document.activeElement);
        const message = h(
          'p',
          { class: 'doux petit', tabindex: focus ? '-1' : null },
          `Image introuvable : ${nom}`,
        );
        figure.replaceChildren(message);
        if (focus) message.focus();
      });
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
      const repondu = choix.length > 0 || saisi !== '';
      // Demander un ajustement sans dire lequel n'apprend rien à la session.
      const sansCommentaire = saisi === '' && choix.some((c) => /^Ajuster\b/.test(c));
      const demande = libre ? 'Choisis une réponse, ou écris la tienne' : 'Choisis une réponse';
      let message = repondu ? '' : `${demande} : « ${sujet} ».`;
      if (sansCommentaire) message = "Dis ce qu'il faut changer.";
      erreur.textContent = message;
      if (message) (sansCommentaire ? reponseLibre : cases[0])?.focus();
      return !message;
    },
  };
}

// C-004. `action` : un bouton, facultatif ; `debut`, en gras, aussi.
export const avis = ({ debut, texte, causes = [], fichiers = [], action, echec = false }) =>
  h(
    'div',
    { class: action ? 'avis appel' : 'avis', role: echec ? 'alert' : 'status' },
    h(
      'span',
      null,
      debut ? [h('b', null, debut), ' '] : null,
      texte,
      causes.length
        ? h('ul', { class: 'causes' }, causes.map((cause) => h('li', null, cause)))
        : null,
      fichiers.length ? listeDeFichiers(fichiers) : null,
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

// C-018 : le dessin du logo.
export const logo = (attributs) =>
  svg(
    'svg',
    { class: 'logo', viewBox: '0 0 32 32', ...attributs },
    svg('path', { d: 'M1 3h7v27H1z' }),
    svg('path', { d: 'M7 21l10-10-4-4 5.5-5.5L31 14l-5.5 5.5-4-4L16 21l9 9h-8L7 20z' }),
  );

// Le logo, à gauche de « Kabiri » et de ce titre, qui lui sert de sous-titre.
export const marque = (titre) =>
  h(
    'div',
    { class: 'marque' },
    logo({ 'aria-hidden': 'true' }),
    h('div', null, h('p', { class: 'produit' }, 'Kabiri'), titre),
  );

// C-001, variante aide. `data-cle` : le panneau retrouve le bouton si l'en-tête est refait.
const boutonAide = (action) =>
  h(
    'button',
    {
      type: 'button',
      class: 'ouvrir-aide',
      'aria-label': "Ouvrir l'aide",
      title: "Ouvrir l'aide",
      'aria-haspopup': 'dialog',
      'data-cle': 'aide',
      on: { click: action },
    },
    '?',
  );

// C-006. `surAide` : ouvre le guide ; sans elle, pas de bouton d'aide.
const ONGLETS = [
  ['atelier', '#/atelier', 'Atelier'],
  ['discussion', '#/discussion', 'Discussion'],
  ['kanban', '#/', 'Kanban'],
  ['revues', '#/revues', 'Revues'],
  ['statistiques', '#/statistiques', 'Statistiques'],
  ['versions', '#/versions', 'Versions'],
  ['analyse', '#/analyse', 'Analyse'],
  ['en-cours', '#/en-cours', 'Développement'],
  ['tests', '#/tests', 'Durée des tests'],
  ['configuration', '#/configuration', 'Configuration'],
];
export const entete = (projet, actif, { surTheme, surAide, onglets = true } = {}) =>
  h(
    'div',
    { class: 'haut' },
    marque(h('h1', null, projet)),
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
      surAide ? boutonAide(surAide) : null,
      boutonTheme(surTheme),
    ),
  );

// C-020. `lu` : ce que Kabiri a lu, `{ etat, limites }` ; les noms sont du texte.
export function budget(lu) {
  if (lu?.etat !== 'lu') {
    const texte =
      lu?.etat === 'indisponible'
        ? 'Budget Claude indisponible'
        : 'Budget Claude : lecture en cours…';
    return h('div', { class: 'budget' }, h('span', null, texte));
  }
  return h(
    'div',
    { class: 'budget' },
    h('span', { id: 'budget-titre' }, 'Budget Claude restant'),
    h(
      'ul',
      { 'aria-labelledby': 'budget-titre' },
      lu.limites.map(({ nom, reste }) => {
        // La jauge ne passe pas par `barre()` : le texte voisin dit déjà le chiffre.
        const rempli = h('i');
        rempli.style.width = `${reste}%`;
        const classe = reste < 20 ? 'jauge reste bas' : 'jauge reste';
        return h(
          'li',
          null,
          h('span', { class: classe, 'aria-hidden': 'true' }, rempli),
          h('span', null, `${nom} `, h('b', null, `${reste}\u00a0%`)),
        );
      }),
    ),
  );
}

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
// Avec `href`, la carte est un lien (au choix) ; sinon un bouton.
export const ticket = ({ cle, titre, numero, alerte, details = [], classe, href, ...attributs }) =>
  h(
    href ? 'a' : 'button',
    {
      ...(href ? { href } : { type: 'button' }),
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
    h('h2', null, `${titre} `, h('small', null, nombre)),
    h('div', { class: 'liste' }, h('p', null, sous), contenu),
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

// C-014. `enTete` : avec `trier`, l'en-tête est un bouton ; `sens` vaut alors 'ascending',
// 'descending' ou rien.
export function enTete(texte, { classe, colonnes, trier, sens, cle } = {}) {
  const fleche = { ascending: ' ↑', descending: ' ↓' }[sens] ?? '';
  return h(
    'th',
    { class: classe, scope: 'col', colspan: colonnes, 'aria-sort': sens },
    trier
      ? h('button', { type: 'button', 'data-cle': cle, on: { click: trier } }, texte + fleche)
      : texte,
  );
}
export const tableau = (tetes, lignes, classe) =>
  h('table', { class: classe }, h('thead', null, h('tr', null, tetes)), h('tbody', null, lignes));

// C-014, variante `choix` : une ligne par élément, une case par colonne. `colonnes` : les titres,
// celui des noms d'abord. Une ligne : `{ nom, pastille: { texte, variante }, cases: [{ nom, coche,
// raison }], erreur }` ; une case qui a une `raison` est désactivée. `action(ligne, colonne,
// coche)` suit chaque clic. `maj(i, ligne)` change la pastille, les cases et l'erreur d'une ligne
// sans la refaire : le focus reste.
export function tableauChoix({ colonnes, lignes, action }) {
  const rangees = lignes.map(({ nom, pastille: etat, cases }, i) => {
    const erreur = zoneErreur();
    const montree = (etat) => pastille(etat.texte, { variante: etat.variante });
    let marque = montree(etat);
    const controles = cases.map((c, j) => {
      const saisie = h('input', {
        type: 'checkbox',
        'aria-label': c.nom,
        on: { change: () => action(i, j, saisie.checked) },
      });
      const aide = h('p', { class: 'aide', id: identifiant('raison') });
      return { saisie, aide, cellule: h('td', null, h('label', null, saisie)) };
    });
    const montrer = (ligne) => {
      erreur.textContent = ligne.erreur ?? '';
      const neuve = montree(ligne.pastille);
      marque.replaceWith(neuve);
      marque = neuve;
      controles.forEach(({ saisie, aide, cellule }, j) => {
        const { coche, raison } = ligne.cases[j];
        saisie.checked = Boolean(coche);
        saisie.disabled = Boolean(raison);
        aide.textContent = raison ?? '';
        if (raison) {
          cellule.append(aide);
          saisie.setAttribute('aria-describedby', aide.id);
        } else {
          aide.remove();
          saisie.removeAttribute('aria-describedby');
        }
      });
    };
    montrer(lignes[i]);
    const element = h(
      'tr',
      null,
      h(
        'th',
        { scope: 'row' },
        h('span', { class: 'nom' }, nom, ' ', marque),
        erreur,
      ),
      controles.map((c) => c.cellule),
    );
    return { element, montrer };
  });
  return {
    element: tableau(
      colonnes.map((c) => enTete(c)),
      rangees.map((r) => r.element),
      'choix',
    ),
    maj: (i, ligne) => rangees[i].montrer(ligne),
  };
}

// C-024 : les MCP de la discussion, à la fin de la ligne des mesures. `maj(noms, etats)` : `noms`,
// les MCP cochés, ou `null` si leur fichier est illisible ; `etats`, l'état de ceux qui ne se sont
// pas connectés. Seule la liste est refaite, et seulement si elle change : le lien garde le focus.
const ETATS_MCP = { 'a-connecter': '(à connecter)', introuvable: '(introuvable)' };
export function mcpDeDiscussion() {
  const liste = h('span', null);
  const choisir = h('a', { href: '#/configuration' }, 'Choisir les MCP');
  const etatEnMots = (texte) => h('span', { class: 'etat-mcp' }, texte);
  let affiche;
  return {
    element: h('span', { class: 'mcp' }, ' · ', liste, ' · ', choisir),
    maj(noms, etats = {}) {
      const coches =
        noms &&
        [...noms]
          .sort((a, b) => a.localeCompare(b, 'fr'))
          .map((nom) => [
            nom,
            Object.hasOwn(etats, nom) ? (ETATS_MCP[etats[nom]] ?? '(en échec)') : null,
          ]);
      const contenu = JSON.stringify(coches);
      if (contenu === affiche) return;
      affiche = contenu;
      if (!coches) {
        liste.replaceChildren(
          'MCP : aucun, ',
          etatEnMots('le fichier .kabiri/mcp.json est illisible'),
        );
        return;
      }
      const mots = coches.flatMap(([nom, etat], i) => [
        i ? ', ' : '',
        nom,
        ...(etat ? [' ', etatEnMots(etat)] : []),
      ]);
      liste.replaceChildren('MCP : ', ...(coches.length ? mots : ['aucun']));
    },
  };
}

// C-016. Le texte d'un rapport mis en forme : `code`, **gras**, titres, listes, tables, blocs de
// code, paragraphes. Tout reste du texte, sauf, avec `liens`, les adresses http et https.
const FORMES = /(`[^`]+`|\*\*[^*]+\*\*)/;
// Une adresse ne traverse pas le code, et le gras peut en contenir : là, elle s'arrête avant « ** ».
const MOTIFS_AVEC_LIENS = [
  '`[^`]+`',
  '!?\\[(?:`[^`]*`|\\[[^\\]]*\\]|[^\\[\\]`])*\\]\\(https?://(?:\\([^\\s()]*\\)|[^\\s()])+\\)',
  '<https?://[^\\s<>]+>',
  'https?://[^\\s<>`"]+',
  // L'assertion finale prend l'adresse entière : sans elle, un gras non fermé figerait la page.
  // Un code ne s'y lit que d'une façon (pas d'accent grave seul), sinon le retour arrière s'emballe.
  '\\*\\*(?:`[^`]+`|https?://(?:(?!\\*\\*)[^\\s<>`"])+(?=$|[\\s<>`"]|\\*\\*)|(?!https?://)[^*`])+\\*\\*',
];
const FORMES_AVEC_LIENS = new RegExp(`(${MOTIFS_AVEC_LIENS.join('|')})`, 'i');

// La ponctuation qui suit une adresse n'en fait pas partie ; « ) » et « ] » si rien ne les ouvre,
// « * » s'il ferme un italique ouvert avant elle.
const OUVRANTES = { ')': '(', ']': '[' };
function sansPonctuation(adresse, italique) {
  const compte = (texte, signe) => texte.split(signe).length;
  let reste = adresse;
  while (reste) {
    const dernier = reste.at(-1);
    const ouvrante = OUVRANTES[dernier];
    const seule = ouvrante && compte(reste, dernier) > compte(reste, ouvrante);
    const ferme = italique && dernier === '*';
    if (!seule && !ferme && !'.,;:!?»…'.includes(dernier)) break;
    reste = reste.slice(0, -1);
  }
  return reste;
}

// Null si l'adresse n'est pas une adresse http ou https : elle reste alors du texte.
function lien(adresse, contenu) {
  if (!URL.canParse(adresse)) return null;
  const { protocol } = new URL(adresse);
  if (protocol !== 'http:' && protocol !== 'https:') return null;
  return h(
    'a',
    {
      href: adresse,
      target: '_blank',
      rel: 'noopener noreferrer',
      title: "S'ouvre dans un nouvel onglet",
    },
    contenu,
  );
}

// `avant` : le texte qui précède la forme.
function forme(morceau, liens, avant) {
  if (morceau.startsWith('`')) return h('code', null, morceau.slice(1, -1));
  if (morceau.startsWith('**')) return h('b', null, enLigne(morceau.slice(2, -2), liens));
  if (morceau.startsWith('[') || morceau.startsWith('!')) {
    // `[nom](adresse)`, image comprise : un lien, suivi du domaine pour voir où il mène.
    const [, nom, adresse] = morceau.match(/^!?\[(.*)\]\((.*)\)$/s);
    const nomme = lien(adresse, nom ? enLigne(nom) : adresse);
    if (!nomme) return morceau;
    if (!nom) return nomme;
    return [nomme, ' ', h('span', { class: 'doux' }, `(${new URL(adresse).hostname})`)];
  }
  if (morceau.startsWith('<')) {
    const adresse = morceau.slice(1, -1);
    return lien(adresse, adresse) ?? morceau;
  }
  const adresse = sansPonctuation(morceau, avant.includes('*'));
  const nu = lien(adresse, adresse);
  return nu ? [nu, morceau.slice(adresse.length)] : morceau;
}

export const enLigne = (texte, liens = false) =>
  texte
    .split(liens ? FORMES_AVEC_LIENS : FORMES)
    // Les formes trouvées sont aux rangs impairs, le texte entre elles aux rangs pairs.
    .map((morceau, i, morceaux) => (i % 2 ? forme(morceau, liens, morceaux[i - 1]) : morceau))
    .filter(Boolean);

const PUCE = /^\s*(?:[-*]|\d+[.)]) /;
const cellules = (ligne, liens) =>
  ligne
    .trim()
    .replace(/^\||\|$/g, '')
    .split(/(?<!\\)\|/)
    .map((c) => enLigne(c.trim().replace(/\\\|/g, '|'), liens));

export function texteMisEnForme(texte, { liens = false } = {}) {
  const lignes = texte.split('\n');
  const blocs = [];
  let i = 0;
  const prendre = (convient) => {
    const prises = [];
    while (i < lignes.length && convient(lignes[i])) prises.push(lignes[i++]);
    return prises;
  };
  while (i < lignes.length) {
    const l = lignes[i];
    if (!l.trim()) {
      i++;
    } else if (/^\s*```/.test(l)) {
      i++;
      blocs.push(
        h(
          'pre',
          null,
          prendre((x) => !/^\s*```/.test(x)).join('\n'),
        ),
      );
      i++;
    } else if (/^#{1,6} /.test(l)) {
      blocs.push(h(/^#{1,2} /.test(l) ? 'h3' : 'h4', null, enLigne(l.replace(/^#+ /, ''), liens)));
      i++;
    } else if (/^\s*\|/.test(l)) {
      const [tete = [], ...corps] = prendre((x) => /^\s*\|/.test(x))
        .filter((x) => !/^[\s|:-]+$/.test(x))
        .map((x) => cellules(x, liens));
      const table = tableau(
        tete.map((c) => enTete(c)),
        corps.map((r) =>
          h(
            'tr',
            null,
            r.map((c) => h('td', null, c)),
          ),
        ),
      );
      blocs.push(h('div', { class: 'defile' }, table));
    } else if (PUCE.test(l)) {
      const points = [];
      for (const x of prendre((x) => PUCE.test(x) || /^\s{2,}[^\s`]/.test(x))) {
        if (PUCE.test(x)) points.push(x.replace(PUCE, ''));
        else points[points.length - 1] += ` ${x.trim()}`;
      }
      blocs.push(
        h(
          /^\s*\d/.test(l) ? 'ol' : 'ul',
          null,
          points.map((p) => h('li', null, enLigne(p, liens))),
        ),
      );
    } else {
      // La première ligne est prise même si elle ressemble au début d'un autre bloc.
      const suite = [lignes[i++]];
      suite.push(
        ...prendre((x) => x.trim() && !/^(\s*(```|\||[-*] |\d+[.)] )|#{1,6} )/.test(x)),
      );
      blocs.push(h('p', null, enLigne(suite.join(' '), liens)));
    }
  }
  return h('div', { class: 'texte-md' }, blocs);
}

// C-016, variante `analyse`. `lire` rend `{ commit, texte }`, à chaque ouverture du bloc.
export function analyseAPlier(lire) {
  const titre = h('summary', null, "Lire l'analyse");
  const element = h('details', { class: 'analyse' }, titre);
  // Compte les ouvertures et les fermetures : une réponse demandée avant la dernière est jetée.
  let bascules = 0;
  const montrer = (...contenu) => {
    while (titre.nextSibling) titre.nextSibling.remove();
    element.append(...contenu);
  };
  element.addEventListener('toggle', async () => {
    bascules += 1;
    const demande = bascules;
    montrer();
    if (!element.open) return;
    montrer(attente("Lecture de l'analyse…"));
    try {
      const { commit, texte } = await lire();
      if (demande !== bascules) return;
      const depart = commit
        ? ['Faite sur le commit ', h('code', null, commit.slice(0, 7)), '. Le code a pu changer depuis.']
        : 'Faite sans aucun commit dans le projet.';
      montrer(h('p', { class: 'aide' }, depart), texteMisEnForme(texte));
    } catch (erreur) {
      if (demande !== bascules) return;
      const message = `Impossible de lire l'analyse : ${sansPoint(erreur.message)}. Referme « Lire l'analyse », puis rouvre-la.`;
      montrer(h('p', { class: 'erreur', role: 'alert' }, message));
    }
  });
  return element;
}

const heure = (date) => h('time', { datetime: date }, heureMessage(date));

// C-024. Un message du fil. `contenu` : texte brut pour `toi`, nœuds pour `agent`. `etat`
// facultatif : `{ pastille, variante, phrase, action }`, `action` étant un bouton ou null.
export function echange({ auteur, date, contenu, etat }) {
  const toi = auteur === 'toi';
  const qui = h(
    'p',
    { class: 'qui' },
    h('b', null, toi ? 'Toi' : 'Agent'),
    date ? heure(date) : null,
    etat?.pastille ? pastille(etat.pastille, { variante: etat.variante }) : null,
  );
  let suite = null;
  if (etat?.phrase || etat?.action) {
    const phrase = h('p', { id: identifiant('phrase') }, etat.phrase);
    etat.action?.setAttribute('aria-describedby', phrase.id);
    suite = h('div', { class: 'suite' }, phrase, etat.action);
  }
  return h(
    'li',
    { class: `echange ${toi ? 'toi' : 'agent'}` },
    toi ? h('div', { class: 'carte' }, qui, h('p', { class: 'texte' }, contenu)) : [qui, contenu],
    suite,
  );
}

// Le texte d'un bloc sans les signes qu'un gras ou un code fermé font disparaître.
const brut = (bloc) => bloc.textContent.replace(/[*`\s]/g, '');
// `apres` continue `avant`, inachevé ; un lien nommé encore ouvert n'est pas comparé.
const prolonge = (avant, apres) =>
  avant.nodeName === apres.nodeName &&
  brut(apres).startsWith(brut(avant).replace(/!?\[[^\]]*(\]\([^)]*)?$/, ''));

// Met `ancien` au contenu de `nouveau` sans le remplacer : focus et défilement restent.
function majNoeud(ancien, nouveau) {
  if (ancien.nodeType === Node.TEXT_NODE) {
    ancien.data = nouveau.data;
    return;
  }
  for (const { name } of [...ancien.attributes]) {
    if (!nouveau.hasAttribute(name)) ancien.removeAttribute(name);
  }
  for (const { name, value } of nouveau.attributes) ancien.setAttribute(name, value);
  const enfants = [...nouveau.childNodes];
  enfants.forEach((apres, i) => {
    const avant = ancien.childNodes[i];
    if (!avant) ancien.append(apres);
    else if (avant.isEqualNode(apres)) return;
    // Un lien ne prend pas l'adresse d'un autre : une adresse qui s'écrit ne fait que s'allonger.
    else if (
      avant.nodeName === apres.nodeName &&
      (avant.nodeName !== 'A' || apres.getAttribute('href').startsWith(avant.getAttribute('href')))
    ) {
      majNoeud(avant, apres);
    } else avant.replaceWith(apres);
  });
  while (ancien.childNodes.length > enfants.length) ancien.lastChild.remove();
}

// Les blocs gardés (plus longue suite commune, dans l'ordre) restent en place.
function majBlocs(ancien, nouveau) {
  const avant = [...ancien.children];
  const apres = [...nouveau.children];
  const pareil = (i, j) =>
    avant[i].isEqualNode(apres[j]) || (i === avant.length - 1 && prolonge(avant[i], apres[j]));
  // `communs[i][j]` : le nombre de blocs gardés à partir de `avant[i]` et `apres[j]`.
  const communs = Array.from({ length: avant.length + 1 }, () =>
    new Array(apres.length + 1).fill(0),
  );
  for (let i = avant.length - 1; i >= 0; i--) {
    for (let j = apres.length - 1; j >= 0; j--) {
      const pris = pareil(i, j) ? communs[i + 1][j + 1] + 1 : 0;
      communs[i][j] = Math.max(communs[i + 1][j], communs[i][j + 1], pris);
    }
  }
  const gardes = new Map();
  for (let i = 0, j = 0; communs[i]?.[j]; ) {
    if (communs[i + 1][j] === communs[i][j]) i++;
    else if (pareil(i, j) && communs[i][j] === communs[i + 1][j + 1] + 1) gardes.set(j++, avant[i++]);
    else j++;
  }
  const restants = new Set(gardes.values());
  for (const bloc of avant) {
    if (!restants.has(bloc)) bloc.remove();
  }
  let suivant = ancien.firstElementChild;
  apres.forEach((bloc, j) => {
    const garde = gardes.get(j);
    if (!garde) {
      ancien.insertBefore(bloc, suivant);
      return;
    }
    if (!garde.isEqualNode(bloc)) majNoeud(garde, bloc);
    suivant = garde.nextElementSibling;
  });
}

// C-024. La réponse qui s'écrit, puis finie (avec `date`), mise à jour sur place dans le `li` rendu
// par `echange()`. Rend `false` si le focus y était et n'y a plus de lien où aller.
export function majReponse(element, { date, texte }) {
  const actif = document.activeElement;
  const dedans = element.contains(actif);
  const adresse = actif?.getAttribute('href');
  const qui = element.querySelector(':scope > .qui');
  if (date && !qui.querySelector('time')) qui.append(heure(date));
  majBlocs(element.querySelector(':scope > .texte-md'), texteMisEnForme(texte, { liens: true }));
  if (!dedans || document.activeElement === actif) return true;
  const lien = [...element.querySelectorAll('a')].find((a) => a.getAttribute('href') === adresse);
  lien?.focus({ preventScroll: true });
  return Boolean(lien);
}

// Une question finie, dans le contenu d'un échange : sans ses options.
export const questionFinie = ({ sujet, question: texte, reponse }) => [
  h('p', { class: 'doux petit repondu' }, sujet),
  h('p', { class: 'repondu' }, texte),
  h(
    'p',
    { class: 'repondu' },
    h('b', null, reponse ? `Ta réponse\u00a0: ${reponse}` : 'Sans réponse'),
  ),
];

export const fil = (echanges) =>
  h('ol', { class: 'echanges', 'aria-label': 'Fil de la discussion' }, echanges);

// Dans `lieu`, qui défile, ce qui est atteint au clavier se montre en entier, ou par son début s'il
// est plus grand que la place. Le navigateur ne le fait pas : d'un champ, il ne montre que le
// curseur. `occupe` : un focus à ne pas suivre ; `avant` : à faire avant de mesurer.
function montrerLAtteint(lieu, { occupe, avant } = {}) {
  // Un clic ne déplace rien, même sur un champ, que le navigateur dit pourtant `:focus-visible`.
  let auPointeur = false;
  lieu.addEventListener('pointerdown', () => {
    auPointeur = true;
    // Après le `click`, qui peut encore donner le focus (un libellé).
    const relacher = () => setTimeout(() => (auPointeur = false));
    addEventListener('pointerup', relacher, { once: true, capture: true });
    addEventListener('pointercancel', relacher, { once: true, capture: true });
  });

  lieu.addEventListener('focusin', ({ target }) => {
    if (auPointeur || occupe?.() || target === lieu || !target.matches(':focus-visible')) return;
    avant?.();
    const cadre = lieu.getBoundingClientRect();
    const { scrollPaddingTop, scrollPaddingBottom } = getComputedStyle(lieu);
    // D'une option, le focus entoure toute la ligne, pas sa seule case.
    const { top, bottom } = (target.closest('.option') ?? target).getBoundingClientRect();
    const avantLeHaut = top - cadre.top - Number.parseFloat(scrollPaddingTop);
    const apresLeBas = bottom - cadre.bottom + Number.parseFloat(scrollPaddingBottom);
    if (avantLeHaut < 0) lieu.scrollTop += avantLeHaut;
    else if (apresLeBas > 0) lieu.scrollTop += Math.min(apresLeBas, avantLeHaut);
  });
}

// C-024. La zone qui défile et « Aller en bas ». La vue pose le fil, puis la proposition, dans
// `contenu`, et le met à jour par `changer(modifier, lecture)`, `lecture` étant la réponse qui
// s'écrit. « Il suit » est retenu : un fil qui suit est remis en bas après `changer` ou quand la zone
// change de taille ; sinon ce qu'on lit reste en place.
export function zoneDeFil() {
  const contenu = h('div');
  const defile = h(
    'section',
    { class: 'defile', tabindex: '0', 'aria-label': 'Conversation' },
    contenu,
  );
  const element = h('div', { class: 'zone' }, defile);
  const prendreLeFocus = () => defile.focus({ preventScroll: true });
  const aller = bouton('Aller en bas', {
    action: () => {
      placerEnBas();
      prendreLeFocus();
    },
  });
  aller.classList.add('en-bas');
  let suit = true;
  // La dernière position vue : un `scroll` en retard, sans déplacement, ne dit rien du suivi.
  let position = 0;
  let enChangement = false;

  // « En bas », à quelques pixels près.
  const enBas = () => defile.scrollHeight - defile.clientHeight - defile.scrollTop <= 4;

  // Le bouton n'est là que si le fil n'est pas en bas ; son focus passe à la zone.
  function accorder() {
    position = defile.scrollTop;
    if (!enBas()) {
      if (aller.parentNode !== element) element.append(aller);
      return;
    }
    if (document.activeElement === aller) prendreLeFocus();
    aller.remove();
  }

  const descendre = () => {
    defile.scrollTop = defile.scrollHeight;
  };

  function placerEnBas() {
    suit = true;
    descendre();
    accorder();
  }

  function auDefilement() {
    if (defile.scrollTop === position) return;
    suit = enBas();
    accorder();
  }
  defile.addEventListener('scroll', auDefilement, { passive: true });

  const tailles = new ResizeObserver((vues) => {
    if (!element.isConnected) return;
    if (suit && vues.some((v) => v.target === defile)) descendre();
    else suit = enBas();
    accorder();
  });
  tailles.observe(defile);
  tailles.observe(contenu);

  montrerLAtteint(defile, {
    occupe: () => enChangement,
    // Le focus a pu faire défiler avant le `scroll` : la place réservée au bouton en dépend.
    avant: auDefilement,
  });

  // Les éléments visibles dans la zone, avec leur place.
  function visibles(elements) {
    const cadre = defile.getBoundingClientRect();
    return elements
      .map((e) => ({ element: e, rect: e.getBoundingClientRect() }))
      .filter(({ rect }) => rect.height && rect.bottom > cadre.top && rect.top < cadre.bottom);
  }

  // Ce qu'on lit ; le premier encore là après le changement sert de repère. Les blocs visibles de la
  // réponse qui s'écrit, sinon l'élément qui a le focus, puis les éléments visibles.
  function reperes(lecture) {
    const blocs = visibles([...(lecture?.querySelectorAll(':scope > .texte-md > *') ?? [])]);
    if (blocs.length) return blocs;
    const actif = document.activeElement;
    const candidats = [...contenu.querySelectorAll('*')].filter((e) => !e.firstElementChild);
    if (contenu.contains(actif)) candidats.unshift(actif);
    return visibles(candidats);
  }

  function changer(modifier, lecture) {
    // Un défilement dont le `scroll` n'est pas encore passé compte déjà.
    auDefilement();
    const avant = suit ? [] : reperes(lecture);
    enChangement = true;
    try {
      modifier();
    } finally {
      enChangement = false;
    }
    if (suit) descendre();
    else {
      const repere = avant.find((r) => r.element.isConnected);
      if (repere) {
        defile.scrollTop += repere.element.getBoundingClientRect().top - repere.rect.top;
      }
      suit = enBas();
    }
    accorder();
  }

  return { element, contenu, placerEnBas, changer, prendreLeFocus };
}

// C-024. Les questions ouvertes, entre la zone du fil et la saisie ; sans question, la vue retire
// `element`. `formulaires` : un `<form>` par demande. `inactive` : Kabiri arrêté.
export function zoneDeQuestions() {
  const element = h('section', { class: 'a-repondre', 'aria-label': "Question de l'agent" });
  montrerLAtteint(element);
  return {
    element,
    montrer(formulaires, inactive) {
      for (const present of [...element.children]) {
        if (!formulaires.includes(present)) present.remove();
      }
      // Déplacé, un élément perdrait le focus.
      formulaires.forEach((formulaire, i) => {
        if (element.children[i] !== formulaire) {
          element.insertBefore(formulaire, element.children[i] ?? null);
        }
      });
      // Un bouton en cours d'envoi et les choix de son formulaire gardent leur état.
      for (const e of element.querySelectorAll('fieldset, [data-envoi]:not([aria-busy])')) {
        if (e.matches('fieldset') && e.form.querySelector('[aria-busy]')) continue;
        e.disabled = inactive;
      }
      // Ses commandes désactivées, la zone doit s'atteindre avec Tab pour défiler au clavier.
      if (inactive) element.setAttribute('tabindex', '0');
      else element.removeAttribute('tabindex');
    },
  };
}

// Règle `scrollTop` sur la ligne du curseur, sans toucher au focus ni à la sélection : le
// navigateur ne la remontre pas quand le champ rétrécit. Sa place se lit sur une copie du texte,
// de même police et de même largeur.
function montrerLeCurseur(saisie) {
  const { font, letterSpacing, padding } = getComputedStyle(saisie);
  const curseur = h('span', null, saisie.value.slice(saisie.selectionEnd) || '.');
  const copie = h('div', null, saisie.value.slice(0, saisie.selectionEnd), curseur);
  Object.assign(copie.style, {
    position: 'absolute',
    visibility: 'hidden',
    top: '0',
    width: `${saisie.clientWidth}px`,
    whiteSpace: 'pre-wrap',
    overflowWrap: 'break-word',
    font,
    letterSpacing,
    padding,
  });
  document.body.append(copie);
  // Le premier morceau de la suite : la ligne du curseur.
  const [ligne] = curseur.getClientRects();
  const haut = ligne.top - copie.getBoundingClientRect().top;
  copie.remove();
  saisie.scrollTop = haut - (saisie.clientHeight - ligne.height) / 2;
}

// C-021, « Place » : la pile des toasts garde sa place si elle tient sous la carte collée, sinon
// elle passe au-dessus. `--sous-pile` : la hauteur à laisser sous elle.
function degagerLaSaisie(carte, pile) {
  const { top, bottom, height } = carte.getBoundingClientRect();
  const marge = Number.parseFloat(getComputedStyle(pile).left);
  // Sans hauteur, la carte n'est pas dans la page.
  const tient = !height || innerHeight - bottom >= pile.offsetHeight + marge;
  document.documentElement.style.setProperty('--sous-pile', `${tient ? 0 : innerHeight - top}px`);
}

// C-012, variante `collée`. `champ` : celui de `champ()` ; `actions` : des boutons. La ligne d'état
// reste dans la page, vide au repos, pour être annoncée ; `element.dataset.etat` donne son
// identifiant, pour en faire la raison d'un bouton.
export function saisieCollee({ champ: saisie, actions }) {
  const etat = h('p', { class: 'aide', role: 'status', id: identifiant('etat') });
  const element = h(
    'form',
    { class: 'carte collee', 'data-etat': etat.id },
    saisie.element,
    h('div', { class: 'actions' }, actions, etat),
  );
  const pile = document.querySelector('.toasts');
  // Hors de la page, elle laisse la place à celle qui y est ; sans aucune, la pile reprend la
  // sienne.
  const degager = () => {
    if (element.isConnected || !document.querySelector('.carte.collee')) {
      degagerLaSaisie(element, pile);
    }
  };
  // Serrée (C-012) juste après les questions ouvertes : en le devenant, le champ montre le curseur.
  let serree = false;
  // `--h-saisie`, sa hauteur, qui suit le champ, et 0 sans saisie : la liste de C-026 s'arrête
  // au-dessus d'elle.
  const suivi = new ResizeObserver(() => {
    // Hors de la page, le champ perd son défilement : à son retour, il le montre de nouveau.
    const serre =
      element.isConnected && Boolean(element.previousElementSibling?.matches('.a-repondre'));
    if (serre && !serree) montrerLeCurseur(saisie.saisie);
    serree = serre;
    if (element.isConnected || !document.querySelector('.carte.collee')) {
      document.documentElement.style.setProperty('--h-saisie', `${element.offsetHeight}px`);
    }
    // La carte bouge aussi quand ce qui la contient grandit, sans changer de taille elle-même.
    for (let e = element.parentElement; e && e !== document.body; e = e.parentElement) {
      suivi.observe(e);
    }
    degager();
  });
  suivi.observe(element);
  suivi.observe(pile);
  addEventListener('scroll', degager, { passive: true });
  addEventListener('resize', degager);
  return {
    element,
    // `contenu` : un texte, ou une liste de textes et de nœuds. Récrit à l'identique, un
    // `role="status"` peut être annoncé à nouveau, et son lien perdrait le focus.
    dire(contenu) {
      const neufs = [contenu]
        .flat()
        .filter((x) => x !== '')
        .map((x) => (typeof x === 'string' ? document.createTextNode(x) : x));
      const pareil =
        neufs.length === etat.childNodes.length &&
        neufs.every((n, i) => n.isEqualNode(etat.childNodes[i]));
      if (!pareil) etat.replaceChildren(...neufs);
    },
  };
}

// C-026. Le signalement d'une ligne : un seul, la question l'emporte.
function signalement({ illisible, question: posee, dernier }) {
  if (illisible) return pastille('Illisible', { variante: 'erreur' });
  if (posee) return pastille('Question pour toi', { variante: 'alerte' });
  return dernier?.etat === 'en-cours'
    ? pastille("L'agent répond", { variante: 'information' })
    : null;
}

// C-026. La liste des discussions, repliée derrière son bouton sur un écran étroit. `montrer`
// reçoit les lignes de `discussions.json`, dans l'ordre à afficher, et l'identifiant de la
// discussion ouverte, ou null. `choisir(id)` est appelé au clic sur une ligne, la liste repliée.
export function historique({ choisir }) {
  const fleche = h('span', { 'aria-hidden': 'true' }, '▾');
  const deplier = (ouvert) => {
    element.classList.toggle('ouvert', ouvert);
    ouvrir.setAttribute('aria-expanded', ouvert);
    fleche.textContent = ouvert ? '▴' : '▾';
  };
  const ouvrir = bouton('Historique', {
    action: () => deplier(!element.classList.contains('ouvert')),
  });
  ouvrir.classList.add('ouvrir');
  ouvrir.setAttribute('aria-expanded', 'false');
  ouvrir.setAttribute('aria-controls', 'anciennes');
  ouvrir.append(fleche);
  const liste = h('ul', { id: 'anciennes' });
  const vide = h('p', { class: 'aide' }, "Tes discussions s'afficheront ici.");
  const echap = (evenement) => {
    if (evenement.key !== 'Escape' || !element.classList.contains('ouvert')) return;
    deplier(false);
    ouvrir.focus();
  };
  // Un focus qui sort de la liste la replie. Sans nouvelle cible, il n'est pas sorti : une ligne
  // que `montrer` déplace le perd un instant.
  const sortie = ({ relatedTarget }) => {
    if (relatedTarget && !element.contains(relatedTarget)) deplier(false);
  };
  const element = h(
    'nav',
    { class: 'historique', 'aria-label': 'Historique', on: { keydown: echap, focusout: sortie } },
    ouvrir,
    h('h2', null, 'Historique'),
    liste,
  );
  // Un clic ailleurs la replie aussi, même si ce qui le reçoit l'arrête.
  const clicAilleurs = ({ target }) => {
    if (!element.contains(target)) deplier(false);
  };
  document.addEventListener('click', clicAilleurs, true);
  // Par identifiant : la ligne, son lien et ce qu'il montre.
  const lignes = new Map();

  function ligneDe(id) {
    const surChoix = () => {
      deplier(false);
      choisir(id);
    };
    const lien = h('a', { href: `#/discussion/${id}`, on: { click: surChoix } });
    const ligne = { element: h('li', null, lien), lien, cle: '' };
    lignes.set(id, ligne);
    return ligne;
  }

  function ecrire(ligne, discussion, ouverte) {
    const { lien } = ligne;
    const { titre, activite } = discussion;
    const date = activite ? heure(activite) : null;
    const marque = signalement(discussion);
    const cle = JSON.stringify([titre, activite, date?.textContent, marque?.textContent]);
    if (cle !== ligne.cle) {
      lien.replaceChildren(titre ?? 'Discussion', h('span', { class: 'detail' }, date, marque));
      ligne.cle = cle;
    }
    if (!ouverte) lien.removeAttribute('aria-current');
    else if (!lien.ariaCurrent) lien.setAttribute('aria-current', 'page');
  }

  return {
    element,
    montrer({ discussions, ouverte }) {
      // Déplacer une ligne lui retire le focus, et le navigateur peut faire défiler la liste pour
      // suivre ce qu'elle montrait : les deux sont rendus.
      const actif = document.activeElement;
      const defile = liste.scrollTop;
      const gardees = new Set(discussions.map((d) => d.id));
      for (const [id, ligne] of lignes) {
        if (gardees.has(id)) continue;
        ligne.element.remove();
        lignes.delete(id);
      }
      discussions.forEach((discussion, rang) => {
        const ligne = lignes.get(discussion.id) ?? ligneDe(discussion.id);
        ecrire(ligne, discussion, discussion.id === ouverte);
        const place = liste.children[rang] ?? null;
        if (place !== ligne.element) liste.insertBefore(ligne.element, place);
      });
      if (discussions.length) vide.replaceWith(liste);
      else liste.replaceWith(vide);
      if (liste.contains(actif) && document.activeElement !== actif) {
        actif.focus({ preventScroll: true });
      }
      if (liste.scrollTop !== defile) liste.scrollTop = defile;
    },
    // Fait défiler la liste seule : `scrollIntoView` ferait aussi défiler la page.
    rendreVisible(id) {
      const ligne = lignes.get(id)?.element;
      if (!ligne) return;
      const { top, bottom } = ligne.getBoundingClientRect();
      const cadre = liste.getBoundingClientRect();
      if (top < cadre.top) liste.scrollTop -= cadre.top - top;
      else if (bottom > cadre.bottom) liste.scrollTop += bottom - cadre.bottom;
    },
  };
}

// C-025. Le titre d'une carte : « 1 ticket proposé », « 3 tickets créés ».
const compteDeTickets = (n, fait) => `${pluriel(n, 'ticket')} ${fait}${n > 1 ? 's' : ''}`;
const regionProposition = (carte) =>
  h('section', { class: 'proposition', 'aria-label': 'Proposition de tickets' }, carte);
const TOUT_RETIRE =
  "Tu as retiré tous les tickets. Demande une autre liste à l'agent, ou recharge la page pour retrouver celle-ci.";

// C-025. `demandes` : `[{ titre, texte }]`, dans l'ordre reçu. `texteMax` : la longueur permise à
// un texte. `creer(demandes)` n'est appelé que si elles sont toutes valides.
export function proposition({ demandes, texteMax, creer }) {
  const compte = h('h2', { tabindex: -1 });
  const aide = h('p', { class: 'aide' });
  const liste = h('ol');
  const erreur = zoneErreur();
  const etat = h('p', { class: 'aide', role: 'status', id: identifiant('etat') });
  const creation = bouton('', { principal: true, action: valider });
  const actions = h('div', { class: 'actions' }, creation, etat);
  const carte = h('div', { class: 'carte' }, compte, aide, liste, erreur, actions);
  let tickets = demandes.map(propose);
  let avertissements = [];
  let arrete = false;
  // Pendant la création : rend à chaque contrôle son état.
  let rendre = null;

  const nomDe = (t) => enUneLigne(t.titre.saisie.value) || 'Sans titre';
  // Comme Kabiri la comptera : titre sur une ligne, texte sans espaces autour.
  const saisieDe = (t) => ({
    titre: enUneLigne(t.titre.saisie.value),
    texte: t.texte.saisie.value.trim(),
  });
  const lire = () => tickets.map(saisieDe);

  function propose({ titre, texte }) {
    const ticket = {
      titre: champ({ libelle: 'Titre', valeur: titre }),
      texte: champ({ libelle: 'Texte', variante: 'longue', valeur: texte }),
      resume: h('summary'),
      monter: bouton('Monter', { action: () => deplacer(ticket, -1) }),
      descendre: bouton('Descendre', { action: () => deplacer(ticket, 1) }),
      retirer: bouton('Retirer', { action: () => retirer(ticket) }),
    };
    const champs = [ticket.titre.element, ticket.texte.element];
    for (const element of champs) element.classList.add('champ');
    ticket.details = h('details', null, ticket.resume, champs);
    ticket.element = h(
      'li',
      { class: 'propose' },
      ticket.details,
      h('div', { class: 'ranger' }, ticket.monter, ticket.descendre, ticket.retirer),
    );
    ticket.titre.saisie.addEventListener('input', () => ranger());
    return ticket;
  }

  const actualiser = () => {
    creation.disabled = !tickets.length || arrete || rendre !== null;
  };

  // Numéros, noms et boutons, d'après la liste.
  function ranger() {
    const n = tickets.length;
    compte.textContent = n ? compteDeTickets(n, 'proposé') : 'Aucun ticket à créer';
    aide.textContent =
      n > 1
        ? 'Ouvre un ticket pour lire ou changer son texte. Une fois créés, ils vont à la fin de « Prêt », et Kabiri les traite dans cet ordre.'
        : 'Ouvre le ticket pour lire ou changer son texte. Une fois créé, il va à la fin de « Prêt », et Kabiri le traite à son tour.';
    tickets.forEach((t, rang) => {
      const nom = nomDe(t);
      t.resume.textContent = `${rang + 1}. ${nom}`;
      for (const b of [t.monter, t.descendre, t.retirer]) {
        b.setAttribute('aria-label', `${b.textContent} : ${nom}`);
      }
      t.monter.disabled = rang === 0;
      t.descendre.disabled = rang === n - 1;
    });
    const plusieurs = n > 1 ? `Créer les ${n} tickets` : 'Créer le ticket';
    creation.textContent = n ? plusieurs : 'Créer les tickets';
    actualiser();
  }

  function deplacer(ticket, sens) {
    const rang = tickets.indexOf(ticket);
    const voisin = tickets[rang + sens];
    tickets[rang + sens] = ticket;
    tickets[rang] = voisin;
    // Le voisin change de place, pas le ticket déplacé.
    if (sens < 0) ticket.element.after(voisin.element);
    else ticket.element.before(voisin.element);
    ranger();
    const boutons = [ticket.monter, ticket.descendre];
    if (sens > 0) boutons.reverse();
    boutons.find((b) => !b.disabled).focus();
    etat.textContent = `« ${nomDe(ticket)} » est en place ${rang + sens + 1} sur ${tickets.length}.`;
  }

  function retirer(ticket) {
    const nom = nomDe(ticket);
    if (!confirm(`Retirer « ${nom} » de la proposition ?`)) return;
    const rang = tickets.indexOf(ticket);
    tickets.splice(rang, 1);
    ticket.element.remove();
    if (!tickets.length) {
      aide.remove();
      liste.remove();
      erreur.textContent = '';
      creation.setAttribute('aria-describedby', etat.id);
    }
    ranger();
    etat.textContent = tickets.length ? `« ${nom} » est retiré.` : TOUT_RETIRE;
    ((tickets[rang] ?? tickets[rang - 1])?.resume ?? compte).focus();
  }

  // Chaque ticket refusé s'ouvre, son erreur sous le champ ; le focus va au premier.
  function valider() {
    erreur.textContent = '';
    let premier;
    for (const ticket of tickets) {
      const { titre, texte } = saisieDe(ticket);
      const fautes = [
        [
          ticket.titre,
          (!titre && 'Donne un titre à ce ticket.') ||
            (titre.length > TITRE_MAX && `Titre trop long : ${TITRE_MAX} caractères au plus.`),
        ],
        [
          ticket.texte,
          (!texte && 'Écris le texte de ce ticket.') ||
            (texte.length > texteMax &&
              `Texte trop long : ${nombre(texteMax)} caractères au plus.`),
        ],
      ];
      for (const [saisi, faute] of fautes) {
        saisi.montrer(faute || '');
        if (!faute) continue;
        ticket.details.open = true;
        premier ??= saisi.saisie;
      }
    }
    if (premier) premier.focus();
    else creer(lire());
  }

  liste.append(...tickets.map((t) => t.element));
  ranger();
  // Relu des champs : ce qu'ils normalisent n'est pas une retouche.
  const recues = JSON.stringify(lire());

  return {
    element: regionProposition(carte),
    demandes: lire,
    retouchee: () => JSON.stringify(lire()) !== recues,
    // Les avis (C-004) au-dessus de la carte, à la place des précédents.
    avertir(...avis) {
      for (const ancien of avertissements) ancien.remove();
      avertissements = avis;
      carte.before(...avis);
    },
    signaler(texte) {
      erreur.textContent = texte;
    },
    occuper(oui) {
      if (oui === (rendre !== null)) return;
      if (oui) {
        const controles = [...carte.querySelectorAll('button, input, textarea')];
        const avant = controles.map((c) => c.disabled);
        const repos = chargement(creation, 'Création…');
        for (const c of controles) c.disabled = true;
        rendre = () => {
          repos();
          controles.forEach((c, i) => {
            c.disabled = avant[i];
          });
        };
      } else {
        rendre();
        rendre = null;
      }
      actualiser();
    },
    arreter(oui) {
      arrete = oui;
      actualiser();
    },
  };
}

// C-025, tickets créés : la même région, avec la liste C-023. `tickets` :
// `[{ id, titre, ouvrir, inactif }]` ; sans `ouvrir`, le ticket est supprimé, sauf `inactif` : on ne
// le sait pas, « Ouvrir » est désactivé.
export function ticketsCrees({ tickets, precision }) {
  const elements = tickets.map(({ id, titre, ouvrir, inactif }) => {
    let controle = null;
    if (ouvrir || inactif) {
      controle = bouton('Ouvrir', {
        action: ouvrir,
        nom: `Ouvrir le ticket #${id} : ${titre}`,
      });
      controle.disabled = !ouvrir;
      // Le focus lui revient après un nouveau dessin.
      controle.dataset.cle = `cree-${id}`;
    }
    const detail = controle ? null : 'Ce ticket a été supprimé.';
    return { nom: `#${id} ${titre}`, detail, controle };
  });
  return regionProposition(
    h(
      'div',
      { class: 'carte' },
      h('h2', { tabindex: -1, 'data-cle': 'crees' }, compteDeTickets(tickets.length, 'créé')),
      precision ? h('p', { class: 'aide' }, precision) : null,
      listeElements(elements),
    ),
  );
}

// C-015. La bulle d'un graphique, au survol et au focus ; une seule pour toute la page.
let bulle = null;
export function cacherBulle() {
  if (bulle) bulle.style.display = 'none';
}
function montrerBulle(evenement, contenu) {
  bulle ??= document.body.appendChild(h('div', { id: 'bulle', role: 'status' }));
  bulle.replaceChildren(...contenu);
  bulle.style.display = 'block';
  let { clientX: x, clientY: y } = evenement;
  // Au focus, il n'y a pas de pointeur.
  if (!x) ({ left: x, top: y } = evenement.target.getBoundingClientRect());
  const gauche = Math.min(innerWidth - bulle.offsetWidth - 10, x + 14);
  const dessous = y + bulle.offsetHeight + 24 <= innerHeight;
  bulle.style.left = `${Math.max(8, gauche)}px`;
  bulle.style.top = `${dessous ? y + 16 : y - bulle.offsetHeight - 12}px`;
}
const avecBulle = (contenu) => ({
  pointermove: (e) => montrerBulle(e, contenu()),
  pointerleave: cacherBulle,
});

// Marge de gauche des graphiques, où s'écrivent les graduations et les noms des bandes.
const MARGE = 46;
const pas = (max) => {
  const puissance = 10 ** Math.floor(Math.log10(max || 1));
  return [1, 2, 2.5, 5, 10].map((x) => x * puissance).find((x) => max / x <= 4);
};
// Les graduations jusqu'à `max`, à la hauteur de chacune et comme elles s'écrivent : autant de
// décimales que le pas, « 0 » pour zéro. `abreger` : en « M » ou en « k », d'après le plus grand trait.
function graduations(max, abreger) {
  const ecart = pas(max);
  const nombreDePas = Math.floor(max / ecart);
  const unites = abreger
    ? [
        [1e6, '\u00a0M'],
        [1e3, '\u00a0k'],
      ]
    : [];
  const [unite, suffixe] = unites.find(([u]) => nombreDePas * ecart >= u) ?? [1, ''];
  let decimales = 0;
  while (!Number.isInteger(Number(((ecart / unite) * 10 ** decimales).toFixed(6)))) decimales++;
  return Array.from({ length: nombreDePas + 1 }, (_, i) => [
    i * ecart,
    i ? `${nombre((i * ecart) / unite, decimales)}${suffixe}` : '0',
  ]);
}

// Une barre par point. `points` : { valeur, nom (lu), bulle(), clic (facultatif) }. Une valeur
// `null`, inconnue, n'a pas de barre : sa place garde le focus, la bulle et le lien.
// `tendance` : les valeurs d'une courbe par-dessus, `null` où elle n'en a pas.
export function graphique(points, { largeur, nom, abreger = false, tendance = [] }) {
  const H = 150;
  const pasX = (largeur - MARGE - 8) / points.length;
  const epaisseur = Math.min(24, Math.max(1.5, pasX - 2));
  // `null` compte pour zéro dans `Math.max` : rien de connu laisse le seul trait du zéro.
  const max = Math.max(0, ...points.map((p) => p.valeur)) * 1.05;
  const y = (v) => H - (max && v / max) * (H - 8);
  const traits = graduations(max, abreger).map(([v, texte]) => [
    svg('line', { x1: MARGE, x2: largeur - 8, y1: y(v), y2: y(v), stroke: 'var(--trait)' }),
    svg('text', { x: MARGE - 8, y: y(v) + 4, 'text-anchor': 'end' }, texte),
  ]);
  const barre = (i, valeur) => {
    const x = MARGE + i * pasX + (pasX - epaisseur) / 2;
    const haut = y(valeur);
    const r = Math.min(epaisseur / 2, 4, H - haut);
    const d = `M${x},${H}V${haut + r}Q${x},${haut} ${x + r},${haut}H${x + epaisseur - r}Q${x + epaisseur},${haut} ${x + epaisseur},${haut + r}V${H}Z`;
    return svg('path', { class: 'barre-g', d });
  };
  const barres = points.map((p, i) =>
    svg(
      'g',
      {
        class: 'col',
        tabindex: '0',
        role: 'link',
        'aria-label': p.nom,
        on: {
          ...avecBulle(p.bulle),
          focus: (e) => montrerBulle(e, p.bulle()),
          blur: cacherBulle,
          click: p.clic,
          keydown: p.clic && ((e) => e.key === 'Enter' && p.clic()),
        },
      },
      p.valeur === null ? null : barre(i, p.valeur),
      svg('rect', { class: 'zone', x: MARGE + i * pasX, y: 0, width: pasX, height: H }),
    ),
  );
  const trace = tendance
    .map((v, i) => (v === null ? null : [MARGE + i * pasX + pasX / 2, y(v)].join(',')))
    .filter(Boolean)
    .join('L');
  const courbe = (stroke, epais) =>
    svg('path', {
      d: `M${trace}`,
      fill: 'none',
      stroke,
      'stroke-width': epais,
      'stroke-linejoin': 'round',
      'pointer-events': 'none',
    });
  return svg(
    'svg',
    { viewBox: `0 0 ${largeur} ${H + 4}`, height: H + 4, role: 'group', 'aria-label': nom },
    traits,
    barres,
    trace ? [courbe('var(--carte)', 5), courbe('var(--texte)', 2)] : null,
  );
}

// Sous les barres : leurs dates, puis une bande par `rangee` ({ nom, valeurs, court, bulle }).
export function bandes(dates, rangees, { largeur, nom }) {
  const pasX = (largeur - MARGE - 8) / dates.length;
  let ecrite = -99;
  const axe = dates.map((date, i) => {
    const x = MARGE + i * pasX + pasX / 2;
    if (x - ecrite <= 58 || (i && dates[i - 1] === date)) return null;
    ecrite = x;
    return svg('text', { x, y: 13, 'text-anchor': 'middle' }, date);
  });
  const traces = rangees.map(({ nom: rangee, valeurs, court, bulle }, rang) => {
    const y = 24 + rang * 26;
    const parties = [svg('text', { x: MARGE - 6, y: y + 14, 'text-anchor': 'end' }, rangee)];
    // Une seule bande pour les barres voisines de même valeur.
    for (let i = 0, j = 0; i < valeurs.length; i = j) {
      while (j < valeurs.length && valeurs[j] === valeurs[i]) j++;
      const x = MARGE + i * pasX;
      const l = (j - i) * pasX - 2;
      const tient = (t) => l > t.length * 6.4 + 8;
      const texte = tient(valeurs[i]) ? valeurs[i] : court(valeurs[i]);
      const [valeur, n] = [valeurs[i], j - i];
      parties.push(
        svg(
          'g',
          { on: avecBulle(() => bulle(valeur, n)) },
          svg('rect', { x, y, width: Math.max(1, l), height: 20, rx: 3, fill: 'var(--bande)' }),
          tient(texte)
            ? svg(
                'text',
                { x: x + l / 2, y: y + 14, 'text-anchor': 'middle', class: 'sur-bande' },
                texte,
              )
            : null,
        ),
      );
    }
    return parties;
  });
  return svg(
    'svg',
    { viewBox: `0 0 ${largeur} 74`, height: 74, role: 'img', 'aria-label': nom },
    axe,
    traces,
  );
}

// Listes d'un panneau : des paires [nom, valeur].
export const lignes = (paires) =>
  h(
    'ul',
    null,
    paires.map(([nom, valeur]) => h('li', null, h('span', null, nom), h('span', null, valeur))),
  );
// Des paires [nom, valeur], ou des triplets avec une précision écrite avant la valeur. `tokens` :
// la variante dont la valeur écrite porte aussi ses tokens.
export function repartition(paires, ecrire, { tokens = false } = {}) {
  const precise = paires.some((p) => p.length > 2);
  const max = Math.max(...paires.map(([, v]) => v), 0.001);
  return h(
    'div',
    { class: ['rep', precise ? '' : 'trois', tokens ? 'tokens' : ''].filter(Boolean).join(' ') },
    paires.map(([nom, valeur, precision], rang) => {
      const trace = h('div', { class: 'trace' });
      trace.style.width = `${(valeur * 100) / max}%`;
      return [
        h('span', null, nom),
        h('div', { class: 'piste' }, trace),
        precise ? h('span', { class: 'n doux' }, precision) : null,
        h('span', { class: 'n' }, ecrire(valeur, rang)),
      ];
    }),
  );
}

// Rend le focus à `origine`, ou à l'élément qui l'a remplacée si la vue l'a redessinée.
export function rendreFocus(origine) {
  const cle = origine?.dataset.cle;
  const retour =
    !origine?.isConnected && cle
      ? document.querySelector(`[data-cle="${CSS.escape(cle)}"]`)
      : origine;
  // Sans défiler : la page resterait sinon remontée jusqu'au bouton.
  retour?.focus({ preventScroll: true });
}

// Le toast (C-021) qui a le focus.
export const toastActif = () => document.activeElement?.closest('.toast');

// Un panneau modal rend inerte le reste de la page : la pile des toasts le suit. `actif`, le toast
// qui avait le focus, le reprend.
export function placerPile(parent, actif = toastActif()) {
  const pile = document.querySelector('.toasts');
  if (!pile) return;
  parent.append(pile);
  actif?.focus({ preventScroll: true });
}

// C-022. Le genre d'une entrée en mots ; un outil ajoute son nom.
const GENRES = {
  consigne: 'Consigne',
  message: 'Message',
  outil: 'Outil',
  resultat: 'Résultat',
  erreur: 'Résultat en erreur',
};

const texteCoupe = ({ texte, longueur }) =>
  longueur
    ? h(
        'p',
        { class: 'note' },
        `Texte coupé : ${nombre([...texte].length)} caractères montrés sur ${nombre(longueur)}.`,
      )
    : null;

function contenuDEntree(entree) {
  const { genre, outil, texte } = entree;
  const resultat = genre === 'resultat' || genre === 'erreur';
  const mots = h(
    'span',
    { class: { outil: 'genre outil', erreur: 'genre rate' }[genre] ?? 'genre' },
    outil ? `${GENRES[genre]} · ${outil}` : GENRES[genre],
  );
  if (resultat && !texte.trim()) return [mots, h('p', null, 'Résultat vide')];
  if (resultat) {
    return h(
      'details',
      { open: genre === 'erreur' },
      h('summary', null, mots, ` · ${texte.trim().split('\n', 1)[0]}`),
      h('pre', null, texte),
      texteCoupe(entree),
    );
  }
  const corps = texte ? h(genre === 'outil' ? 'pre' : 'p', null, texte) : null;
  return [mots, corps, texteCoupe(entree)];
}

const entreeDeJournal = (entree) =>
  h(
    'li',
    { class: 'entree' },
    h('time', { datetime: entree.heure }, entree.heure ? heureSeconde(entree.heure) : null),
    h('div', null, contenuDEntree(entree)),
  );

const plusAnciennes = (n) =>
  n === 1
    ? "1 entrée plus ancienne n'est pas montrée."
    : `${nombre(n)} entrées plus anciennes ne sont pas montrées.`;

// Le choix d'un journal et ses entrées, le corps d'un panneau `journal`. Il ne lit rien : la vue lui
// donne les journaux `{ id, nom, tache, fini }`, le choix et les entrées. Liste et entrées changent
// en place : focus, dépliages et défilement restent.
export function journal({ surChoix, surSuite }) {
  const liste = h('ul');
  const agents = new Map();
  const titre = h('h2');
  const suite = bouton('', { action: surSuite });
  const barre = h('div', { class: 'barre-j' }, titre);
  const zone = h('section', { class: 'entrees', tabindex: '0' });
  // La liste des entrées affichées ; aucune tant que la zone dit autre chose.
  let affichees = null;
  const agent = (id) => {
    if (!agents.has(id)) {
      const element = h('button', {
        type: 'button',
        class: 'agent',
        on: { click: () => surChoix(id) },
      });
      agents.set(id, element);
      liste.append(h('li', null, element));
    }
    return agents.get(id);
  };
  return {
    element: h(
      'div',
      { class: 'corps' },
      h('nav', { class: 'agents', 'aria-label': 'Journaux de la session' }, liste),
      h('div', { class: 'lecture' }, barre, zone),
    ),
    zone,
    // `termine` : la session est finie, seul le journal choisi se lit encore.
    lister(journaux, choisi, { termine = false } = {}) {
      for (const { id, nom, tache, fini } of journaux) {
        const element = agent(id);
        const lu = JSON.stringify([nom, tache, termine || fini]);
        // Refait seulement s'il change : un clic en cours ne perd pas sa cible.
        if (element.dataset.lu !== lu) {
          element.dataset.lu = lu;
          const etat =
            termine || fini
              ? pastille('Fini', { variante: 'fait' })
              : pastille('En cours', { variante: 'information' });
          element.replaceChildren(h('span', { class: 'rang' }, h('b', null, nom), etat));
          if (tache) element.append(h('span', { class: 'tache' }, tache));
        }
        if (id === choisi) element.setAttribute('aria-current', 'true');
        else element.removeAttribute('aria-current');
        element.disabled = termine && id !== choisi;
      }
    },
    // Change de journal. `lecture` : `{ existe, avant, entrees }` ; rien tant qu'elle est en route.
    ouvrir(nom, lecture) {
      titre.textContent = nom;
      zone.setAttribute('aria-label', `Journal : ${nom}`);
      suite.remove();
      affichees = null;
      if (!lecture) {
        zone.replaceChildren(attente('Lecture du journal…'));
      } else if (!lecture.existe) {
        const absent =
          "Pas encore de journal. Il s'affichera ici dès que la session commencera à écrire.";
        zone.replaceChildren(h('p', { class: 'doux' }, absent));
      } else {
        affichees = h('ol', null, lecture.entrees.map(entreeDeJournal));
        zone.replaceChildren(affichees);
        if (lecture.avant)
          affichees.before(h('p', { class: 'note' }, plusAnciennes(lecture.avant)));
      }
    },
    // Ajoute à la fin, et rend la première entrée ajoutée.
    ajouter(entrees) {
      if (!entrees.length) return;
      if (!affichees) {
        affichees = h('ol');
        zone.replaceChildren(affichees);
      }
      const nouvelles = entrees.map(entreeDeJournal);
      affichees.append(...nouvelles);
      return nouvelles[0];
    },
    // « Voir la suite (n) » ; rien à 0.
    suite(n) {
      if (!n) return suite.remove();
      suite.textContent = `Voir la suite (${nombre(n)})`;
      // Déjà là, il ne bouge pas : il garde le focus.
      if (!suite.isConnected) barre.append(suite);
    },
  };
}

// C-009. Fermeture : « Fermer », Échap, clic sur le voile ; le focus revient à l'origine.
export function panneau({
  titre,
  sousTitre,
  contenu = [],
  actions = [],
  pied = [],
  ample = false,
  guide = false,
  journal = false,
}) {
  const idTitre = identifiant('panneau');
  const erreur = zoneErreur();
  let origine = null;
  const element = h(
    'dialog',
    {
      class: ['panneau', ample && 'ample', guide && 'guide', journal && 'journal']
        .filter(Boolean)
        .join(' '),
      'aria-labelledby': idTitre,
    },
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
    // Un clic sur le voile vise le dialogue lui-même, à gauche de son bord. Un clic entre deux
    // toasts aussi : la pile n'est pas le voile.
    if (e.target !== element || e.offsetX >= 0) return;
    const pile = element.querySelector('.toasts')?.getBoundingClientRect();
    const surLaPile =
      pile &&
      e.clientX >= pile.left &&
      e.clientX <= pile.right &&
      e.clientY >= pile.top &&
      e.clientY <= pile.bottom;
    if (!surLaPile) element.close();
  });
  // Tab et Maj+Tab tournent dans le panneau : sinon le focus part vers le navigateur.
  element.addEventListener('keydown', (e) => {
    if (e.key !== 'Tab') return;
    const atteignables = [
      ...element.querySelectorAll(
        'a[href], button, input, select, textarea, summary, [tabindex="0"]',
      ),
    ].filter((x) => !x.disabled);
    const bords = [atteignables[0], atteignables.at(-1)];
    const [bord, autre] = e.shiftKey ? bords : bords.reverse();
    if (document.activeElement === bord) {
      e.preventDefault();
      autre.focus();
    }
  });
  // Échap passe par `close()` : fermé par le navigateur, la microtâche de `beforetoggle` passerait
  // avant le retour natif du focus.
  element.addEventListener('cancel', (e) => {
    if (e.target !== element) return;
    e.preventDefault();
    element.close();
  });
  // La fermeture déplace le focus : le toast qui l'avait est retenu avant.
  let garde = null;
  // Le focus tel que la fermeture le laisse : `close` n'arrive qu'à l'image suivante.
  let laisse = null;
  element.addEventListener('beforetoggle', (e) => {
    if (e.newState !== 'closed') return;
    garde = toastActif();
    queueMicrotask(() => {
      laisse = document.activeElement;
    });
  });
  element.addEventListener('close', () => {
    // L'événement arrive en différé : le panneau a pu être rouvert depuis.
    if (element.open) return;
    // Un focus donné ailleurs depuis la fermeture y reste.
    const actif = document.activeElement;
    const deplace = actif !== document.body && actif !== laisse;
    // La pile a pu passer entre-temps dans un autre panneau : elle y reste.
    if (element.querySelector('.toasts')) placerPile(document.body, deplace ? null : garde);
    element.remove();
    if (!deplace && !garde?.isConnected) rendreFocus(origine);
  });
  return {
    element,
    get origine() {
      return origine;
    },
    // `depuis` : le bouton d'origine, quand ce panneau en remplace un autre.
    ouvrir(depuis) {
      if (element.open) return;
      const actif = toastActif();
      // Un toast s'en va : l'origine est ce qui avait le focus avant la pile.
      origine = depuis ?? actif?.avantLaPile ?? document.activeElement;
      erreur.textContent = '';
      document.body.append(element);
      element.showModal();
      placerPile(element, actif);
    },
    fermer: () => element.close(),
    signaler(message) {
      erreur.textContent = message;
    },
  };
}
