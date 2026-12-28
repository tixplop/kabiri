// V-011 — le guide : un texte et quatre captures, inclus dans le programme. Rien n'est lu ni envoyé.
import { h, maquettes } from '../composants.js';
import { montrer } from './ticket.js';

// La capture `docs/captures/<fichier>.png`, avec son nom et son texte de remplacement.
const capture = (fichier, nom, alt) =>
  maquettes([{ nom, url: `/captures/${fichier}.png`, alt }], { capture: true });
const titre = (texte) => h('h2', null, texte);
const p = (...contenu) => h('p', null, ...contenu);
const gras = (texte) => h('b', null, texte);

const texte = () =>
  h(
    'div',
    { class: 'texte-md' },
    titre('1. Préparer un projet et le construire'),
    p("Ouvre « Atelier ». Écris ton idée en une phrase, puis clique sur « Commencer l'atelier »."),
    p(
      "Kabiri te pose des questions. La réponse conseillée est la première, mais rien n'est choisi d'avance. Tu peux aussi écrire ta propre réponse.",
    ),
    capture(
      'atelier',
      "une question de l'atelier",
      "Une question de l'atelier avec ses trois choix, à côté de la liste des sept phases",
    ),
    p(
      "Si ton produit a des écrans, l'atelier te les montre. « Approuver » les garde. « Ajuster » les fait refaire avec tes remarques.",
    ),
    p(
      "À la fin, clique sur « Construire ». Tu n'as plus rien à faire, sauf répondre si Kabiri te pose une question.",
    ),
    p(
      "Ton produit est déjà livré ? L'atelier prépare alors un changement. À la fin, « Créer le ticket » remplace « Construire ».",
    ),
    p(
      gras('Un projet qui a déjà du code.'),
      ' Lance Kabiri dans son dossier. Il faut un dépôt git avec au moins un commit. « Atelier » propose alors « Prendre en charge ce projet ? ». Commite tes fichiers, puis clique sur « Prendre en charge ».',
    ),
    p(
      "Kabiri lit le code, lance l'installation et les tests, puis note ce que le projet fait déjà. Il ne modifie pas tes fichiers. Si la prise en charge s'interrompt, « Atelier » dit pourquoi : clique sur « Reprendre la prise en charge ».",
    ),
    p(
      "À la fin, le ticket « Préparer le projet » t'attend dans « À trier ». Mets-le dans « Prêt » en premier : il prépare le projet pour les tickets suivants.",
    ),
    titre('2. Demander un changement avec un ticket'),
    p('Pour changer un produit déjà livré, tu as trois façons de commencer.'),
    p(
      gras('Discussion.'),
      " Pour une décision qui donne plusieurs tickets. L'agent te conseille, puis te propose les tickets. Tu les relis avant de les créer.",
    ),
    p(
      gras('Atelier.'),
      ' Pour une évolution à spécifier en détail. Kabiri te pose des questions, puis prépare un ticket complet.',
    ),
    p(gras('Nouveau ticket.'), ' Pour une demande simple, que tu peux décrire en quelques phrases.'),
    p(
      "La discussion marche aussi pendant qu'un ticket est en cours. Elle consomme alors le budget Claude en même temps que lui.",
    ),
    p(
      'Dans « Kanban », clique sur « Nouveau ticket » et décris ce que tu veux. Choisis où le mettre : « À trier » pour décider plus tard, ou « Prêt » pour le lancer. Puis clique sur « Créer le ticket ».',
    ),
    p(
      "Pour lancer un ticket resté dans « À trier », glisse-le dans « Prêt ». Tu peux aussi l'ouvrir et cliquer sur « Mettre dans Prêt ».",
    ),
    capture(
      'kanban',
      'les colonnes du kanban',
      "Les cinq colonnes du kanban : À trier, Prêt, En cours, Fait et Livré, avec un ticket en cours et sa barre d'avancement",
    ),
    p(
      'Kabiri traite « Prêt » de haut en bas, un ticket à la fois. Un ticket mis dans « Prêt » démarre seul. Pendant un atelier ou une construction, il attend.',
    ),
    p(
      'Un ticket fini passe dans « Fait ». Pour livrer une version, glisse le modèle « Livraison » dans « Prêt ».',
    ),
    titre('3. Répondre à une question ou à une autorisation'),
    p("Quand Kabiri a besoin de toi, un avis s'affiche en haut de la page. Clique sur « Répondre »."),
    p(
      gras('Une question.'),
      ' Choisis une réponse ou écris la tienne, puis clique sur « Envoyer la réponse ».',
    ),
    capture(
      'question',
      "la question d'un ticket",
      "La question d'un ticket, avec deux choix, une réponse libre et le bouton « Envoyer la réponse »",
    ),
    p(
      gras('Une autorisation.'),
      ' Lis ce que Kabiri veut faire, puis clique sur « Autoriser » ou « Refuser ». Tu peux dire pourquoi tu refuses.',
    ),
    p('Le travail reprend seul après ta réponse.'),
    titre('4. Reprendre après une pause'),
    p(
      "Quand un ticket n'aboutit pas, Kabiri se met en pause. L'avis « En pause » donne la cause, et le ticket revient dans « À trier ».",
    ),
    p(
      'Pour réessayer, ouvre le ticket, corrige la demande si besoin, puis clique sur « Mettre dans Prêt ». Pour passer aux tickets suivants, clique sur « Continuer ».',
    ),
    p(
      "Si la session s'est coupée, « Continuer » reprend le même ticket en premier. Pour une construction interrompue, clique sur « Reprendre la construction ».",
    ),
    titre('5. Suivre le travail'),
    p(
      gras('Revues.'),
      " Les rapports sur la qualité et la sécurité du code. Tu peux en demander un, puis créer des tickets pour corriger ce qu'il signale.",
    ),
    p(
      gras('Statistiques.'),
      ' Le coût et le temps de chaque demande. Clique sur une demande pour voir son détail.',
    ),
    capture(
      'statistiques',
      'les statistiques',
      'Les chiffres des statistiques et le graphique du coût par demande',
    ),
    p(
      gras('Versions.'),
      ' Le coût et le temps selon la version de la factory, la partie de Kabiri qui fait le travail, et selon les modèles de Claude.',
    ),
    p(
      gras('En cours.'),
      " Ce que Kabiri fait maintenant : les étapes, l'avancement, la durée et le coût.",
    ),
    p(
      gras('Durée des tests.'),
      ' Les tests qui ont ralenti et les plus lents. Coche ceux à améliorer, puis clique sur « Créer le ticket ».',
    ),
  );

export const ouvrirGuide = () =>
  montrer({ titre: 'Guide de Kabiri', contenu: texte(), ample: true, guide: true });
