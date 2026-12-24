# Carte du code

Une ligne par fichier ou dossier de code : chemin — rôle — 3 points d'entrée au plus.
Une ligne par fonctionnalité : REQ → fichiers.

## Programme (Rust)
- src/main.rs — commande `kabiri` : lancement pour le dossier courant, messages du terminal — main(), lancer()
- src/lib.rs — bibliothèque de Kabiri — VERSION
- src/cli.rs — arguments (`--port`, `--version`) et numéros de port — lire(), port()
- src/memoire.rs — module commun de `.kabiri/` : chemins, écriture atomique, droits, verrou — Memoire
- src/projet.rs — port retenu (`.kabiri/port`) et instance unique (`.kabiri/instance`) — prendre_instance(), port_retenu()
- src/serveur/mod.rs — serveur https du poste seul (127.0.0.1 et ::1), choix du port libre, page d'attente — ouvrir(), servir()
- src/serveur/tls.rs — certificat du projet (`certificat.pem`, `cle.pem`) — configuration()

## Page
- page/ — page web (HTML, CSS, JS sans étape de construction) ; ses tests `*.test.mjs` sont à côté
- page/styles/tokens.css — tokens du design system : thème sombre sur `:root`, clair sur `data-theme=jour` — tokens.test.mjs vérifie les contrastes
- page/styles/composants.css — styles des composants C-001 à C-017 et des vues de simple-factory, repris des maquettes
- page/composants.js — composants du design system, en nœuds DOM sans HTML interprété — h(), bouton(), champ()

## Factory jointe
- factory/plugin/ — copie du plugin simple-factory 0.38.0, hors du lint : agents et skills adaptés à Kabiri (build, ideate, improve, release, review, security) ; scripts bash : mémoire dans `.kabiri/`, code à la racine — scripts/lib.sh
- factory/tests/ — tests des scripts : blocs de run.sh, un test Rust par bloc dans scripts.rs (cible `scripts_factory`) ; les blocs Node sont hors de la suite
- factory/schemas/ — schémas JSON des fichiers de suivi

## Tests et outils
- tests/ — tests d'intégration Rust — version.rs, lancement.rs
- tests/commun/mod.rs — lancement de Kabiri dans un projet temporaire sous `.test-data/` — Projet, Kabiri, ports_libres()
- e2e/ — tests Playwright ; e2e/reference/projet.html est la page de simple-factory, pour comparaison
- e2e/galerie.html — page réservée aux tests : des exemplaires de C-001 à C-009, C-012 et C-017 ; essayée par composants.spec.js
- playwright.config.mjs — réglages Playwright (Chromium complet, 60 s par test)
- .config/nextest.toml — limites de temps, rapport JUnit des tests Rust, tests `serie_` lancés seuls
- outils/installer.sh — installe nextest, les paquets npm, Chromium et les crates
- outils/test-page.mjs — lance les tests de la page

## Fonctionnalités
- REQ-001 démarrer dans un projet → src/main.rs, src/memoire.rs, src/projet.rs, src/serveur/, tests/lancement.rs
- REQ-002 choisir et retenir le port → src/main.rs, src/cli.rs, src/projet.rs, src/serveur/mod.rs, tests/lancement.rs
- REQ-006 factory adaptée à `.kabiri/` → factory/plugin/scripts/, factory/tests/
