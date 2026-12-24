# Carte du code

Une ligne par fichier ou dossier de code : chemin — rôle — 3 points d'entrée au plus.
Une ligne par fonctionnalité : REQ → fichiers.

## Programme (Rust)
- src/main.rs — commande `kabiri` : lit les arguments (`--version`) — main()
- src/lib.rs — bibliothèque de Kabiri — VERSION

## Page
- page/ — page web (HTML, CSS, JS sans étape de construction) ; ses tests `*.test.mjs` sont à côté

## Factory jointe
- factory/plugin/ — copie du plugin simple-factory 0.38.0 (agents, skills, scripts), hors du lint
- factory/tests/ — tests de la factory copiés de simple-factory (run.sh)
- factory/schemas/ — schémas JSON des fichiers de suivi

## Tests et outils
- tests/ — tests d'intégration Rust — version.rs
- e2e/ — tests Playwright ; e2e/reference/projet.html est la page de simple-factory, pour comparaison
- playwright.config.mjs — réglages Playwright (Chromium complet, 60 s par test)
- .config/nextest.toml — limites de temps et rapport JUnit des tests Rust
- outils/installer.sh — installe nextest, les paquets npm, Chromium et les crates
- outils/test-page.mjs — lance les tests de la page

## Fonctionnalités
