// V-005 — question ou autorisation d'une session, dans un panneau ; celles de l'atelier sont dans
// son onglet (V-003), celles de la discussion au-dessus de sa saisie (V-016).
import { bouton, champ, h, question as blocQuestion } from '../composants.js';
import { agir } from '../donnees.js';
import { envoyer, montrer, nomTicket, ticketsDe } from './ticket.js';

export const DEMANDER = 'AskUserQuestion';
const ACTIVITES = {
  construction: 'Construction',
  evolution: 'Évolution',
  'prise-en-charge': 'Prise en charge',
};
// Les maquettes qu'une question cite par leur chemin.
export const IMAGES = /maquettes\/[\p{L}\p{N}_./-]+\.(?:png|jpe?g|webp)/gu;

// Le ticket d'une question, de son développement ou de son analyse.
export const ticketDe = ({ ticket, analyse }) => ticket ?? analyse;

export const questionsDe = (etat, t) =>
  (etat.kanban?.questions ?? []).filter((q) => ticketDe(q) === t.id);

// Ce que demande la session, en une ligne.
export const resume = ({ outil, entree }) =>
  outil === DEMANDER
    ? entree.questions.map((q) => q.question).join(' · ')
    : [outil, entree.description].filter(Boolean).join('\u00a0: ');

// Un bouton qui répond : désactivé tant que Kabiri est arrêté (voir `suivreQuestion`).
export function quandEnvoyable(etat, element) {
  element.dataset.envoi = '';
  element.disabled = etat.arrete;
  return element;
}

// `ticket` : celui de la question ; ses images se lisent là où il se développe.
function imagesDe({ question, options = [] }, ticket) {
  const textes = [question, ...options.flatMap((o) => [o.label, o.description, o.preview])];
  const chemins = textes.join(' ').match(IMAGES) ?? [];
  return [...new Set(chemins)].map((chemin) => {
    const parties = chemin.split('/');
    return {
      nom: parties.at(-1),
      url: `/donnees/${parties.map(encodeURIComponent).join('/')}${ticket ? `?ticket=${ticket}` : ''}`,
    };
  });
}

const reponseEcrite = ({ choix, libre }) => {
  const coches = choix.join(', ');
  return coches && libre ? `${coches}. Précisions\u00a0: ${libre}` : coches || libre;
};

function contenuQuestion(etat, demande, envoyeur, libelle, repondreAvec) {
  const { id, entree } = demande;
  const blocs = entree.questions.map((q) =>
    blocQuestion({
      sujet: q.header || 'Question',
      question: q.question,
      images: imagesDe(q, ticketDe(demande)),
      options: (q.options ?? []).map((o) => ({
        libelle: o.label,
        description: o.description,
        apercu: o.preview,
      })),
      multiple: q.multiSelect,
    }),
  );
  const repondre = envoyeur(() => {
    const reponses = blocs.map((b, i) => [entree.questions[i].question, reponseEcrite(b.reponse())]);
    return repondreAvec({ action: 'repondre', question: id, reponses: Object.fromEntries(reponses) });
  });
  const envoyerLaReponse = bouton(libelle, {
    principal: true,
    // Toutes vérifiées, de la dernière à la première : le focus va à la première incomplète.
    action: (e) =>
      [...blocs]
        .reverse()
        .map((b) => b.verifier())
        .every(Boolean) && repondre(e),
  });
  return {
    titre: 'Question',
    contenu: blocs.map((b) => b.element),
    actions: [quandEnvoyable(etat, envoyerLaReponse)],
  };
}

// Le détail exact de ce qui sera autorisé : la commande de Bash se lit telle quelle, et tout le
// reste de l'entrée suit, rien n'est tu.
function detail(outil, entree) {
  const json = (valeur) => h('pre', null, JSON.stringify(valeur, null, 2));
  if (outil !== 'Bash' || typeof entree.command !== 'string') return json(entree);
  // La description est déjà écrite au-dessus.
  const { command, description, ...reste } = entree;
  return [h('pre', null, command), Object.keys(reste).length ? json(reste) : null];
}

function contenuAutorisation(etat, { id, outil, entree }, envoyeur) {
  const raison = champ({ libelle: 'En cas de refus, pourquoi ?', exemple: 'Facultatif' });
  const dire = (texte, accord) =>
    quandEnvoyable(
      etat,
      bouton(texte, {
        principal: accord,
        action: envoyeur(() =>
          agir({ action: 'repondre', question: id, accord, message: raison.saisie.value }),
        ),
      }),
    );
  return {
    titre: outil === 'Bash' ? 'Autoriser cette commande ?' : `Autoriser ${outil} ?`,
    contenu: [
      entree.description ? h('p', null, entree.description) : null,
      detail(outil, entree),
      raison.element,
    ],
    actions: [dire('Autoriser', true), dire('Refuser', false)],
  };
}

function origine(etat, question) {
  const ticket = ticketDe(question);
  if (!ticket) return `${ACTIVITES[question.activite]} · ${etat.projet.nom}`;
  const t = ticketsDe(etat).find((x) => x.id === ticket);
  return [`Ticket #${ticket}`, t && nomTicket(t)].filter(Boolean).join(' · ');
}

// Le bouton d'une question montrée dans un onglet.
export const libelleDEnvoi = ({ outil, entree }) =>
  outil === DEMANDER && entree.questions.length > 1 ? 'Envoyer les réponses' : 'Envoyer la réponse';

// Le titre, le contenu et les boutons d'une question ou d'une autorisation ; `envoyeur` envoie la
// réponse d'un clic, `libelle` nomme le bouton d'une question, `repondreAvec` dit où part sa
// réponse.
export function contenuDe(
  etat,
  question,
  envoyeur = envoyer,
  libelle = 'Envoyer la réponse',
  repondreAvec = agir,
) {
  const contenu = question.outil === DEMANDER ? contenuQuestion : contenuAutorisation;
  return contenu(etat, question, envoyeur, libelle, repondreAvec);
}

export function ouvrirQuestion(etat, question) {
  // L'onglet Atelier montre les siennes en entier.
  if (question.activite === 'atelier') {
    location.hash = '#/atelier';
    return;
  }
  const p = montrer({ sousTitre: origine(etat, question), ample: true, ...contenuDe(etat, question) });
  p.element.dataset.question = question.id;
  suivreQuestion(etat);
}

// Après chaque lecture : le panneau ouvert suit l'arrêt de Kabiri et le sort de sa question.
export function suivreQuestion(etat) {
  const panneau = document.querySelector('dialog[open]');
  // Pendant un envoi, les boutons restent tels quels.
  if (!panneau || panneau.querySelector('[aria-busy]')) return;
  for (const b of panneau.querySelectorAll('[data-envoi]')) b.disabled = etat.arrete;
  const id = panneau.dataset.question;
  if (!id || etat.kanban?.questions?.some((q) => q.id === id)) return;
  // Traitée ailleurs, ou session finie : seul « Fermer » reste.
  delete panneau.dataset.question;
  const [tete, ...reste] = panneau.children;
  // La pile des toasts (C-021) reste.
  for (const element of reste) if (!element.matches('.toasts')) element.remove();
  panneau.append(h('p', { role: 'status' }, "Cette question n'attend plus de réponse."));
  tete.querySelector('button').focus();
}
