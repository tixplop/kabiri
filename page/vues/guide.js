// V-011 — le guide : un texte et quatre captures, inclus dans le programme. Rien n'est lu ni envoyé.
import { h, maquettes } from '../composants.js';
import { montrer } from './ticket.js';

// La capture `docs/captures/<fichier>.png`, avec son nom et son texte de remplacement.
const capture = (fichier, nom, alt) =>
  maquettes([{ nom, url: `/captures/${fichier}.png`, alt }], { capture: true });
const titre = (texte) => h('h2', null, texte);
const p = (...contenu) => h('p', null, ...contenu);
const gras = (texte) => h('b', null, texte);
const code = (texte) => h('code', null, texte);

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
      gras('Les MCP.'),
      " Ce sont des outils ajoutés à Claude Code. « Configuration » en donne la liste. Au départ, tous sont actifs dans les sessions : décoche « Actif dans les sessions » pour ceux dont ton projet n'a pas besoin. Coche « Utilisable par les agents » pour ceux que les agents de Kabiri peuvent utiliser aussi. Coche « Utilisable en discussion » pour ceux que l'agent de la discussion peut utiliser : il s'en sert sans te demander, même pour modifier ou envoyer des données.",
    ),
    p(
      "Ton choix vaut à partir de la prochaine session, c'est-à-dire du prochain travail que Kabiri lance. Une session en cours garde ses MCP. Pour la discussion, ton choix vaut dès le message suivant.",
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
      gras('Se servir de la discussion.'),
      " Ouvre « Discussion », écris ton message, puis clique sur « Envoyer ». La réponse s'affiche au-dessus. L'agent lit le projet et cherche sur le net, mais il ne modifie rien, sauf avec un MCP que tu as coché « Utilisable en discussion ».",
    ),
    p(
      "Quand l'idée est mûre, demande-lui des tickets. Ouvre chaque ticket pour le relire. Tu peux changer son titre et son texte, le déplacer avec « Monter » et « Descendre », ou l'enlever avec « Retirer ». Puis crée-les avec le bouton du bas, par exemple « Créer les 3 tickets ». Ils vont dans « Prêt », donc ils démarrent seuls.",
    ),
    p(
      gras('Retrouver une discussion.'),
      " Dans « Discussion », la liste « Historique » garde toutes tes discussions, la plus récente en haut. Sur un petit écran, elle s'ouvre avec le bouton « Historique ». Clique sur une discussion pour la relire. Pour la continuer, écris un message : l'agent se souvient de ce que vous avez dit.",
    ),
    p(
      "L'agent ne répond qu'à un message à la fois. Pendant ce temps, tu peux relire les autres discussions ou préparer un message, puis l'envoyer après sa réponse.",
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
      "Les six colonnes du kanban : À trier, Prêt, Analyse, Développement, Fait et Livré, avec un ticket en cours et sa barre d'avancement",
    ),
    p(
      'Kabiri traite « Prêt » de haut en bas. Un ticket mis dans « Prêt » démarre seul. Pendant un atelier ou une construction, il attend.',
    ),
    p(
      gras('Analyse.'),
      " Pendant un développement, Kabiri analyse les demandes suivantes, une à une. Si rien n'est en développement et qu'aucune analyse n'attend, la demande démarre sans analyse. Une session lit le code et prépare le travail, sans rien modifier. Elle peut te poser des questions. Les livraisons, les revues et les audits ne sont pas analysés.",
    ),
    p(
      "Pour suivre une analyse, ouvre l'onglet « Analyse » : il montre le travail en cours. Une fois l'analyse terminée, clique sur le ticket, puis sur « Lire l'analyse ». « Arrêter et remettre à trier » arrête l'analyse sans mettre Kabiri en pause.",
    ),
    p(
      "L'analyse dit aussi de quelles demandes le ticket dépend. Tant qu'elles ne sont pas dans « Fait », sa carte écrit « Attend #41 », et les demandes qui n'attendent rien passent devant. Pour corriger la liste, ouvre le ticket, coche ou décoche des demandes sous « Dépend de », puis clique sur « Enregistrer ».",
    ),
    p(
      "Une analyse échouée ne bloque rien : le ticket est développé sans elle, après toutes les demandes qui le précédaient. L'analyse consomme le budget Claude en même temps que le développement.",
    ),
    p(
      "Si l'analyse montre qu'il n'y a rien à développer, Kabiri te le demande. Réponds « Rien à développer » : le ticket passe dans « Fait » sans développement. Ouvre-le pour lire l'analyse et ce qu'il te reste à faire.",
    ),
    p(
      gras('Voie directe.'),
      " Pour un ticket simple, Kabiri choisit seul une voie plus courte. Un seul agent fait tout le travail, puis un autre le relit. Tu n'as pas de maquette à approuver.",
    ),
    p(
      'Pour demander le cycle complet, écris ',
      code('cycle complet'),
      " dans le ticket. Tu peux alors approuver les changements d'écran avant qu'ils soient faits.",
    ),
    p(
      gras('Copie de travail.'),
      " Kabiri développe chaque demande dans une copie de ton projet, à part. Ton projet ne change qu'une fois la demande finie. Sans dépôt git, Kabiri travaille directement dans ton projet.",
    ),
    p(
      'Les fichiers ignorés par git, comme ',
      code('.env'),
      ", ne sont pas dans la copie. Si les tests en ont besoin, écris leurs noms dans un fichier ",
      code('.worktreeinclude'),
      ', à la racine du projet. Kabiri les copie quand il commence un ticket neuf.',
    ),
    p(
      gras('Fusion.'),
      " Si ton projet a reçu un commit pendant le travail, Kabiri réunit les deux et relance tous les tests, avant de toucher à ton projet. Si deux demandes se contredisent, il te pose la question. Ensuite, le ticket dit s'il y a eu un conflit, et où.",
    ),
    p(
      gras('Deux demandes en même temps.'),
      " Kabiri développe ensemble deux demandes qui ne dépendent pas l'une de l'autre. Une demande qui en attend une autre ne démarre qu'après elle. Si tu arrêtes l'une, ou si elle échoue, l'autre continue.",
    ),
    p(
      "Les tests des deux passent l'un après l'autre. Deux développements consomment le budget Claude plus vite. Pour revenir à un seul, ouvre « Configuration ». Sous « Développements en même temps », choisis « 1 développement ».",
    ),
    p(
      'Un ticket fini passe dans « Fait ». Pour livrer une version, glisse le modèle « Livraison » dans « Prêt ».',
    ),
    p(
      gras('Modèles de tickets.'),
      ' Pour une demande que tu fais souvent, ouvre « Configuration » et clique sur « Nouveau modèle ». Dans « Demande », écris un paramètre à chaque endroit qui change, sous la forme ',
      // biome-ignore lint/suspicious/noTemplateCurlyInString: texte affiché tel quel (AC-034-33).
      code('${nom}'),
      '. Par exemple : ',
      // biome-ignore lint/suspicious/noTemplateCurlyInString: texte affiché tel quel (AC-034-33).
      code('Traduis les recettes en ${langue}'),
      '. Choisis le type de chaque paramètre, puis clique sur « Enregistrer le modèle ».',
    ),
    p(
      'Ensuite, dans « Nouveau ticket », choisis-le dans la liste « Modèle ». Remplis ses champs, puis clique sur « Créer le ticket ».',
    ),
    titre('3. Répondre à une question ou à une autorisation'),
    p("Quand Kabiri a besoin de toi, un avis s'affiche en haut de la page. Clique sur « Répondre »."),
    p(
      gras('Être prévenu.'),
      " Kabiri annonce les questions, les tickets qui changent de colonne et les pauses. C'est une notification si ton navigateur l'autorise, sinon un message dans la page. Garde une page de Kabiri ouverte, même en arrière-plan : sans elle, rien ne s'annonce.",
    ),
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
    p(
      gras('Suivre les recommandations.'),
      ' Dans « Configuration », coche « Accepter automatiquement les recommandations ». Kabiri choisit alors pour toi la réponse marquée « (Recommandé) », sans te montrer la question. Cela vaut aussi pour les choix techniques et les maquettes.',
    ),
    p(
      "Il te pose toujours les demandes d'autorisation, les questions sans recommandation claire, celles de la discussion et celle d'une analyse qui propose « Rien à développer ».",
    ),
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
    p(
      gras("Limite d'usage atteinte."),
      " Quand tu atteins une limite de ton abonnement Claude, Kabiri se met en pause. Si l'avis donne une heure, le ticket reprend seul à ce moment-là : laisse Kabiri tourner, tu peux fermer la page. « Continuer » essaie tout de suite. Un ticket mis dans « Prêt » attend son tour.",
    ),
    p(
      "Un atelier, une construction ou une prise en charge ne reprend pas seul : il faut un clic, même après l'heure affichée.",
    ),
    p(
      gras('Session bloquée.'),
      " Si une session n'avance plus, Kabiri l'arrête, puis la relance une fois tout seul. Si elle se bloque encore, il se met en pause. « Continuer » reprend alors le ticket en premier.",
    ),
    p(
      "Une question qui attend ta réponse n'est jamais un blocage. Une analyse bloquée est arrêtée sans relance : le ticket est développé sans elle.",
    ),
    p(
      gras('Arrêter un ticket en cours.'),
      " Ouvre-le dans « Kanban », clique sur « Arrêter et remettre à trier », puis confirme. Kabiri se met en pause et le ticket revient dans « À trier ». Une demande garde son travail, et rien n'arrive dans ton projet.",
    ),
    p(
      gras('Reprendre ou repartir de zéro.'),
      ' Une demande arrêtée ou bloquée garde son travail. Ouvre-la, puis clique sur « Mettre dans Prêt » : elle reprend là où elle en était. « Repartir de zéro » efface ce travail et la refait depuis le projet à jour.',
    ),
    p(
      gras('Fini, pas encore dans le projet.'),
      ' Ouvre le ticket : il dit ce qui bloque et quoi faire. Si des fichiers ne sont pas commités, commite-les, ou mets-les de côté avec ',
      code('git stash -u'),
      ' et reprends-les plus tard avec ',
      code('git stash pop'),
      '. Si des tests échouent encore après la fusion, Kabiri peut réessayer. Dans les deux cas, clique ensuite sur « Mettre dans Prêt ».',
    ),
    titre('5. Suivre le travail'),
    p(
      gras('Budget Claude restant.'),
      ' En haut de chaque onglet, ce qui te reste pour chaque limite de ton abonnement Claude, comme la session ou la semaine. La jauge se vide avec le budget et devient rouge sous 20 %.',
    ),
    p(
      gras('Coûts et tokens.'),
      " Les coûts sont des estimations, en euros. À côté, la page montre le total des tokens. Avec un abonnement, rien n'est facturé à l'appel. Pour changer le taux qui convertit les dollars en euros, ouvre « Configuration », puis va à « Taux de l'euro ».",
    ),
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
      gras('Analyse.'),
      ' Ce que Kabiri prépare maintenant : le ticket analysé, depuis combien de temps, et le journal de sa session. En dessous, les tickets déjà analysés, qui attendent leur tour.',
    ),
    p(
      gras('Développement.'),
      " Ce que Kabiri fait maintenant : les étapes, l'avancement, la durée et le coût. Si deux tickets avancent en même temps, clique en haut sur celui que tu veux suivre.",
    ),
    p(
      gras("Le journal d'un ticket."),
      ' Dans « Kanban », ouvre le ticket en cours, puis clique sur « Lire le journal ». Tu y vois ce que font la session et ses agents, sans les déranger. Il se lit seulement pendant que la session tourne.',
    ),
    p(
      gras('Durée des tests.'),
      ' Les tests qui ont ralenti et les plus lents. Coche ceux à améliorer, puis clique sur « Créer le ticket ».',
    ),
  );

export const ouvrirGuide = () =>
  montrer({ titre: 'Guide de Kabiri', contenu: texte(), ample: true, guide: true });
