# Carte du code

Une ligne par fichier ou dossier de code : chemin — rôle — 3 points d'entrée au plus.
Une ligne par fonctionnalité : REQ → fichiers.

## Programme (Rust)
- src/main.rs — commande `kabiri` : contrôles, accord si le projet est inconnu, puis lancement pour le dossier courant, mise à jour par le script d'installation inclus, messages du terminal — main(), lancer(), mettre_a_jour()
- src/lib.rs — bibliothèque de Kabiri, dossier vide des tests unitaires — VERSION, dossier_de_test()
- src/cli.rs — arguments (`--port`, `--mode`, `--mot-de-passe`, `--update`, `--version`), numéros de port et modes d'autorisation — lire(), port()
- src/claude.rs — seul endroit qui lance `claude` : présent et connecté, sessions, leur consigne et leurs règles de refus, titres des tickets, lecture du budget (`/usage`), arrêt des processus, note de la session en cours (`.kabiri/session`) et arrêt au lancement de celle restée en vie — verifier(), arreter_la_session_restee(), Claude::session(), Claude::arreter()
- src/budget.rs — REQ-026 : budget restant de Claude Code, lu au lancement puis toutes les 5 minutes, limites tirées du texte (sans celle de Fable), état en mémoire pour la page ; durées réglables par les tests, partagées avec le serveur — Budget::suivre(), vue(), duree_reglee()
- src/traitement.rs — traitement automatique de « Prêt » : délai, attentes, confirmation d'une livraison, session, relance, pause, reprise, « Terminer », arrêt d'un ticket en cours, session du ticket mené (`session` de la vue) ; `/donnees/traitement.json` en erreur quand le kanban est illisible (REQ-015) — Traitement::traiter(), Etat::vue(), session_de(), arreter_le_ticket()
- src/activites.rs — une seule activité à la fois (ticket, atelier, construction, évolution, prise en charge) ; session menée jusqu'à sa fin ou son arrêt ; atelier : commencer, arrêter, reprendre, phase et coût (`factory/suivis/atelier.json`) ; construction et prise en charge : lancement, fin, interruption (REQ-040, REQ-041, REQ-042) — Activites::reserver(), commencer(), vue()
- src/activites.rs, construction — dépôt créé, session `build`, construction interrompue (`factory/suivis/construction`) — Activites::construire(), construction_interrompue()
- src/questions.rs — questions et autorisations des sessions, dans le kanban, et leurs réponses — poser(), repondre(), oublier()
- src/relais.rs — commande interne `kabiri mcp`, serveur MCP d'une session (`--permission-prompt-tool`) — executer()
- src/factory.rs — factory jointe recopiée dans le cache de l'utilisateur, à la version de Kabiri ; choix d'un dossier XDG de l'utilisateur — installer(), cache(), dossier_xdg()
- build.rs — inclut `factory/plugin/` dans le programme
- installer-kabiri.sh — installe la dernière version publiée sur GitHub (WSL, Linux x86_64) ; publié avec lui et inclus dedans (`--update`) — installer()
- .github/workflows/livraison.yml — à chaque envoi, tests (Rust minimal de `Cargo.toml`) et programme (musl, sans dépendance, Rust fixé dans le fichier) ; seul un tag `v…` publie une release, marquée « Latest » (REQ-027) — tester, construire, publier
- src/import.rs — projet simple-factory : import de `../project/` proposé, chiffres montrés, copie à part dans `.kabiri/` puis renommage, contenu déjà là mis de côté, chemins récrits — proposition(), possible(), importer()
- src/journal.rs — REQ-045 : journal d'un ticket en cours, lu des transcriptions de sa session et de ses sous-agents sans y toucher : liste, entrées, 200 dernières à l'ouverture, suite depuis une position — du_ticket()
- src/memoire.rs — module commun de `.kabiri/` : chemins, écriture atomique, effacement, droits, dossier en droits 700, verrou, notes d'un travail pas fini (construction, prise en charge) — Memoire
- src/connus.rs — REQ-028 : projets connus (`kabiri/projets` dans le dossier d'état), accord demandé dans `/dev/tty` avant d'ouvrir un `.kabiri/` inconnu, nettoyage à l'accord — Inscription::accueil(), preparer(), demander_accord()
- src/acces.rs — mot de passe du projet (`.kabiri/acces`, argon2 et jeton) : saisie, retrait, vérification ; essais comptés par adresse (256 retenues) et plafond commun (REQ-021) ; jeton de l'adresse sans mot de passe (`.kabiri/jeton`, REQ-020) et adresse du terminal — appliquer(), tirer_jeton(), adresse(), Acces, EssaisParAdresse
- src/projet.rs — type de dossier, emplacement de la mémoire simple-factory, port retenu (`.kabiri/port`) et instance unique (`.kabiri/instance`) ; refus du code sans dépôt à la racine ou sans commit (REQ-004) — verifier_dossier(), prendre_instance(), port_retenu()
- src/prise_en_charge.rs — prise en charge d'un projet existant : quand elle est proposée, faits de `prise_en_charge` dans `/donnees/atelier.json`, contrôles du départ et de la reprise, `.test-data/` exclu de git, vérifications de la fin et ticket « Préparer le projet » (REQ-036, REQ-039, REQ-040, REQ-041, REQ-042) — proposee(), vue(), preparer(), finir()
- src/tickets.rs — tickets (`kanban.json` et `kanban.js`) : contrôles, colonnes, verrou, prise, fait, bloqué, arrêté (tâches du plan abandonnées), demande d'une évolution validée, fichiers non commités ou suivis modifiés — modifier(), Kanban, prendre()
- src/suivi.rs — commande interne `kabiri suivi` : le suivi de la commande en cours, que `suivi.sh` relaie, racine retrouvée depuis un sous-dossier ; aussi appelé par les tickets, sans script ; commandes et étapes dans `etapes_de()` (REQ-030, REQ-031, REQ-036) — executer(), tenir(), dossier_de_claude()
- src/suivi/couts.rs — coûts du suivi : usage lu des transcriptions de Claude Code et de ses sous-agents (`.usage.tsv`, `.usage-offsets`), chiffré aux tarifs de `prix.tsv`, par commande, modèle, étape et tâche (REQ-030) ; aussi la recherche des transcriptions et leurs lignes complètes, pour le journal — transcriptions(), sous_agents(), lire_les_lignes()
- src/suivi/historique.rs — `historique.js` : range la commande finie ou remplacée (temps de travail, usage par agent, étapes, tâches, phases, commits, version livrée) (REQ-031) — ranger(), ranger_si_absente()
- src/suivi/reprise.rs — reprise de l'historique : au premier `début` sans `historique.js`, commandes passées retrouvées dans les transcriptions (tapées, skill, enchaînées), leurs étapes, tâches, commits, usage et version livrée (REQ-031) — importer()
- src/suivi/tests.rs — tests unitaires du suivi, de ses coûts, de l'historique et de la reprise : `tenir` sur un projet temporaire, sans script (REQ-030, REQ-031)
- src/rapports.rs — rapports de `.kabiri/reviews/` : lecture, constats bloquants, demande d'un constat, `revues.json` et `revues.js` — rapport(), publier()
- src/commandes.rs — commande interne `kabiri kanban` des scripts et des sessions, lancée à la racine du projet — executer()
- src/serveur/api.rs — `POST /api/kanban` : créer, modifier, déplacer, supprimer un ticket, tickets des constats, répondre à une question, lever une pause, « Terminer », arrêter un ticket en cours, « importer » ou « plus-tard », lancer ou reprendre la prise en charge ; `GET /donnees/journal.json`
- src/serveur/changements.rs — `GET /donnees/changements` : flux qui prévient les pages ouvertes, fermé quand le réglage d'accès change ; surveillance unique qui compare ce qu'elles liraient, au repos sans page (REQ-032) — Changements, Sources, routes()
- src/serveur/api.rs, atelier et construction — « commencer-atelier », « reprendre-atelier », « arreter-atelier », « construire » ; `GET /donnees/traitement.json` (pause et attente), `/donnees/atelier.json` et `/donnees/budget.json` — routes()
- src/serveur/mod.rs — serveur https : poste seul, ou réseau si un mot de passe est fixé ; choix du port libre, connexions lentes fermées, page d'attente, arrêt sur signal (REQ-021) — ouvrir(), servir(), demande_d_arret()
- src/serveur/page.rs — la page incluse dans le programme, la liste fixe des fichiers de `.kabiri/` qu'elle lit (`/donnees/…`) et les images des maquettes, en erreur pour un `kanban.json` qui n'est pas un kanban (REQ-015) ; sert aussi l'icône des notifications et les captures du guide, incluses dans le programme (`/captures/<nom>.png`) — routes(), statiques()
- src/serveur/connexion.rs — page de connexion (saisie, ou renvoi au terminal sans mot de passe), envoi du mot de passe (4096 octets au plus), échange du jeton de l'adresse, cookie (REQ-020) ; contrôle de toute requête (hôte, origine, connexion) et en-têtes de sécurité de toute réponse (REQ-021) ; fichiers servis sans connexion, dont l'icône (REQ-023) — proteger()
- src/serveur/tls.rs — certificat du projet (`certificat.pem`, `cle.pem`) et son empreinte SHA-256 — configuration()

## Page
- page/ — page web (HTML, CSS, JS sans étape de construction) ; ses tests `*.test.mjs` sont à côté
- page/styles/tokens.css — tokens du design system : thème sombre sur `:root`, clair sur `data-theme=jour` — tokens.test.mjs vérifie les contrastes
- page/styles/composants.css — styles des composants C-001 à C-022 (dont le pied de page, REQ-024, et le budget, REQ-026, et le journal, REQ-045) et des vues de simple-factory, repris des maquettes ; kanban ajusté à la fenêtre dès 801 px, chaque colonne défile seule (REQ-009)
- page/index.html, page/app.js — la page : thème posé avant l'affichage, en-tête, onglets, avis, vue de l'adresse ; un bloc redessiné garde focus et défilements (colonnes du kanban comprises) — dessiner()
- page/avis.js — tous les avis : questions, pause, attentes des tickets, construction ou prise en charge interrompue, kanban illisible ou attente que Kabiri ne peut pas lire (REQ-015, REQ-040, REQ-042), arrêt de Kabiri — lesAvis()
- page/notifications.js — ce qui est arrivé entre deux lectures (questions, colonnes des tickets, pause) : son, notification du navigateur ou, sans accord, toast, clic sur une annonce, fermeture quand une question n'attend plus, accord au premier bouton (REQ-010, REQ-033) — aAnnoncer(), notifier(), demanderAccord()
- page/son.js — REQ-033 : le son des annonces, deux notes en Web Audio, abandonné s'il est bloqué — jouer()
- page/toasts.js — C-021 : pile `.toasts`, trois toasts de 8 s (arrêt au survol, au focus, page masquée), focus rendu (REQ-010) — toast()
- page/notification.png — icône des notifications du navigateur, servie par src/serveur/page.rs (REQ-010)
- page/donnees.js — lecture de `/donnees/…` à chaque changement annoncé par `/donnees/changements`, dessin chaque seconde, flux rouvert, arrêt de Kabiri, envoi des actions et ticket qu'elles visent (REQ-010, REQ-011, REQ-032), refus de `traitement.json` gardé à part (REQ-015) — suivre(), agir(), viseIci()
- page/commandes.js — commandes passées lues de `historique.js` : prix, version qui les a livrées, médiane, noms des agents — lireCommandes(), demandesFaites(), grouper()
- page/format.js — dates, heures, durées, montants de toutes les vues — duree(), dureeActive(), montant()
- page/vues/kanban.js — V-004 : « Nouveau ticket », chiffres, cinq colonnes, glisser-déposer (son échec oublié sous l'avis REQ-015) — vueKanban(), outilsKanban()
- page/vues/guide.js — V-011 : le guide utilisateur (REQ-034), texte fixe (dont la prise en charge d'un projet existant, à la fin de la partie 1) et quatre captures, ouvert par le bouton « ? » de l'en-tête — ouvrirGuide()
- page/vues/ticket.js — V-010 : panneaux d'un ticket (créer, modifier, déplacer, supprimer, en cours et son arrêt), constat, bilan, version — ouvrirTicket(), ouvrirNouveau(), ouvrirConstat()
- page/vues/import.js — V-002 : import d'un projet simple-factory, ses chiffres, la copie, « Pas maintenant » — vueImport()
- page/vues/question.js — V-005 : panneau d'une question (maquettes citées comprises) ou d'une autorisation, et sa réponse ; celles de l'atelier vont dans son onglet — ouvrirQuestion(), contenuDe(), suivreQuestion()
- page/vues/atelier.js — V-003 : spécifications trouvées, « Construire », idée, phases et coût, questions et écrans, atelier arrêté, spec validée et sa lecture, évolution validée et son ticket ; à leur place, la carte de la prise en charge — vueAtelier()
- page/vues/prise-en-charge.js — V-003 : carte d'un projet existant, proposée, en cours ou interrompue, bouton inactif avec ses fichiers, refus (REQ-039, REQ-040, REQ-041, REQ-042) — laPriseEnCharge()
- page/vues/en-cours.js — V-006 : étapes, informations, tâches, messages, coûts — vueEnCours()
- page/vues/tests.js — V-012 : durée des tests (REQ-035), dernière suite verte, tests en hausse et les plus lents, cases à cocher et « Créer le ticket » pour les alléger ; tableau stylé sous `#direct` — vueTests(), section()
- page/vues/revues.js — V-007 : liste et lecture des rapports, constats et leurs tickets — vueRevues(), compte()
- page/vues/statistiques.js — V-008 : filtres, chiffres, graphiques, demandes, détail d'une demande ou d'une tâche (`#/d/…`) — vueStatistiques(), vueDetail()
- page/vues/versions.js — V-009 : coût et temps par tâche, par version de la factory et modèles — vueVersions()
- page/connexion.html, page/connexion.js — V-001 : saisie du mot de passe, essais restants et attente ; sans mot de passe, le même gabarit renvoie à l'adresse du terminal (REQ-020) ; inclus dans le programme
- page/logo.svg — REQ-023 : icône de l'onglet (C-018), couleurs fixes, servie sans connexion par src/serveur/connexion.rs
- page/composants.js — composants du design system (dont tableau, graphique, texte de rapport, journal d'un panneau, REQ-045), en nœuds DOM sans HTML interprété ; logo, « Kabiri » et nom du projet de l'en-tête et de la connexion (REQ-023) — h(), bouton(), marque(), panneau(), journal()
  - panneau (C-009) : il porte la pile des toasts tant qu'il est ouvert et rend le focus sans défiler (REQ-010) — panneau(), placerPile(), rendreFocus()
  - guide (REQ-034) : bouton d'aide de l'en-tête (`surAide`), variante `guide` du panneau, variante `capture` des images — entete(), maquettes()

## Factory jointe
- factory/plugin/ — copie du plugin simple-factory 0.38.0, hors du lint : agents et skills adaptés à Kabiri (adopt, build, ideate, improve, release, review, security) ; scripts bash : mémoire dans `.kabiri/`, code à la racine ; suivi.sh et kanban.sh relaient vers `kabiri suivi` et `kabiri kanban` — scripts/lib.sh, scripts/suivi.sh
- factory/plugin/scripts/adopt.sh — prise en charge d'un projet existant (REQ-036, REQ-037, REQ-038) : `etat` (arrêts au départ, première étape non finie), `tests` (installation puis suite une fois, exclusions), `version` et `tag` (version de départ), `verifier` (après verifier-plan.sh), `clore` ; faits dans `.kabiri/factory/prise-en-charge.tsv`
- factory/tests/ — tests des scripts : blocs de run.sh, un test Rust par bloc dans scripts.rs (cible `scripts_factory`), qui teste aussi le relais suivi.sh et le texte des consignes ; run.sh impose le Kabiri compilé (`KABIRI_TESTE`), jamais le `KABIRI_PROGRAMME` reçu
- factory/schemas/ — schémas JSON des fichiers de suivi

## Tests et outils
- tests/ — tests d'intégration Rust — version.rs, lancement.rs, controles.rs, acces.rs, connexion.rs, tickets.rs, rapports.rs, import.rs, sessions.rs, traitement.rs, attente.rs, maquettes.rs, atelier.rs, construction.rs, evolution.rs, changements.rs, installation.rs, budget.rs, accord.rs, prise_en_charge.rs, journal.rs
- tests/suivi.rs — `kabiri suivi` avec un vrai processus : variables d'environnement, sous-dossier, sans programme `git`, projet ouvert par un lien (`$PWD`) (REQ-030, REQ-031)
- tests/faux-claude/claude — faux Claude Code, mis en tête du PATH par les tests ; joue aussi une session, un titre et la lecture du budget
- tests/commun/mod.rs — lancement de Kabiri dans un projet temporaire sous `.test-data/` — Projet (inscrit d'avance dans sa liste des projets connus ; lancer_installe(), oublier()), Kabiri (abandonné, il attend que son port soit libre), Terminal (pseudo-terminal), Connexion (https gardée ouverte, ou flux des changements), Reponse, fixer(), connecter(), changer_le_reseau()
  - navigateur retenu (REQ-020) : requete_retenue(), jeton(), adresse_a_jeton() ; aides des tickets : page(), kanban(), ticket(), reussie(), refusee()
  - atelier et produit : atelier(), refus() ; produit livré : livrer(), version() ; factory_attendue() ; Appel : ce qu'a noté le faux claude
  - aides de la page et des sessions : acces(), convient(), donnees(), attente(), ecrire(), suivi_sh(), suivi(), depenser(), vit() ; Relais : `kabiri mcp` interrogé comme par Claude Code
- e2e/ — tests Playwright ; e2e/reference/projet.html est la page de simple-factory, pour comparaison
- e2e/aides.js — aides des tests Playwright
  - Kabiri : lancement avec ou sans mot de passe, ouverture de l'adresse à jeton (connecter()), arrêt (le projet n'est effacé qu'une fois Kabiri fini), relance, écriture dans `.kabiri/`, relecture provoquée, changement du mot de passe — lancerKabiri()
  - page : bouton par son nom, boutons d'un panneau sans ses toasts, contrôles du logo avec les noms et du pied de page — bouton(), boutonsDe(), verifierLogo(), verifierPied()
- e2e/galerie.html — page réservée aux tests : des exemplaires de C-001 à C-009, C-012, C-017, C-021 et C-022 (journal, REQ-045), variantes du guide comprises (REQ-034) ; essayée par composants.spec.js
- playwright.config.mjs — réglages Playwright (Chromium complet, 60 s par test)
- .config/nextest.toml — limites de temps, rapport JUnit des tests Rust, tests `serie_` lancés seuls
- README.md — logo (page/logo.svg), aperçu en trois captures, installation, prérequis, premier lancement, projet qui a déjà du code (REQ-022), import, téléphone et WSL, limites connues
- docs/captures/ — captures de la page faites une fois sur un projet d'exemple, à refaire sur demande : atelier, kanban et statistiques (README et guide), question (guide seul) ; incluses dans le programme
- outils/installer.sh — installe nextest, les paquets npm, Chromium et les crates
- outils/test-page.mjs — lance les tests de la page

## Fonctionnalités
- REQ-001 démarrer dans un projet → src/main.rs, src/memoire.rs, src/projet.rs, src/serveur/, src/claude.rs, tests/lancement.rs, tests/sessions.rs, tests/traitement.rs, tests/atelier.rs, tests/construction.rs
- REQ-002 choisir et retenir le port → src/main.rs, src/cli.rs, src/projet.rs, src/serveur/mod.rs, tests/lancement.rs
- REQ-020 accès réseau selon le mot de passe → src/acces.rs, src/cli.rs, src/main.rs, src/serveur/mod.rs, src/serveur/connexion.rs, page/connexion.html, page/connexion.js, tests/acces.rs, tests/connexion.rs, e2e/connexion.spec.js
- REQ-021 connexion d'un appareil → src/acces.rs, src/serveur/mod.rs, src/serveur/connexion.rs, page/connexion.js, tests/connexion.rs, e2e/connexion.spec.js
- REQ-006 factory adaptée à `.kabiri/` → factory/plugin/scripts/, src/claude.rs, factory/tests/, tests/sessions.rs, tests/traitement.rs
- REQ-013, REQ-014 traiter « Prêt », échec, pause et reprise → src/traitement.rs, src/tickets.rs, src/serveur/api.rs, src/activites.rs, tests/traitement.rs, page/avis.js, page/vues/ticket.js, page/notifications.js, e2e/avis.spec.js
- REQ-015 tickets en attente, raison affichée → src/traitement.rs, src/tickets.rs, src/serveur/api.rs, src/serveur/page.rs, page/avis.js, page/donnees.js, page/vues/kanban.js, tests/attente.rs, tests/atelier.rs, e2e/avis.spec.js, e2e/kanban.spec.js
- REQ-015, REQ-016, REQ-017 atelier : un seul à la fois, commencer, arrêter, reprendre → src/activites.rs, src/claude.rs, src/traitement.rs, src/serveur/api.rs, factory/plugin/skills/ideate/, tests/atelier.rs, page/vues/atelier.js, e2e/atelier.spec.js
- REQ-012 gérer les tickets → src/tickets.rs, src/commandes.rs, src/serveur/api.rs, src/rapports.rs, src/claude.rs, tests/tickets.rs, tests/rapports.rs, tests/sessions.rs, page/vues/kanban.js, page/vues/ticket.js
- REQ-003 vérifier Claude Code au lancement → src/claude.rs, src/main.rs, tests/controles.rs
- REQ-004 reconnaître le type de dossier → src/projet.rs, src/main.rs, src/tickets.rs, tests/controles.rs
- REQ-005 mode d'autorisation des sessions → src/cli.rs, src/main.rs, src/claude.rs, tests/controles.rs, tests/sessions.rs
- REQ-008 importer un projet simple-factory → src/import.rs, src/projet.rs, src/traitement.rs, src/serveur/api.rs, src/serveur/page.rs, page/vues/import.js, page/app.js, tests/import.rs, e2e/import.spec.js
- REQ-007 questions et autorisations des sessions → src/questions.rs, src/relais.rs, src/claude.rs, src/serveur/api.rs, tests/sessions.rs
- REQ-007 sur la page → page/vues/question.js, page/avis.js, src/serveur/page.rs, tests/maquettes.rs, e2e/question.spec.js
- REQ-009 les cinq vues et les onglets → page/app.js, page/vues/, page/donnees.js, page/commandes.js, page/format.js, page/composants.js, page/styles/composants.css, src/serveur/page.rs, src/rapports.rs, e2e/page.spec.js, e2e/kanban.spec.js, e2e/vues.spec.js
- REQ-035 écran de la durée des tests → page/vues/tests.js, page/vues/ticket.js, page/app.js, page/composants.js, page/styles/composants.css, src/serveur/page.rs, e2e/tests.spec.js
- REQ-018 atelier d'évolution et son ticket → src/activites.rs, src/tickets.rs, src/serveur/api.rs, page/vues/atelier.js, tests/evolution.rs, e2e/evolution.spec.js
- REQ-019 construire depuis la page, reprendre → src/activites.rs, src/tickets.rs, src/traitement.rs, src/serveur/api.rs, page/vues/atelier.js, page/avis.js, tests/construction.rs, e2e/construction.spec.js
- REQ-010 notifications du navigateur, toasts sans accord → page/notifications.js, page/app.js, page/donnees.js, page/notification.png, page/avis.js, page/toasts.js, page/composants.js, page/vues/ticket.js, page/vues/question.js, src/serveur/page.rs, page/notifications.test.mjs, e2e/notifications.spec.js, e2e/composants.spec.js
- REQ-011 page ouverte, Kabiri arrêté → page/donnees.js, page/app.js, page/vues/question.js, e2e/page.spec.js, e2e/question.spec.js
- REQ-022 installer et utiliser → README.md, docs/captures/, page/logo.svg, installer-kabiri.sh, .github/workflows/livraison.yml, build.rs, src/factory.rs, tests/installation.rs
- REQ-024 version de Kabiri en pied de page → page/index.html, src/serveur/page.rs, page/styles/composants.css, tests/version.rs, e2e/aides.js, e2e/page.spec.js, e2e/import.spec.js, e2e/kanban.spec.js, e2e/connexion.spec.js
- REQ-025 mise à jour par `kabiri --update` → src/cli.rs, src/main.rs, installer-kabiri.sh, README.md, tests/installation.rs, tests/version.rs
- REQ-026 budget restant de Claude Code → src/budget.rs, src/claude.rs, src/serveur/api.rs, src/serveur/mod.rs, page/composants.js, page/styles/composants.css, page/donnees.js, page/app.js, tests/budget.rs, tests/connexion.rs, e2e/budget.spec.js, e2e/connexion.spec.js, e2e/import.spec.js
- REQ-027 une release GitHub par version → .github/workflows/livraison.yml, README.md, installer-kabiri.sh, tests/installation.rs
- REQ-029 empreinte du certificat au démarrage → src/serveur/tls.rs, src/main.rs, README.md, tests/acces.rs, tests/installation.rs
- REQ-030 suivi des commandes tenu par Kabiri → src/suivi.rs, src/suivi/couts.rs, src/suivi/tests.rs, src/cli.rs, src/main.rs, src/tickets.rs, factory/plugin/scripts/suivi.sh, factory/tests/, tests/suivi.rs, tests/tickets.rs
- REQ-031 historique des commandes tenu par Kabiri → src/suivi/historique.rs, src/suivi/reprise.rs, src/suivi.rs, src/tickets.rs, factory/tests/, src/suivi/tests.rs, tests/suivi.rs
- REQ-032 mises à jour poussées vers la page → src/serveur/changements.rs, src/serveur/mod.rs, src/serveur/connexion.rs, src/serveur/page.rs, page/donnees.js, tests/changements.rs, e2e/page.spec.js, e2e/connexion.spec.js
- REQ-033 son des annonces → page/son.js, page/notifications.js, src/serveur/page.rs, e2e/notifications.spec.js
- REQ-034 guide utilisateur → page/vues/guide.js, page/app.js, page/composants.js, page/styles/composants.css, src/serveur/page.rs, docs/captures/, e2e/guide.spec.js, e2e/composants.spec.js, e2e/galerie.html
- REQ-039, REQ-040, REQ-041, REQ-042 prise en charge : proposition, lancement, fin, interruption, reprise, attente des tickets → src/prise_en_charge.rs, src/activites.rs, src/traitement.rs, src/serveur/api.rs, src/claude.rs, tests/prise_en_charge.rs, page/vues/prise-en-charge.js, page/avis.js, page/vues/question.js, page/notifications.test.mjs, e2e/prise-en-charge.spec.js
- REQ-043 premières évolutions d'un projet pris en charge (tests réparés d'abord, échecs anciens, « RIEN À FAIRE ») → factory/plugin/agents/architect.md, factory/plugin/skills/improve/SKILL.md, factory/plugin/scripts/archiver-plan.sh, factory/plugin/scripts/suite.sh, factory/plugin/scripts/lib.sh, factory/tests/run.sh, factory/tests/scripts.rs
- REQ-044 interface en place d'un projet pris en charge (relevée avant la première évolution, sans rien redessiner) → factory/plugin/agents/ux-designer.md, factory/plugin/agents/architect.md, factory/tests/scripts.rs
- REQ-045 journal d'un ticket en cours (lecture, route, composant) → src/journal.rs, src/traitement.rs, src/serveur/api.rs, src/suivi.rs, src/suivi/couts.rs, tests/journal.rs, page/composants.js, e2e/composants.spec.js
- REQ-036 projet existant décrit dans la mémoire (commande `adopt` et contrôles) → factory/plugin/skills/adopt/SKILL.md, factory/plugin/agents/architect.md, factory/plugin/scripts/adopt.sh, factory/tests/run.sh, factory/tests/scripts.rs
- REQ-037 prise en charge sans rien changer au dépôt, et reprise → factory/plugin/scripts/adopt.sh, factory/tests/run.sh
- REQ-038 version de départ d'un projet pris en charge → factory/plugin/scripts/adopt.sh, factory/plugin/skills/adopt/SKILL.md, factory/tests/run.sh, factory/tests/scripts.rs
