#!/usr/bin/env bash
# Tests des scripts de la factory, sur un faux projet créé dans un dossier temporaire.
# Usage : bash tests/run.sh             tous les blocs, chacun dans son processus, au plus un par cœur (TESTS_SIMULTANES=<n>)
#         bash tests/run.sh <motif>     seulement les blocs dont le nom contient le motif, à la suite
#         bash tests/run.sh =<nom>      seulement ce bloc
# Un bloc : « if t <nom>; then … fi », sans dépendance envers un autre bloc.
R=$(cd "$(dirname "$0")/.." && pwd)
X=$R/plugin/scripts
ok=0 ko=0

if [ $# = 0 ]; then
  S=$(mktemp -d); trap 'rm -rf "$S"' EXIT
  blocs=$(sed -n 's/^if t \([a-z0-9-]*\);.*/\1/p' "$0")
  printf '%s\n' $blocs | xargs -P "${TESTS_SIMULTANES:-$(nproc 2>/dev/null || sysctl -n hw.ncpu)}" -I{} sh -c 'bash "$1" "=$3" >"$2/$3" 2>&1 || true' _ "$0" "$S" {}
  for b in $blocs; do
    d=$(tail -1 "$S/$b" 2>/dev/null)
    case "$d" in
      [0-9]*" réussis, "[0-9]*" échoués") sed '$d' "$S/$b"; ok=$((ok + ${d%% *})); d=${d#*, }; ko=$((ko + ${d%% *})) ;;
      *) cat "$S/$b" 2>/dev/null; echo "ÉCHEC: bloc $b interrompu, sans bilan"; ko=$((ko + 1)) ;;
    esac
  done
  echo "$ok réussis, $ko échoués"
  [ $ko = 0 ]; exit
fi

TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT

verifier() { # description, condition (évaluée)
  if eval "$2"; then ok=$((ok + 1)); else ko=$((ko + 1)); echo "ÉCHEC: $1"; echo "  condition : $2"; [ -n "${sortie:-}" ] && printf '%s\n' "$sortie" | sed 's/^/  | /' | head -25; fi
}
lancer() { sortie=$("$@" 2>&1); code=$?; }
# Surveillance arrêtée dès son résultat, sans attendre la fin de « timeout » (simple garde-fou).
# premiere <journal> [VAR=…] : sa première ligne, relevés écrits sur la sortie.
premiere() { env SURVEILLANCE_PAS=0.01 SURVEILLANCE_RELEVES=sortie "${@:2}" timeout 3 "$X/surveillance.sh" "$1" | head -1; }
# releve <journal> <texte> : lancée jusqu'à son relevé contenant <texte> dans suivi.json ; sa sortie dans $sortie.
releve() {
  env SURVEILLANCE_PAS=0.01 timeout 3 "$X/surveillance.sh" "$1" >"$TMP/releve" 2>&1 & p=$!
  while kill -0 $p 2>/dev/null && ! grep -q "\"activite\": {.*$2" .kabiri/factory/suivis/suivi.json; do sleep 0.01; done
  kill $p 2>/dev/null; wait $p 2>/dev/null; sortie=$(cat "$TMP/releve")
}

# Faux projet : produit "demo", code à la racine à côté de .kabiri/, deux zones (serveur, web), tests en shell.
projet() {
  P=$TMP/$1; rm -rf "$P"; mkdir -p "$P/.kabiri/factory" "$P/.kabiri/specs"; cd "$P" || exit 1
  echo '*' >.kabiri/.gitignore # comme Kabiri : la mémoire reste hors du dépôt
  cat >.kabiri/factory/plan.md <<'P'
Produit: demo

## Commandes
Lancer : `set -o pipefail; <commande> 2>&1 | tail -40`
- install: timeout -k 10 300 true
- test: rm -rf .test-data && mkdir .test-data && TMPDIR=$PWD/.test-data timeout -k 10 60 sh t.sh tout            (toute la suite)
- test rapide: `rm -rf .test-data && mkdir .test-data && TMPDIR=$PWD/.test-data timeout -k 10 60 sh t.sh rapide`
- test zone serveur [srv/, commun/]: rm -rf .test-data && mkdir .test-data && timeout -k 10 60 sh t.sh serveur <fichiers>
- test zone web web/: rm -rf .test-data && mkdir .test-data && timeout -k 10 60 sh t.sh web
- test e2e: timeout -k 10 60 sh t.sh e2e <fichiers>
- test ciblé: timeout -k 10 60 sh t.sh cible
- lint: timeout -k 10 60 sh t.sh lint
- Limite données de test: 3 Go

## Tâches
### T-001 — socle
Statut: fait
REQ: aucune

### T-002 — ajouter la recherche
Statut: à-faire
REQ: REQ-001
Tests: AC-001-1 unitaire · AC-001-2 e2e

### T-003 — corriger le tri
Statut: à-faire
REQ: REQ-002
P
  cat >.kabiri/factory/spec.md <<'P'
Interface: web

### REQ-001 — recherche
Statut: active
- AC-001-1: trouve
- AC-001-2 (UX): affiche
- AC-001-3: hors tâche

### REQ-002 — tri
Statut: active
- AC-002-1: trie
P
  echo "# idée" >.kabiri/specs/produit.md
  git init -q && git config user.email t@t && git config user.name t
  # t.sh : échoue si le fichier ECHEC contient le nom de la commande ; écrit la commande lancée dans .trace
  printf '%s\n' 'echo "$*" >> .trace; echo "lancé : $*"; ! grep -qx "$1" ECHEC 2>/dev/null' >t.sh
  printf '%s\n' '# Carte du code' '- srv/ — serveur' '- t.sh — tests' '## Fonctionnalités' >CARTE.md
  printf '%s\n' .test-data .trace ECHEC >.gitignore
  mkdir srv web commun && echo a >srv/a.rs && echo b >web/b.ts && git add -A && git commit -qm init && git tag v0.1.0
}
t() { case "$FILTRE" in "=$1") ;; =*) return 1 ;; *) case "$1" in *"$FILTRE"*) ;; *) return 1 ;; esac ;; esac; echo "· $1"; }
FILTRE=$1
# Blocs Node (kanban, sessions, revues, veille, titres) : hors de la suite, gardés le temps de les reprendre en Rust
# (T-009 à T-012) ; ils supposent encore l'ancienne disposition.
hors_suite() { false; }


if t commande; then projet c
  lancer "$X/commande.sh" test
  verifier "commentaire final retiré" '[ "$sortie" = "rm -rf .test-data && mkdir .test-data && TMPDIR=\$PWD/.test-data timeout -k 10 60 sh t.sh tout" ]'
  lancer "$X/commande.sh" "test rapide"
  verifier "backticks retirés" '[ "${sortie%rapide}" != "$sortie" ] && [ "${sortie#\`}" = "$sortie" ]'
  lancer "$X/commande.sh" "test zone"
  verifier "commande absente : code 1" '[ $code = 1 ]'
  lancer "$X/commande.sh" --zones
  verifier "zones : noms et chemins" 'printf "%s\n" "$sortie" | cut -f1,2 | tr "\t" "|" | paste -sd";" | grep -qx "serveur|srv/ commun/;web|web/"'
fi

if t test-tache; then projet tt
  echo x >>srv/a.rs
  lancer "$X/test-tache.sh"
  verifier "zone serveur seule" '[ $code = 0 ] && grep -q "zones: serveur()" .kabiri/factory/last-test.log && [ "$(cat .trace)" = "serveur" ]'
  lancer "$X/test-tache.sh"
  verifier "diff inchangé et vert : rien relancé" '[ $code = 0 ] && echo "$sortie" | grep -q "DÉJÀ VERT" && [ "$(wc -l < .trace)" = 1 ]'
  echo serveur >ECHEC; echo y >>srv/a.rs
  lancer "$X/test-tache.sh"
  verifier "rouge tracé" '[ $code = 1 ] && grep -q " exit: 1 " .kabiri/factory/last-test.log'
  lancer "$X/test-tache.sh"
  verifier "relance sans modification refusée" '[ $code = 3 ] && echo "$sortie" | grep -q "RELANCE REFUSÉE"'
  rm ECHEC; echo z >>web/b.ts; mkdir -p srv/tests && echo t >srv/tests/integ_tri.rs
  lancer "$X/test-tache.sh" --integ srv/tests/integ_tri.rs --e2e e2e/recherche.spec.ts
  verifier "deux zones, fichiers d'intégration, e2e" '[ $code = 0 ] && grep -q "zones: serveur(integ_tri) web e2e" .kabiri/factory/last-test.log && tail -3 .trace | paste -sd"|" | grep -qx "serveur srv/tests/integ_tri.rs|web|e2e e2e/recherche.spec.ts"'
  echo c >config.cfg
  lancer "$X/test-tache.sh"
  verifier "fichier hors zone : test rapide" 'grep -q "zones: rapide" .kabiri/factory/last-test.log && [ "$(tail -1 .trace)" = rapide ]'
  lancer "$X/test-tache.sh" --integ autre/x.rs
  verifier "intégration hors zone : erreur" '[ $code = 2 ]'
  # Chemins en « ./ » ou absolus, tâche en premier : ramenés à des chemins du dépôt
  git add -A; git commit -qm base; echo q >>srv/a.rs
  lancer "$X/test-tache.sh" T-002 --integ ./srv/tests/integ_tri.rs --e2e "$P/web/b.ts"
  verifier "chemins en ./ ou absolus, T-nnn ignoré" '[ $code = 0 ] && tail -2 .trace | paste -sd"|" | grep -qx "serveur srv/tests/integ_tri.rs|e2e web/b.ts"'
fi

if t verifier-tache; then projet vt
  mkdir -p srv && printf '%s\n' "fn REQ001_AC1() {}" >srv/recherche.rs
  "$X/test-tache.sh" >/dev/null
  lancer "$X/verifier-tache.sh" T-002
  verifier "AC-001-2 sans test, carte sans REQ-001 (srv/ couvre le fichier)" '[ $code = 1 ] && echo "$sortie" | grep -q "AC-001-2 sans test" && ! echo "$sortie" | grep -q "AC-001-3" && echo "$sortie" | grep -q "pas de ligne pour REQ-001" && ! echo "$sortie" | grep -q "recherche.rs"'
  printf '%s\n' "fn req001_ac1_ac2() {}" >srv/recherche.rs; echo "- REQ-001 recherche → srv/recherche.rs" >>CARTE.md
  lancer "$X/verifier-tache.sh" T-002 --auto
  verifier "auto-contrôle : sans le test tracé (périmé ici)" '[ $code = 0 ] && echo "$sortie" | grep -q "VERDICT: OK"'
  lancer "$X/verifier-tache.sh" T-002
  verifier "empreinte périmée détectée" '[ $code = 1 ] && echo "$sortie" | grep -q "ne couvre pas le diff"'
  "$X/test-tache.sh" >/dev/null
  lancer "$X/verifier-tache.sh" T-002
  verifier "tout bon" '[ $code = 0 ] && echo "$sortie" | grep -q "VERDICT: OK"'
  echo w >web/nouveau.ts; echo "fn REQ002_AC1(){}" >web/tri_test.ts; "$X/test-tache.sh" >/dev/null
  lancer "$X/verifier-tache.sh" T-003
  verifier "fichier ajouté hors carte, test ignoré, AC via spec" '[ $code = 1 ] && echo "$sortie" | grep -q "ni web/nouveau.ts" && ! echo "$sortie" | grep -q tri_test && ! echo "$sortie" | grep -q "AC-002-1"'
  # Carte : ligne trop longue refusée si elle est dans le diff, tolérée si elle est ancienne
  long=$(printf 'é%.0s' $(seq 390)); echo "- srv/long.rs — $long" >>CARTE.md
  lancer "$X/verifier-tache.sh" T-002 --auto
  verifier "ligne de carte ajoutée de plus de 400 caractères" 'echo "$sortie" | grep -q "CARTE.md : ligne de 406 caractères (400 au plus)"'
  git add -A; git commit -qm carte; echo "- REQ-009 $(printf 'é%.0s' $(seq 389))" >>CARTE.md
  lancer "$X/verifier-tache.sh" T-002 --auto
  verifier "400 caractères pile et ancienne ligne longue : acceptées" '[ $code = 0 ]'
fi

if t contexte; then projet cx
  # Mémoire de la factory : une vue longue, un composant, des tokens, une DEC, des maquettes, une carte.
  awk '{print} /^### T-002 /{print "Statut: à-faire"; print "REQ: REQ-001"; print "Fichiers: srv/recherche.rs, web/b.ts"; print "Design: V-001, C-001"; getline; getline}' .kabiri/factory/plan.md >p.tmp && mv p.tmp .kabiri/factory/plan.md
  sed -i 's/^- AC-001-1: trouve$/- AC-001-1: trouve (DEC-001)/' .kabiri/factory/spec.md
  { echo "### DEC-001 — Stack : recherche"; echo "Recommandé: grep"; echo "### DEC-002 — autre"; echo "Recommandé: rien"; } >.kabiri/factory/decisions.md
  { echo "Interface: web"; echo "## Vues"; echo "### V-001 — Liste"; echo "But: lister · REQ: REQ-001, REQ-002"; echo "Contenu"; echo ""
    for i in $(seq 1 90); do echo "- remplissage $i (REQ-099)"; done
    echo "États :"; echo "- Recherche vide (REQ-001) : « Aucun résultat », \`--ink-muted\`, maquette \`maquettes/V-001-v2-vide.png\`"
    echo "- suite du passage, maquette ancienne \`maquettes/V-001-vide.png\`"; echo "- Tri (REQ-002)"
    echo "### V-002 — Autre"; echo "But: autre · REQ: REQ-002"; echo "### V-003 — Plage"; echo "But: plage · REQ: REQ-005 à REQ-009"; echo "## Textes"; } >.kabiri/factory/design.md
  { echo "# Design system"; echo "## Règles d'usage"; echo "- tokens seulement"; echo "## Tokens"; echo "| Token | Clair | Usage |"; echo "|---|---|---|"
    echo "| \`--ink-muted\` | #555 | texte atténué |"; echo "| \`--accent\` | #00f | accent |"; echo "### Contrastes"; echo "| \`--ink-muted\` | 4,6 |"
    echo "## Composants"; echo "### C-001 — Liste"; echo "Rôle : liste · page \`maquettes/design-system-REQ-001.png\` et \`maquettes/design-system-REQ-050.png\`"; echo "### C-002 — Autre"; } >.kabiri/factory/design-system.md
  mkdir -p .kabiri/factory/maquettes; for m in V-001-v2-vide V-001-vide design-system-REQ-001 design-system-REQ-050; do : >.kabiri/factory/maquettes/$m.png; done
  printf '%s\n' '# Carte du code' '- srv/ — serveur' '- web/b.ts — vue' '- t.sh — tests' '## Fonctionnalités' '- REQ-001 recherche → srv/' '- REQ-0011 autre → x' >CARTE.md
  lancer "$X/contexte.sh" T-002
  verifier "tâche : bloc, commandes, REQ, DEC citée seule" '[ $code = 0 ] && echo "$sortie" | grep -q "^Fichiers: srv/recherche.rs" && echo "$sortie" | grep -q "^- test rapide: " && echo "$sortie" | grep -q "^=== .kabiri/factory/spec.md · REQ-001 · l. 3-8" && echo "$sortie" | grep -q "^Recommandé: grep" && ! echo "$sortie" | grep -q "DEC-002"'
  verifier "vue longue réduite : début, passage cité avec sa suite et son introduction, coupures numérotées" 'echo "$sortie" | grep -q "^=== .kabiri/factory/design.md · V-001 · l. 3-100 (98 lignes : début et passages qui citent REQ-001" && echo "$sortie" | grep -q "^États :" && echo "$sortie" | grep -q "^- suite du passage" && ! echo "$sortie" | grep -q "remplissage 5" && ! echo "$sortie" | grep -q "^- Tri" && echo "$sortie" | grep -q "^… (l. 97)"'
  verifier "composant, règles d usage, tokens des seules tables de tokens" 'echo "$sortie" | grep -q "^### C-001 — Liste" && ! echo "$sortie" | grep -q "C-002" && echo "$sortie" | grep -q "^- tokens seulement" && echo "$sortie" | grep -q "^7: | \`--ink-muted\`" && ! echo "$sortie" | grep -q "accent |" && ! echo "$sortie" | grep -q "4,6"'
  verifier "maquettes : dernière version de la vue, page du design system de la REQ seule" 'echo "$sortie" | grep -qx ".kabiri/factory/maquettes/V-001-v2-vide.png" && ! echo "$sortie" | grep -qx ".kabiri/factory/maquettes/V-001-vide.png" && echo "$sortie" | grep -qx ".kabiri/factory/maquettes/design-system-REQ-001.png" && ! echo "$sortie" | grep -qx ".kabiri/factory/maquettes/design-system-REQ-050.png"'
  verifier "carte : lignes de la REQ et des fichiers (dossier compris), pas REQ-0011" 'echo "$sortie" | grep -q "^2: - srv/ — serveur" && echo "$sortie" | grep -q "^3: - web/b.ts" && echo "$sortie" | grep -q "^6: - REQ-001 " && ! echo "$sortie" | grep -q "t.sh — tests" && ! echo "$sortie" | grep -q "REQ-0011"'
  lancer "$X/contexte.sh" REQ-002
  verifier "REQ : vues qui la citent dans leur ligne REQ:, sans tâche" '[ $code = 0 ] && echo "$sortie" | grep -q "^### REQ-002 — tri" && echo "$sortie" | grep -q "· V-001 · " && echo "$sortie" | grep -q "^### V-002 — Autre" && ! echo "$sortie" | grep -q "^=== plan.md"'
  lancer "$X/contexte.sh" REQ-007
  verifier "REQ dans un intervalle « REQ-005 à REQ-009 » : vue trouvée" 'echo "$sortie" | grep -q "^### V-003 — Plage" && ! echo "$sortie" | grep -q "V-002 — Autre"'
  lancer "$X/contexte.sh" T-003
  verifier "tâche sans design : ni vue ni maquette, carte sans ligne signalée" '[ $code = 0 ] && ! echo "$sortie" | grep -q "design.md" && echo "$sortie" | grep -q "aucune ligne"'
  # Composants en mode REQ : en entier s'ils citent la REQ, sinon en résumé ; --bref ; budget.
  { echo "### C-003 — Cité"; echo "Rôle : cite REQ-002"; for i in 1 2 3 4 5; do echo "détail $i"; done
    echo "### C-004 — Générique"; echo "Rôle : bouton"; echo "API : x"; echo "États : repos"; echo "détail caché"; } >>.kabiri/factory/design-system.md
  sed -i 's/^But: autre · REQ: REQ-002$/But: autre · REQ: REQ-002\nComposants : C-003, C-004\nMaquette : `maquettes\/V-002.png`\nTexte de la vue/' .kabiri/factory/design.md
  lancer "$X/contexte.sh" REQ-002
  verifier "REQ : composant qui cite la REQ en entier, les autres en résumé (titre et 3 lignes, suite numérotée)" '[ $code = 0 ] && echo "$sortie" | grep -q "^détail 5" && echo "$sortie" | grep -q "C-004 · l. [0-9]*-[0-9]* (résumé : ne cite pas REQ-002" && echo "$sortie" | grep -q "^États : repos" && ! echo "$sortie" | grep -q "détail caché" && echo "$sortie" | grep -q "^… (suite : l. " && ! echo "$sortie" | grep -q "réduit au budget"'
  lancer "$X/contexte.sh" --bref REQ-002
  verifier "--bref : REQ, en-tête des vues, titre des composants, carte ; ni règles d usage, ni tokens, ni maquettes" '[ $code = 0 ] && echo "$sortie" | grep -q "^### REQ-002 — tri" && echo "$sortie" | grep -q "^Composants : C-003, C-004" && ! echo "$sortie" | grep -q "^Texte de la vue" && echo "$sortie" | grep -q "C-003 — Cité · l. [0-9]*-[0-9]* (titre seul)" && ! echo "$sortie" | grep -q "^détail 1" && ! echo "$sortie" | grep -q "Règles d" && ! echo "$sortie" | grep -q "tokens cités" && ! echo "$sortie" | grep -q "Maquettes citées" && echo "$sortie" | grep -q "^=== CARTE.md"'
  lancer "$X/contexte.sh" T-002
  verifier "tâche : composants de Design: toujours en entier" 'echo "$sortie" | grep -q "^### C-001 — Liste" && ! echo "$sortie" | grep -q "résumé"'
  lancer env CONTEXTE_MAXT=900 "$X/contexte.sh" REQ-001
  verifier "budget dépassé : vue réduite aux passages cités, sans le début, et signalé" '[ $code = 0 ] && echo "$sortie" | grep -q "^- Recherche vide (REQ-001)" && ! echo "$sortie" | grep -q "^Contenu" && echo "$sortie" | grep -q "^### REQ-001 — recherche" && echo "$sortie" | grep -q "^FIN: .*réduit au budget (900 caractères)"'
  lancer "$X/contexte.sh" T-999; verifier "tâche absente : erreur" '[ $code = 2 ]'
  lancer "$X/contexte.sh"; verifier "sans argument : erreur" '[ $code = 2 ]'
  lancer env CONTEXTE_MAXT=100 "$X/contexte.sh" T-002
  verifier "tâche hors budget : design réduit, tâche, commandes et REQ entières" '[ $code = 0 ] && echo "$sortie" | grep -q "^Fichiers: srv/recherche.rs" && echo "$sortie" | grep -q "^- test rapide: " && echo "$sortie" | grep -q "^- AC-001-3: hors tâche" && echo "$sortie" | grep -q "^- Recherche vide (REQ-001)" && ! echo "$sortie" | grep -q "^Contenu" && echo "$sortie" | tail -1 | grep -q "^FIN: .*réduit au budget (100 caractères)"'
fi

if t commit; then projet cm
  echo x >>srv/a.rs
  lancer "$X/commit-tache.sh" T-002
  verifier "refus sans test tracé" '[ $code = 1 ] && echo "$sortie" | grep -q REFUSÉ'
  "$X/test-tache.sh" >/dev/null
  lancer "$X/commit-tache.sh" T-002
  verifier "commit et statut" '[ $code = 0 ] && [ "$(git log -1 --format=%s)" = "feat(T-002): ajouter la recherche" ] && grep -A1 "T-002" .kabiri/factory/plan.md | grep -q "Statut: fait"'
  echo y >>srv/a.rs; "$X/test-tache.sh" >/dev/null
  lancer "$X/commit-tache.sh" T-003
  verifier "type fix déduit du titre" '[ "$(git log -1 --format=%s)" = "fix(T-003): corriger le tri" ]'
fi

if t bloquer; then projet bl
  echo x >>srv/a.rs; echo n >srv/neuf.rs
  lancer "$X/bloquer-tache.sh" T-002 "le parseur ne passe pas"
  verifier "patch, arbre propre, statut, cause" '[ $code = 0 ] && [ -s .kabiri/factory/bloquees/T-002.patch ] && [ -z "$(git status --porcelain)" ] && grep -A3 "T-002" .kabiri/factory/plan.md | grep -q "Cause: le parseur" && grep -A1 "T-002" .kabiri/factory/plan.md | grep -q "Statut: bloquée" && git stash list | grep -q T-002'
  verifier "le patch se réapplique" 'git apply --check "$P/.kabiri/factory/bloquees/T-002.patch"'
  "$X/suivi.sh" début improve x >/dev/null; lancer "$X/bloquer-tache.sh" T-003 "régression"
  verifier "arbre déjà propre : aucun travail annoncé ni noté" '[ $code = 0 ] && grep -q "\"texte\": \"T-003 bloquée : régression\"" .kabiri/factory/suivis/suivi.json && [ "$(grep -c "^Travail: " .kabiri/factory/plan.md)" = 1 ]'
  "$X/bloquer-tache.sh" T-002 "encore" >/dev/null
  verifier "ancien patch de la même tâche : pas annoncé comme neuf" 'grep -q "\"texte\": \"T-002 bloquée : encore\"" .kabiri/factory/suivis/suivi.json'
fi

if t compteur; then projet co
  lancer "$X/compteur.sh" T-002 corrections; verifier "zéro par défaut" '[ "$sortie" = 0 ]'
  "$X/compteur.sh" T-002 corrections +1 >/dev/null; "$X/compteur.sh" T-002 corrections +1 >/dev/null
  lancer "$X/compteur.sh" T-002 corrections +1
  verifier "limite dépassée à 3" '[ $code = 1 ] && grep -A2 "T-002" .kabiri/factory/plan.md | grep -q "Corrections: 3"'
  verifier "une seule ligne Corrections" '[ "$(grep -c "^Corrections: " .kabiri/factory/plan.md)" = 1 ]'
  awk '{print} /^### T-003 /{print "Statut: à-faire"; print "Relances: 1"; print "Relances: 1"; getline}' .kabiri/factory/plan.md >p.tmp && mv p.tmp .kabiri/factory/plan.md
  "$X/compteur.sh" T-003 relances +1 >/dev/null
  verifier "doublons anciens retirés" '[ "$(bloc() { awk "/^### T-003 /{e=1} e" .kabiri/factory/plan.md; }; bloc | grep -c "^Relances: 2")" = 1 ] && ! grep -q "^Relances: 1" .kabiri/factory/plan.md'
  # T-001 et T-002 faites ; T-002 revenue
  sed -i '/^### T-002/,/^### T-003/s/^Statut: .*/Statut: fait/; /^Corrections: /d' .kabiri/factory/plan.md
  lancer "$X/compteur.sh" --bilan
  verifier "bilan sans relevé : rien d'écrit" '[ $code = 0 ] && echo "$sortie" | grep -q "^BILAN: 0 des 2 " && echo "$sortie" | grep -q "^MOTIFS: aucun" && [ ! -e .kabiri/factory/relectures.tsv ]'
  "$X/compteur.sh" T-002 corrections +1 "MOTIFS: tests 2 · conformité 1 · carte 0" >/dev/null
  "$X/compteur.sh" T-002 corrections +1 "tests 1" >/dev/null
  lancer "$X/compteur.sh" --bilan
  verifier "bilan : taux et motifs cumulés" 'echo "$sortie" | grep -qF "BILAN: 1 des 2 dernières tâches faites revenues en correction (50 %), dont 1 plus d" && echo "$sortie" | grep -qx "MOTIFS: tests 3 · conformité 1 (sur 2 retours enregistrés)"'
  "$X/compteur.sh" T-003 corrections +1 >/dev/null; lancer "$X/compteur.sh" T-003 corrections +1 "n'importe quoi"
  verifier "motifs illisibles : comptée quand même, rien d'enregistré" '[ $code = 0 ] && echo "$sortie" | grep -q "MOTIFS IGNORÉS" && echo "$sortie" | grep -qx 2 && [ "$(wc -l <.kabiri/factory/relectures.tsv)" = 2 ]'
fi

if t suite; then projet su
  lancer "$X/suite.sh"
  verifier "verte puis lint" '[ $code = 0 ] && echo "$sortie" | grep -q "SUITE: verte" && [ "$(cat .trace | paste -sd" ")" = "tout lint" ]'
  lancer "$X/suite.sh"
  verifier "déjà verte sur HEAD" '[ $code = 0 ] && echo "$sortie" | grep -q "déjà verte" && [ "$(wc -l < .trace)" = 2 ]'
  echo tout >ECHEC
  lancer "$X/suite.sh" --forcer
  verifier "rouge : pas de lint" '[ $code = 1 ] && echo "$sortie" | grep -q "SUITE: rouge" && [ "$(tail -1 .trace)" = tout ]'
  rm ECHEC; "$X/suite.sh" --forcer >/dev/null
  verifier "sans rapport JUnit : durée de la suite seule" 'lancer "$X/durees.sh"; echo "$sortie" | grep -q "DURÉES PAR TEST: non mesurées" && grep -q "\"tests\": 0" .kabiri/factory/suivis/tests.js'
  # Limite : trois fois la dernière suite verte si c'est plus que celle du plan.
  sed -i 's/ timeout -k 10 60 sh t.sh tout .*/ timeout -k 10 2 sh t.sh tout/' .kabiri/factory/plan.md
  printf '%s\n' 'echo "$*" >> .trace; [ "$1" != tout ] || sleep 3' >t.sh; git commit -qam lent
  lancer "$X/suite.sh" --limite 1
  verifier "coupée par la limite du plan" '[ $code = 124 ] && echo "$sortie" | grep -q "SUITE: rouge (limite de temps atteinte)"'
  lancer "$X/suite.sh" --limite 20
  verifier "--limite relève la limite" '[ $code = 0 ] && echo "$sortie" | grep -q "SUITE: verte"'
  lancer "$X/suite.sh" --forcer
  verifier "limite portée à trois fois la dernière suite verte" '[ $code = 0 ]'
  # Une seule commande de test à la fois : la seconde est refusée, la première finit, un verrou abandonné ne bloque pas
  printf '%s\n' 'echo "$*" >> .trace; case $1 in rapide | tout) sleep 2 ;; web) sleep 5 >/dev/null 2>&1 & ;; esac' >t.sh; git commit -qam lent2; : >.trace
  echo x >neuf.cfg; "$X/test-tache.sh" >"$TMP/premier.log" 2>&1 & p1=$!
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do [ -s .trace ] && break; sleep 0.1; done
  lancer "$X/suite.sh"
  verifier "suite pendant un test de tâche : refusée, rien lancé" '[ $code = 75 ] && echo "$sortie" | grep -q "TESTS DÉJÀ EN COURS" && [ "$(cat .trace)" = rapide ]'
  lancer "$X/test-tache.sh"
  verifier "deux tests de tâche : le second refusé" '[ $code = 75 ]'
  wait $p1; code=$?
  verifier "le premier finit vert" '[ $code = 0 ] && grep -q " exit: 0 " .kabiri/factory/last-test.log'
  rm neuf.cfg; echo z >>web/b.ts; "$X/test-tache.sh" >/dev/null 2>&1
  if command -v flock >/dev/null; then lancer flock -n .kabiri/factory/.tests.lock true; else code=0; fi
  verifier "processus oublié par un test : le verrou est rendu" '[ $code = 0 ]'
  # Sans flock (macOS) : dossier verrou, repris si son processus n'existe plus
  mkdir -p "$TMP/sansflock"; for o in bash sh git awk sed grep cut head tail cat rm mkdir mktemp mv cp cmp ls dirname basename date du sha1sum sort tr wc timeout sleep touch paste env od; do b=$(type -P "$o") && ln -sf "$b" "$TMP/sansflock/$o"; done
  sleep 0.1 & mort=$!; wait $mort; mkdir .kabiri/factory/.tests.lock.d; echo $mort >.kabiri/factory/.tests.lock.d/pid
  echo zz >>web/b.ts; printf 'echo "$*" >> .trace\n' >t.sh
  lancer env PATH="$TMP/sansflock" "$X/test-tache.sh"
  verifier "sans flock : verrou abandonné repris, puis rendu" '[ $code = 0 ] && [ ! -e .kabiri/factory/.tests.lock.d ]'
  mkdir .kabiri/factory/.tests.lock.d; echo $$ >.kabiri/factory/.tests.lock.d/pid
  lancer env PATH="$TMP/sansflock" "$X/test-tache.sh"
  verifier "sans flock : verrou tenu, refus, verrou intact" '[ $code = 75 ] && [ -e .kabiri/factory/.tests.lock.d/pid ]'
fi

if t durees; then projet du
  # rapport <durée du test REQ001_AC1> <facteur> : 6 tests de 1 s, 2 s… multipliés par le facteur, et un test suivi
  rapport() { mkdir -p .test-data/junit; { echo '<testsuites><testsuite name="s">'
    for i in 1 2 3 4 5 6; do echo "<testcase classname=\"m\" name=\"stable$i\" time=\"$(awk -v i=$i -v f="$2" 'BEGIN {print i * f}')\"/>"; done
    echo "<testcase name=\"suite &gt; REQ001_AC1 &quot;tri&quot;\" classname=\"web/tri.test.ts\" time=\"$1\">"; echo '</testcase></testsuite></testsuites>'; } >.test-data/junit/a.xml; }
  rapport 1 1; "$X/durees.sh" suite aaa 100 >/dev/null
  rapport 2 2; lancer "$X/durees.sh" suite bbb 200
  verifier "machine deux fois plus lente : aucune hausse, durée corrigée" '[ $code = 0 ] && echo "$sortie" | grep -q "machine 2.0 fois plus lente que d.habitude (100 s" && echo "$sortie" | grep -q "+0 % depuis" && ! echo "$sortie" | grep -q "EN HAUSSE"'
  rapport 4 2; lancer "$X/durees.sh" suite ccc 210
  verifier "test en hausse, à vitesse de machine égale" 'echo "$sortie" | grep -qF "EN HAUSSE: web/tri.test.ts › suite > REQ001_AC1 \"tri\" : 1.0 → 2.0 s (+100 %)" && [ "$(echo "$sortie" | grep -c "^EN HAUSSE")" = 1 ]'
  verifier "page de suivi : tests.js valide" 'sed "s/^testsRecus(//; s/);\$//" .kabiri/factory/suivis/tests.js | { if command -v jq >/dev/null; then jq -e ".suites[2].duree == 210 and .hausses[0].pct == 100 and (.lents | length) == 7" >/dev/null; else grep -q "\"pct\": 100"; fi; }'
  rm .test-data/junit/a.xml; printf '<testcase name="stable1" classname="m" time="1"/>' >.test-data/junit/b.xml; "$X/durees.sh" suite ddd 90 >/dev/null
  verifier "test supprimé : retiré de l'historique" '[ "$(wc -l <.kabiri/factory/durees/tests.tsv)" = 1 ]'
  # Test de tâche : rapports gardés d'une commande à l'autre, seuils par niveau, tests du diff seulement.
  rm -rf .kabiri/factory/durees
  cat >t.sh <<'S'
mkdir -p .test-data/junit
case $1 in web) echo '<testcase classname="w" name="REQ001_AC1 neuf" time="3.2"/><testcase classname="w" name="ancien" time="9"/>' ;;
  e2e) echo '<testcase classname="e" name="REQ001_AC2 page" time="7"/><testcase classname="e" name="REQ001_AC3 page" time="9.5"/>' ;; esac >.test-data/junit/r.xml
S
  sed -i 's/^- test e2e: /- test e2e: rm -rf .test-data \&\& mkdir .test-data \&\& /' .kabiri/factory/plan.md
  printf '%s\n' "test('REQ001_AC1 neuf')" >web/n.test.ts; mkdir e2e; printf '%s\n' "test('REQ001_AC2 page')" "test('REQ001_AC3 page')" >e2e/p.spec.ts
  git add t.sh && git commit -qm t t.sh
  lancer "$X/test-tache.sh" --e2e e2e/p.spec.ts
  verifier "tests lents du diff, sans échec" '[ $code = 0 ] && [ "$(echo "$sortie" | grep -c "^TEST LENT")" = 2 ] && echo "$sortie" | grep -q "TEST LENT: w › REQ001_AC1 neuf : 3.2 s (seuil 2 s)" && echo "$sortie" | grep -q "TEST LENT: e › REQ001_AC3 page : 9.5 s (seuil 8 s)"'
  lancer "$X/test-tache.sh" --e2e e2e/p.spec.ts
  verifier "déjà vert : tests lents rappelés" 'echo "$sortie" | grep -q "DÉJÀ VERT" && echo "$sortie" | grep -q "^TEST LENT"'
fi

if t racine; then projet ra
  mkdir -p srv/a/b/c/d/e/f
  lancer sh -c "cd srv/a/b/c/d/e/f && bash '$X/commande.sh' lint"
  verifier "depuis un sous-dossier profond : racine retrouvée" '[ $code = 0 ] && echo "$sortie" | grep -q "t.sh lint"'
  git init -q autre && mkdir -p autre/src
  lancer sh -c "cd autre/src && bash '$X/commande.sh' lint"
  verifier "autre dépôt imbriqué : pas de remontée vers ce plan" '[ $code = 2 ] && echo "$sortie" | grep -q "pas de .kabiri/factory/plan.md"'
  mkdir -p voisin/.kabiri voisin/src
  lancer sh -c "cd voisin/src && bash '$X/commande.sh' lint"
  verifier "autre projet Kabiri imbriqué, sans plan : pas de remontée" '[ $code = 2 ] && echo "$sortie" | grep -q "pas de .kabiri/factory/plan.md"'
  rm -rf autre voisin srv/a
  # Le nom du produit n'est qu'un nom : aucun dossier de ce nom n'est attendu.
  sed -i 's/^Produit: demo$/Produit: tout-autre-nom/' .kabiri/factory/plan.md
  rm .kabiri/.gitignore
  echo x >>srv/a.rs; : >.trace
  lancer sh -c "cd srv && bash '$X/test-tache.sh' --e2e e2e/x.spec.ts"
  verifier "test de tâche lancé d'un sous-dossier : commandes à la racine, trace dans .kabiri" '[ $code = 0 ] && [ "$(paste -sd"|" .trace)" = "serveur|e2e e2e/x.spec.ts" ] && grep -q " exit: 0 " .kabiri/factory/last-test.log'
  lancer "$X/commit-tache.sh" T-002
  verifier "commit du seul code, mémoire remise hors du dépôt" '[ $code = 0 ] && [ "$(git show --name-only --format= HEAD)" = srv/a.rs ] && [ "$(cat .kabiri/.gitignore)" = "*" ] && [ -z "$(git ls-files .kabiri)" ] && [ -z "$(git status --porcelain)" ]'
  lancer "$X/etat.sh"
  verifier "état : nom du produit et arbre propre" 'echo "$sortie" | grep -qx "PRODUIT: tout-autre-nom" && echo "$sortie" | grep -q "arbre propre"'
  lancer "$X/contexte.sh" T-002
  verifier "contexte : nom du produit, carte à la racine" 'echo "$sortie" | grep -qx "Produit: tout-autre-nom" && echo "$sortie" | grep -q "^=== CARTE.md · .*: CARTE.md)$"'
  # Avant le premier commit, mettre une tâche de côté efface le code non suivi, jamais la mémoire.
  rm -rf .git && git init -q && git config user.email t@t && git config user.name t
  lancer "$X/bloquer-tache.sh" T-003 "rien ne passe"
  verifier "bloquer sans commit : code mis de côté, mémoire intacte" '[ $code = 0 ] && [ ! -e srv/a.rs ] && grep -q "srv/a.rs" .kabiri/factory/bloquees/T-003.patch && [ -f .kabiri/factory/spec.md ] && grep -q "Statut: bloquée" .kabiri/factory/plan.md'
fi

if t etat; then projet et
  lancer "$X/etat.sh"
  verifier "phase livré, prochaine tâche" 'echo "$sortie" | grep -q "PHASE: livré" && echo "$sortie" | grep -q "PROCHAINE: T-002" && echo "$sortie" | grep -q "DERNIER TAG: v0.1.0 · sur HEAD : oui"'
  git tag -d v0.1.0 >/dev/null
  lancer "$X/etat.sh"; verifier "phase boucle" 'echo "$sortie" | grep -q "PHASE: boucle"'
  rm .kabiri/factory/plan.md; printf '### DEC-001 — Stack\nValidation humaine: à faire\n' >.kabiri/factory/decisions.md
  lancer "$X/etat.sh"; verifier "stack à valider" 'echo "$sortie" | grep -q "PHASE: stack-à-valider" && echo "$sortie" | grep -q "STACK À VALIDER: DEC-001"'
fi

if t verifier-plan; then projet vp
  lancer "$X/verifier-plan.sh"
  verifier "défauts attendus du faux plan" '[ $code = 1 ] && echo "$sortie" | grep -q "test e2e : n.écrit pas dans .test-data" && echo "$sortie" | grep -q "T-003 : ligne Tests: absente" && echo "$sortie" | grep -q "AC-001-3 : aucune ligne Tests:" && ! echo "$sortie" | grep -q "DÉFAUT: test rapide"'
  sed -i 's/^- test e2e: timeout/- test e2e: TMPDIR=.test-data timeout/; s/^- test ciblé: timeout/- test ciblé: TMPDIR=.test-data timeout/; s/^Tests: AC-001-1 unitaire · AC-001-2 e2e/Tests: AC-001-1 unitaire · AC-001-2 e2e · AC-001-3 unitaire/' .kabiri/factory/plan.md
  printf 'Tests: AC-002-1 unitaire\n' >>.kabiri/factory/plan.md
  lancer "$X/verifier-plan.sh"
  verifier "plan conforme" '[ $code = 0 ]'
  printf '\n### REQ-003 — export\nStatut: active\n- AC-004-1: mauvais numéro\n' >>.kabiri/factory/spec.md
  lancer "$X/verifier-plan.sh"
  verifier "REQ non couverte, AC mal numéroté" '[ $code = 1 ] && echo "$sortie" | grep -q "REQ-003 active mais couverte par aucune" && echo "$sortie" | grep -q "AC-004-1 sous REQ-003"'
  sed -i 's/^- AC-004-1: mauvais numéro/- AC-003-1: exporte/' .kabiri/factory/spec.md
  printf '\n### T-004 — export\nStatut: bloquée (plus tard)\nREQ: REQ-003\nTests: AC-003-1 unitaire\n' >>.kabiri/factory/plan.md
  lancer "$X/verifier-plan.sh"
  verifier "REQ dont toutes les tâches sont bloquées : signalée, pas les autres" 'echo "$sortie" | grep -q "^AVERTISSEMENT: REQ-003 active, mais toutes ses tâches sont bloquées" && [ "$(echo "$sortie" | grep -c "toutes ses tâches")" = 1 ]'
  printf '\n### T-005 — export, autre voie\nStatut: à-faire\nREQ: REQ-003\nTests: AC-003-1 unitaire\n' >>.kabiri/factory/plan.md
  lancer "$X/verifier-plan.sh"
  verifier "tâche de remplacement : plus d'avertissement" '! echo "$sortie" | grep -q "toutes ses tâches"'
fi

if t archiver; then projet ar
  sed -i '1a Allègement de la suite: fait\nPalier de la suite: 391 s (2026-12-15)' .kabiri/factory/plan.md; sed -i 's/^- Limite données de test: 3 Go/&\n- Budget suite: 319 s/' .kabiri/factory/plan.md
  lancer "$X/archiver-plan.sh"
  verifier "T-001 archivée, à-faire gardées" '[ $code = 0 ] && echo "$sortie" | grep -q "ARCHIVÉES: 1" && ! grep -q "T-001" .kabiri/factory/plan.md && grep -q "### T-002" .kabiri/factory/plan.md && grep -q "### T-001 — socle" .kabiri/factory/plan-archive.md && ! grep -qE "^(Allègement|Palier|- Budget)" .kabiri/factory/plan.md && grep -q "^- lint:" .kabiri/factory/plan.md'
  lancer "$X/numeros.sh" REQ-001
  verifier "numéros suivants, archive comprise" 'echo "$sortie" | grep -q "TÂCHE: T-004" && echo "$sortie" | grep -q "REQ: REQ-003" && echo "$sortie" | grep -q "REQ-001: prochain AC AC-001-4"'
  printf '### REQ-001 — remplacé\n- AC-001-7: ancien\n' >.kabiri/factory/spec-archive.md
  lancer "$X/numeros.sh" REQ-001
  verifier "AC archivé jamais réutilisé" 'echo "$sortie" | grep -q "AC-001-8"'
  lancer "$X/archiver-plan.sh"
  verifier "rien à archiver une seconde fois" 'echo "$sortie" | grep -q "ARCHIVÉES: 0" && [ "$(grep -c "^## Archivé" .kabiri/factory/plan-archive.md)" = 1 ]'
fi

if t bump; then projet bu
  "$X/bump.sh" minor >/dev/null; lancer "$X/bump.sh" patch
  verifier "le plus fort est gardé" 'echo "$sortie" | grep -q "BUMP À LIVRER: minor" && [ "$(grep -c "^Bump à livrer" .kabiri/factory/plan.md)" = 1 ] && sed -n 2p .kabiri/factory/plan.md | grep -q "Bump à livrer: minor"'
  "$X/bump.sh" major >/dev/null
  verifier "major l emporte" 'grep -q "^Bump à livrer: major" .kabiri/factory/plan.md'
fi

if t release; then projet re
  lancer "$X/release.sh"
  verifier "rien à livrer, tag sur HEAD" '[ $code = 3 ] && echo "$sortie" | grep -q "RIEN À LIVRER"'
  echo x >>srv/a.rs; git commit -qam "feat(T-002): recherche"
  lancer "$X/release.sh" --simuler
  verifier "feat → minor" 'echo "$sortie" | grep -q "VERSION: v0.2.0"'
  lancer "$X/release.sh" local
  verifier "suite pas verte : code 4" '[ $code = 4 ]'
  "$X/suite.sh" >/dev/null; "$X/bump.sh" major >/dev/null
  lancer "$X/release.sh" v0.0.9
  verifier "version plus petite refusée" '[ $code = 2 ]'
  git init -q --bare "$TMP/distant.git"; git remote add origin "$TMP/distant.git"
  lancer "$X/release.sh"
  verifier "bump consigné, tag, push, bump retiré" '[ $code = 0 ] && git rev-parse -q --verify refs/tags/v1.0.0 >/dev/null && git -C "$TMP/distant.git" rev-parse -q --verify refs/tags/v1.0.0 >/dev/null && ! grep -q "^Bump à livrer" .kabiri/factory/plan.md && echo "$sortie" | grep -q "NON LIVRÉES: tâches à-faire T-002 T-003"'
  echo y >>srv/a.rs; git commit -qam "fix: tri"; "$X/suite.sh" >/dev/null
  lancer "$X/release.sh" local
  verifier "fix → patch, local" '[ $code = 0 ] && echo "$sortie" | grep -q "VERSION: v1.0.1" && echo "$sortie" | grep -q "RESTÉ LOCAL"'
  git clone -q "$TMP/distant.git" "$TMP/autre" && (cd "$TMP/autre" && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m autre && git push -q origin HEAD 2>/dev/null)
  echo z >>srv/a.rs; git commit -qam "fix: autre"; "$X/suite.sh" >/dev/null
  lancer "$X/release.sh"
  verifier "push refusé : code 5, tag local gardé, jamais forcé" '[ $code = 5 ] && echo "$sortie" | grep -q "PUSH REFUSÉ" && git rev-parse -q --verify refs/tags/v1.0.2 >/dev/null && ! git -C "$TMP/distant.git" rev-parse -q --verify refs/tags/v1.0.2 >/dev/null'
fi

if t perimetre; then projet pr
  lancer "$X/perimetre-review.sh"
  verifier "tag sur HEAD : dépôt entier" 'echo "$sortie" | grep -q "PÉRIMÈTRE: dépôt entier" && echo "$sortie" | grep -q "SLUG: audit-complet" && echo "$sortie" | grep -q "VERSION: v0.1.0"'
  echo x >>srv/a.rs; git commit -qam "feat: x"
  lancer "$X/perimetre-review.sh"
  verifier "non livré : depuis le tag" 'echo "$sortie" | grep -q "PÉRIMÈTRE: v0.1.0..HEAD" && echo "$sortie" | grep -q "SLUG: depuis-v0-1-0" && echo "$sortie" | grep -q "VERSION: v0.1.0-1-g"'
  lancer "$X/perimetre-review.sh" dépôt entier "Sécurité Été"
  verifier "dépôt entier et slug donné" 'echo "$sortie" | grep -q "PÉRIMÈTRE: dépôt entier" && echo "$sortie" | grep -q "SLUG: securite-ete"'
  lancer "$X/perimetre-review.sh" v9.9.9
  verifier "tag inconnu : arrêt et liste" '[ $code = 3 ] && echo "$sortie" | grep -q "Tags : v0.1.0"'
fi

if t securite; then projet sec
  mkdir -p "$TMP/bases"; cat >"$TMP/bases/srv.py" <<'P'
import http.server, json, sys
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def rep(self, j, code=200):
        self.send_response(code); self.end_headers(); self.wfile.write(json.dumps(j).encode())
    def do_POST(self):
        if self.path != "/osv/querybatch": return self.rep({}, 404)
        q = json.loads(self.rfile.read(int(self.headers["Content-Length"])))["queries"]
        open(sys.argv[1], "a").write(json.dumps(q) + "\n")
        v = {"lodash": ["GHSA-a", "PYSEC-a", "GHSA-b"]}
        self.rep({"results": [{"vulns": [{"id": i} for i in v[x["package"]["name"]]]} if x["package"]["name"] in v else {} for x in q]})
    def do_GET(self):
        p = self.path
        f = lambda i, al, fix: {"id": i, "aliases": al, "summary": "faille " + i, "database_specific": {"severity": "HIGH"},
            "affected": [{"package": {"name": "lodash"}, "ranges": [{"type": "SEMVER", "events": [{"introduced": "0"}, {"fixed": fix}]}]}]}
        if p.startswith("/osv/vulns/"):
            i = p.rsplit("/", 1)[1]
            self.rep(f(i, ["CVE-2021-1"] if i.endswith("-a") else [], "4.17.21"))
        elif p == "/kev": self.rep({"dateReleased": "2026-01-01", "vulnerabilities": [{"cveID": "CVE-2021-1"}]})
        elif p.startswith("/epss"): self.rep({"data": [{"cve": "CVE-2021-1", "epss": "0.5"}]})
        elif p == "/eol/react.json": self.rep([{"cycle": "16", "eol": "2020-01-01", "latest": "16.14.0"}])
        else: self.rep({}, 404)
s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
print(s.server_port, flush=True); s.serve_forever()
P
  python3 "$TMP/bases/srv.py" "$TMP/bases/envois" >"$TMP/bases/port" & SRV=$!
  for _ in $(seq 100); do [ -s "$TMP/bases/port" ] && break; sleep 0.05; done
  B=http://127.0.0.1:$(cat "$TMP/bases/port")
  bases=(env SECURITE_OSV="$B/osv" SECURITE_KEV="$B/kev" SECURITE_EPSS="$B/epss" SECURITE_EOL="$B/eol")
  sec=("$X/securite.sh") W=.kabiri/factory/securite
  echo '{"dependencies":{"lodash":"^4","react":"^16"}}' >package.json
  cat >package-lock.json <<'P'
{"lockfileVersion":3,"packages":{"":{"name":"demo"},
"node_modules/lodash":{"version":"4.17.15","resolved":"https://registry.npmjs.org/lodash/-/lodash-4.17.15.tgz"},
"node_modules/react":{"version":"16.0.0"},
"node_modules/secret-maison":{"version":"1.0.0","resolved":"https://npm.interne/secret-maison.tgz"}}}
P
  echo '[project]' >srv/pyproject.toml
  git add -A; git commit -qm deps
  "$X/suivi.sh" début security >/dev/null; "$X/suivi.sh" étape analyse en-cours >/dev/null; J=.kabiri/factory/suivis/suivi.json
  lancer "${bases[@]}" "${sec[@]}" interroger
  verifier "interroger : alias réunis, faille exploitée, fin de support, manifeste sans verrou" '[ $code = 0 ] && echo "$sortie" | grep -q "VULNÉRABILITÉS: 2 dans 1 composant(s), 1 exploitée(s)" && echo "$sortie" | grep -q "React 16.0.0 (fin de support)" && echo "$sortie" | grep -q "NON COUVERT: srv/pyproject.toml"'
  verifier "paquet privé jamais envoyé" 'grep -q lodash "$TMP/bases/envois" && ! grep -q secret-maison "$TMP/bases/envois"'
  echo '{"controles":[{"element":"lodash 4.17.15","methode":"Grep","resultat":"problème"}],"constats":[{"severite":"majeure","element":"lodash 4.17.15","identifiants":["CVE-2021-1"],"probleme":"a | b","preuve":"x:1","risque":"r","solution":"Passer à 4.17.21.","effort":"S"}]}' >$W/constats-composants.json
  lancer "${sec[@]}" verifier composants
  verifier "faille oubliée : signalée" '[ $code = 1 ] && echo "$sortie" | grep -q "GHSA-b (lodash 4.17.15) : ni constat, ni écartée" && ! echo "$sortie" | grep -q "CVE-2021-1 ("'
  lancer "${sec[@]}" rapport v0.1.0 audit-complet "dépôt entier"
  verifier "constats en défaut : pas de rapport" '[ $code = 1 ] && [ ! -e .kabiri/reviews ]'
  sed -i 's/}]}$/}],"ecartees":[{"id":"GHSA-b","element":"lodash 4.17.15","raison":"jamais appelée"}]}/' $W/constats-composants.json
  echo '{"controles":[{"element":"Injections","methode":"lecture","resultat":"conforme"}],"constats":[{"severite":"critique","element":"Recherche","probleme":"SQL","preuve":"srv/a.rs:1","risque":"r","solution":"Paramétrer.","effort":"S"}]}' >$W/constats-code.json
  lancer "${sec[@]}" rapport v0.1.0 audit-complet "dépôt entier"
  r=$(echo "$sortie" | sed -n 's/^RAPPORT: //p')
  verifier "rapport : verdict calculé, incomplet, constats triés et numérotés, cellules échappées" '[ $code = 0 ] && echo "$sortie" | grep -q "VERDICT: à corriger avant livraison — revue incomplète" && grep -q "^| S-01 | Recherche" "$r" && grep -qF "| S-02 | lodash 4.17.15 | a \\| b | CVE-2021-1 |" "$r" && grep -q "^- corriger : Passer à 4.17.21 (lodash 4.17.15, S-02)" "$r"'
  lancer "${sec[@]}" verifier code
  verifier "page de suivi : failles relevées, verdict, analyse complète" 'grep -q "2 failles connues dans 1" $J && grep -q "revue de sécurité : à corriger" $J && jq -e ".etapes[]|select(.id==\"analyse\").progression==100" $J >/dev/null'
  rm $W/constats-composants.json; "${sec[@]}" verifier code >/dev/null
  verifier "page de suivi : un agent sur deux, 50 %" 'jq -e ".etapes[]|select(.id==\"analyse\").progression==50" $J >/dev/null'
  titres() { grep "^##* " "$1" | sed 's/^# .*/# Revue/'; }
  titres "$r" >"$TMP/bases/titres"
  lancer env SECURITE_OSV="$B/ko" SECURITE_KEV="$B/ko" SECURITE_EPSS="$B/ko" SECURITE_EOL="$B/ko" "${sec[@]}" interroger
  verifier "bases en panne : code 4, constats précédents retirés" '[ $code = 4 ] && [ "$(echo "$sortie" | grep -c "SOURCE EN DÉFAUT")" -ge 2 ] && [ ! -e $W/constats-code.json ]'
  echo '{"controles":[{"element":"Injections","methode":"lecture","resultat":"conforme"}]}' >$W/constats-code.json
  lancer "${sec[@]}" rapport v0.1.0 audit-complet "dépôt entier"
  r=$(echo "$sortie" | sed -n 's/^RAPPORT: //p')
  verifier "base muette et agent absent : jamais « aucune faille », même forme" '[ $code = 0 ] && echo "$sortie" | grep -q "VERDICT: non concluant" && echo "$r" | grep -q "securite-2.md" && grep -q "Base OSV en défaut" "$r" && ! grep -q "Aucune faille connue" "$r" && grep -q "analyse « composants » absente" "$r" && titres "$r" | diff - "$TMP/bases/titres"'
  verifier "page de suivi : base en défaut" 'grep -q "base en défaut : CISA KEV" $J'
  kill $SRV; wait $SRV 2>/dev/null
fi

if t premier-commit; then projet pc
  rm -rf .git && git init -q && git config user.email t@t && git config user.name t
  printf '%s\n' "- web/ — interface" "- REQ-001 x" >>CARTE.md; echo "fn REQ001_AC1(){} fn REQ001_AC2(){} fn REQ001_AC3(){}" >srv/r.rs
  lancer "$X/test-tache.sh"
  verifier "test de tâche sans HEAD : empreinte du vrai diff" '[ $code = 0 ] && ! grep -q "empreinte: da39a3ee5e6b" .kabiri/factory/last-test.log'
  sed -i 's/^Tests: AC-001-1 unitaire · AC-001-2 e2e/Tests: AC-001-1 unitaire/' .kabiri/factory/plan.md
  lancer "$X/verifier-tache.sh" T-002
  verifier "contrôles sans HEAD" '[ $code = 0 ]'
  lancer "$X/commit-tache.sh" T-002
  verifier "premier commit" '[ $code = 0 ] && [ "$(git rev-list --count HEAD)" = 1 ]'
fi

if t version; then projet ve
  # Premier build : le squelette a mis 1.0.0 (défaut de l'outil) ; la première version est v0.1.0.
  git tag -d v0.1.0 >/dev/null
  printf '[package]\nname = "demo"\nversion = "1.0.0"\n\n[dependencies]\nserde = { version = "1.0.0" }\n' >Cargo.toml
  printf '[[package]]\nname = "serde"\nversion = "1.0.0"\n\n[[package]]\nname = "demo"\nversion = "1.0.0"\n' >Cargo.lock
  printf '{\n  "name": "web",\n  "version": "0.0.1",\n  "dependencies": { "x": "1.0.0" }\n}\n' >web/package.json
  printf '{\n  "name": "web",\n  "version": "0.0.1",\n  "lockfileVersion": 3,\n  "packages": {\n    "": {\n      "name": "web",\n      "version": "0.0.1"\n    },\n    "node_modules/x": {\n      "name": "x",\n      "version": "1.0.0"\n    }\n  }\n}\n' >web/package-lock.json
  git add -A && git commit -qm "feat(T-001): socle"
  lancer "$X/version.sh" aligner
  verifier "build : v0.1.0 écrit partout, verrous compris, dépendances intactes" '[ $code = 0 ] && grep -q "^version = \"0.1.0\"" Cargo.toml && grep -q "serde = { version = \"1.0.0\" }" Cargo.toml && [ "$(grep -c "version = \"0.1.0\"" Cargo.lock)" = 1 ] && grep -A1 "name = \"serde\"" Cargo.lock | grep -q 1.0.0 && [ "$(grep -c "\"version\": \"0.1.0\"" web/package-lock.json)" = 2 ] && grep -q "\"version\": \"0.1.0\"" web/package.json && [ "$(git log -1 --format=%s)" = "chore(version): v0.1.0" ] && [ -z "$(git status --porcelain)" ]'
  lancer "$X/version.sh" aligner
  verifier "déjà aligné" 'echo "$sortie" | grep -q "DÉJÀ ALIGNÉ: v0.1.0"'
  git tag v0.1.0
  # Évolution : le bump consigné fixe la version ; un second improve plus faible ne la change pas.
  echo x >>srv/a.rs; git commit -qam "feat(T-002): x"; "$X/bump.sh" minor >/dev/null
  lancer "$X/version.sh" aligner
  verifier "improve : minor → 0.2.0" 'grep -q "^version = \"0.2.0\"" Cargo.toml'
  echo y >>srv/a.rs; git commit -qam "fix(T-003): y"; "$X/bump.sh" patch >/dev/null
  lancer "$X/version.sh" aligner
  verifier "second improve plus faible : inchangé" 'echo "$sortie" | grep -q "DÉJÀ ALIGNÉ: v0.2.0"'
  "$X/bump.sh" major >/dev/null; "$X/version.sh" aligner >/dev/null
  verifier "bump plus fort : réécrit" 'grep -q "^version = \"1.0.0\"" Cargo.toml'
  # Une tâche qui touche la version est refusée par le contrôle mécanique.
  sed -i 's/^version = "1.0.0"/version = "9.9.9"/' Cargo.toml; echo "- REQ-001 x" >>CARTE.md; echo "fn REQ001_AC1(){} fn REQ001_AC2(){}" >srv/t.rs
  "$X/test-tache.sh" >/dev/null
  lancer "$X/verifier-tache.sh" T-002
  verifier "version changée par une tâche : défaut" '[ $code = 1 ] && echo "$sortie" | grep -q "Cargo.toml : la tâche change la version (1.0.0 → 9.9.9)"'
  git checkout -q -- Cargo.toml; git add -A; git commit -qm "feat(T-002): t"
  # Un tag hors semver ne trompe pas le calcul ; la release tague la version alignée.
  git tag atelier-brouillon
  "$X/version.sh" aligner >/dev/null; "$X/suite.sh" >/dev/null
  lancer "$X/release.sh" local
  verifier "release : v1.0.0, cohérente avec les manifestes" '[ $code = 0 ] && echo "$sortie" | grep -q "VERSION: v1.0.0 (précédente : v0.1.0" && git rev-parse -q --verify refs/tags/v1.0.0 >/dev/null'
  # Manifeste désaligné à la release (alignement oublié) : la release l'aligne et demande la suite.
  echo z >>srv/a.rs; git commit -qam "feat: z"; "$X/suite.sh" >/dev/null
  lancer "$X/release.sh" local
  verifier "release : alignement puis suite à relancer" '[ $code = 4 ] && grep -q "^version = \"1.1.0\"" Cargo.toml && ! git rev-parse -q --verify refs/tags/v1.1.0 >/dev/null'
  "$X/suite.sh" >/dev/null; lancer "$X/release.sh" local
  verifier "puis tague v1.1.0" '[ $code = 0 ] && git rev-parse -q --verify refs/tags/v1.1.0 >/dev/null'
fi

if t version-avance; then projet va
  # Produit ancien : pubspec en 1.14.0+20 alors que les tags sont en v0.15.0. Jamais de retour en arrière.
  printf 'name: app\nversion: 1.14.0+20\n' >pubspec.yaml; git add -A; git commit -qm "feat: v"; git tag v0.15.0
  echo x >>srv/a.rs; git commit -qam "fix(T-002): x"; "$X/bump.sh" patch >/dev/null
  lancer "$X/version.sh" aligner
  verifier "base = manifeste au tag, build +1" 'grep -q "^version: 1.14.1+21" pubspec.yaml && echo "$sortie" | grep -q "base 1.14.0"'
  "$X/suite.sh" >/dev/null; lancer "$X/release.sh" --simuler
  verifier "la release ne rebumpe pas une version déjà alignée" 'echo "$sortie" | grep -q "VERSION: v1.14.1" && ! echo "$sortie" | grep -q "À ALIGNER"'
fi

if t surveillance; then projet sv
  J=$TMP/journal.jsonl
  for i in 1 2 3 4 5 6; do echo '{"message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_'$i'","name":"Bash","input":{"command":"ls"},"caller":{"type":"direct"}}]}}'; done >"$J"
  lancer env SURVEILLANCE_PAS=0.01 timeout 20 "$X/surveillance.sh" "$J"
  verifier "tourne en rond" 'echo "$sortie" | grep -q "TOURNE EN ROND : 6 fois de suite : Bash"'
  echo '{"message":{"role":"assistant","content":[{"type":"tool_use","id":"t","name":"Read","input":{"file_path":"x"}}]}}' >>"$J"
  "$X/suivi.sh" début improve x >/dev/null # les relevés muets ne se lisent que dans suivi.json
  releve "$J" "ACTIF : "
  verifier "relevé actif muet : l'orchestrateur n'est réveillé que par les alertes" '[ -z "$sortie" ]'
  # Code et mémoire dans le même dossier : chaque fichier modifié compté une fois, le suivi jamais.
  mkdir -p target .kabiri/factory/suivis; echo x >target/bin; echo x >.kabiri/factory/suivis/x.json
  n=$(find . -type f -not -path './.git/*' -not -path './.kabiri/factory/suivis/*' | wc -l | tr -d ' ')
  lancer premiere "$J"
  verifier "actif, sans dépendre du champ caller" 'echo "$sortie" | head -1 | grep -q "ACTIF : +7 appels d.outils (dernier : Read)"'
  verifier "code, .kabiri et target comptés une fois, suivi exclu" 'echo "$sortie" | head -1 | grep -q " $n fichiers modifiés en 5 min"'
  echo '{"message":{"role":"assistant","content":[{"name":"Bash","type":"tool_use"}]}}' >"$TMP/autre.jsonl"
  releve "$TMP/autre.jsonl" "FORMAT DU JOURNAL INCONNU"
  verifier "format de journal inconnu signalé" 'echo "$sortie" | head -1 | grep -q "FORMAT DU JOURNAL INCONNU"'
  (cd "$TMP" && exec timeout -k 1 30 sleep 30) & a=$!
  sleep 0.3
  lancer env SURVEILLANCE_PAS=0.01 SURVEILLANCE_SILENCE=0 timeout 10 "$X/surveillance.sh" "$TMP/absent.jsonl"
  verifier "un timeout d'un autre dossier ne masque pas le silence" 'echo "$sortie" | grep -q "SANS ACTIVITÉ"'
  (exec timeout -k 1 30 sleep 30) & b=$!
  sleep 0.3
  lancer premiere "$TMP/absent.jsonl" SURVEILLANCE_SILENCE=0
  verifier "un timeout du projet compte comme commande en cours" 'echo "$sortie" | head -1 | grep -q "commande limitée en cours : oui"'
  kill $a $b 2>/dev/null; wait 2>/dev/null
fi

# Suivi : validation par le schéma, champ de tête, ligne d'une étape ou d'une tâche.
# Valide suivi.json contre son schéma (jsonschema, sinon jq pour la seule syntaxe, sinon rien).
valide() {
  if python3 -c 'import jsonschema' 2>/dev/null; then
    python3 -c 'import json, jsonschema, sys; jsonschema.Draft202012Validator(json.load(open(sys.argv[2])), format_checker=jsonschema.FormatChecker()).validate(json.load(open(sys.argv[1])))' .kabiri/factory/suivis/suivi.json "$R/schemas/suivi.schema.json"
  elif command -v jq >/dev/null; then jq -e . .kabiri/factory/suivis/suivi.json >/dev/null
  else true; fi
}
# Valide chaque ligne de historique.js (même règle).
historique_valide() {
  if python3 -c 'import jsonschema' 2>/dev/null; then
    sed -n 's/^demande(\(.*\));$/\1/p' .kabiri/factory/suivis/historique.js | python3 -c 'import json, jsonschema, sys
v = jsonschema.Draft202012Validator(json.load(open(sys.argv[1])))
for l in sys.stdin: v.validate(json.loads(l))' "$R/schemas/historique.schema.json"
  elif command -v jq >/dev/null; then sed -n 's/^demande(\(.*\));$/\1/p' .kabiri/factory/suivis/historique.js | jq -e . >/dev/null
  fi
}
champ() { sed -n "s/^  \"$1\": \"*\([^\",]*\)\"*,\$/\1/p" .kabiri/factory/suivis/suivi.json; }
etape() { grep "\"id\": \"$1\"" .kabiri/factory/suivis/suivi.json; }
if t suivi; then projet sj
  lancer "$X/commit-tache.sh" T-002
  verifier "sans suivi, les scripts n'en créent pas" '[ ! -f .kabiri/factory/suivis/suivi.json ]'
  lancer "$X/suivi.sh" étape specifier en-cours; verifier "pas de suivi : code 2" '[ $code = 2 ]'
  lancer "$X/suivi.sh" début build 'specs "a" \ b'
  verifier "début : dans suivis/, schéma référencé par son URL, pas copié, étapes de build, valide" '[ $code = 0 ] && [ -z "$(find .kabiri -name "*.schema.json")" ] && grep -q "^  \"\$schema\": \"$(sed -n "s/^  \"\$id\": \"\(.*\)\",$/\1/p" "$R/schemas/suivi.schema.json")\"," .kabiri/factory/suivis/suivi.json && [ "$(champ commande)" = build ] && [ "$(champ produit)" = demo ] && [ "$(grep -c "^    {\"id\": \"[a-z]" .kabiri/factory/suivis/suivi.json)" = 7 ] && valide'
  verifier "début : ni page à la racine ni serveur, suivi.js = suivi.json" '! echo "$sortie" | grep -q "^PAGE:" && [ ! -e projet.html ] && [ ! -e .kabiri/factory/suivis/.serveur ] && [ "$(sed "1s/^suiviRecu(//;\$s/);\$//" .kabiri/factory/suivis/suivi.js)" = "$(cat .kabiri/factory/suivis/suivi.json)" ]'
  "$X/suivi.sh" étape specifier en-cours 'architect · "x"	y' >/dev/null
  verifier "chaque écriture met suivi.js à jour" 'grep -q "architect · " .kabiri/factory/suivis/suivi.js'
  echo "à moi" >projet.html; echo "à moi aussi" >statut.html; "$X/suivi.sh" message info "page" >/dev/null
  verifier "les pages du projet à la racine ne sont ni écrasées ni retirées" '[ "$(cat projet.html)" = "à moi" ] && [ "$(cat statut.html)" = "à moi aussi" ]'; rm projet.html statut.html
  "$X/suivi.sh" étape specifier fait >/dev/null
  verifier "étape faite, détail échappé" 'etape specifier | grep -q "\"statut\": \"fait\", \"progression\": 100" && etape specifier | grep -qF "architect · \\\"x\\\" y" && [ "$(champ progression)" = 15 ] && valide'
  "$X/suivi.sh" étape design ignorée >/dev/null
  verifier "étape ignorée exclue de la progression globale" '[ "$(champ progression)" = 16 ]'
  "$X/suivi.sh" attente "quelle stack ?" >/dev/null
  verifier "attente" '[ "$(champ statut)" = en-attente ]'
  "$X/suivi.sh" étape boucle en-cours "developer · T-002" >/dev/null
  verifier "boucle : reprise, avancement des tâches de plan.md" '[ "$(champ statut)" = en-cours ] && [ "$(champ etape_courante)" = boucle ] && etape boucle | grep -q "\"progression\": 33, \"faits\": 1, \"total\": 3"'
  lancer "$X/suivi.sh" étape inconnue fait; verifier "étape inconnue : code 2" '[ $code = 2 ] && echo "$sortie" | grep -q "étapes : specifier"'
  lancer "$X/suivi.sh" message grave x; verifier "niveau inconnu : code 2" '[ $code = 2 ]'
  verifier "tâches de plan.md dans le suivi, à faire sans phase" 'etape T-002 | grep -q "\"statut\": \"à-faire\", \"phase\": null, \"progression\": 0" && valide'
  "$X/suivi.sh" tâche T-002 développement "developer" >/dev/null
  verifier "tâche en développement : en cours, 25 %, datée" 'etape T-002 | grep -q "\"statut\": \"en-cours\", \"phase\": \"développement\", \"progression\": 25, .*\"detail\": \"developer\", \"debut\": \"[0-9]" && valide'
  lancer "$X/suivi.sh" tâche T-999 relecture; verifier "tâche absente du plan : code 2" '[ $code = 2 ]'
  lancer "$X/suivi.sh" tâche T-002 sieste; verifier "phase inconnue : code 2" '[ $code = 2 ]'
  "$X/verifier-tache.sh" T-002 >/dev/null 2>&1
  verifier "verifier-tache.sh passe la tâche en contrôles" 'etape T-002 | grep -q "\"phase\": \"contrôles\", \"progression\": 60"'
  lancer "$X/suivi.sh"; verifier "résumé : tâche en cours et décompte" 'echo "$sortie" | grep -q "^TÂCHE: T-002 contrôles 60 %" && echo "$sortie" | grep -q "^TÂCHES: 1 faites · 1 en cours · 0 bloquées · 1 à faire"'
  echo x >>srv/a.rs; "$X/test-tache.sh" >/dev/null 2>&1; "$X/commit-tache.sh" T-002 >/dev/null
  "$X/compteur.sh" T-003 corrections +1 >/dev/null
  "$X/bloquer-tache.sh" T-003 "le tri ne passe pas" >/dev/null
  "$X/commande.sh" >/dev/null 2>&1; "$X/compteur.sh" T-999 relances >/dev/null 2>&1
  verifier "commit, correction, blocage et erreur consignés par les scripts" 'grep -q "\"niveau\": \"info\", \"etape\": \"boucle\", \"source\": \"commit-tache\", \"texte\": \"commit .* feat(T-002)" .kabiri/factory/suivis/suivi.json && grep -q "\"source\": \"compteur\", \"texte\": \"T-003 : correction 1/2\"" .kabiri/factory/suivis/suivi.json && grep -q "\"niveau\": \"alerte\", .*\"source\": \"bloquer-tache\", \"texte\": \"T-003 bloquée : le tri ne passe pas" .kabiri/factory/suivis/suivi.json && grep -q "\"niveau\": \"erreur\", .*\"texte\": \"tâche T-999 absente" .kabiri/factory/suivis/suivi.json && valide'
  verifier "tâche commitée : faite, 100 %, sans phase, fin datée ; correction comptée puis blocage" 'etape T-002 | grep -q "\"statut\": \"fait\", \"phase\": null, \"progression\": 100, .*\"fin\": \"[0-9]" && etape T-003 | grep -q "\"statut\": \"bloquée\", \"phase\": \"correction\", \"progression\": 40, \"corrections\": 1, .*\"detail\": \"correction 1/2\", .*\"fin\": \"[0-9]" && valide'
  verifier "boucle à 100 % quand toutes les tâches sont faites ou bloquées" 'etape boucle | grep -q "\"progression\": 100, \"faits\": 3, \"total\": 3"'
  lancer "$X/suivi.sh" suivi
  lancer "$X/suivi.sh"
  verifier "résumé" 'echo "$sortie" | head -1 | grep -q "^SUIVI: build · en-cours" && echo "$sortie" | grep -q "^ALERTE: .*T-003 bloquée" && echo "$sortie" | grep -q "^ERREUR: "'
  lancer "$X/etat.sh"; verifier "etat.sh donne la ligne de suivi" 'echo "$sortie" | grep -q "^SUIVI: build"'
  for i in 1 2 3; do "$X/suivi.sh" message info "m$i" >/dev/null & done; wait
  verifier "écritures simultanées : aucune perdue" '[ "$(grep -c "\"texte\": \"m[123]\"" .kabiri/factory/suivis/suivi.json)" = 3 ] && valide'
  "$X/suivi.sh" début build >/dev/null
  verifier "début sur une construction en cours : reprise, rien d'effacé" '[ ! -f .kabiri/factory/suivis/suivi-precedent.json ] && grep -q "Reprise de build" .kabiri/factory/suivis/suivi.json && grep -q "T-003 bloquée" .kabiri/factory/suivis/suivi.json'
  "$X/suivi.sh" fin terminé "v0.1.0" >/dev/null
  verifier "fin : étapes restantes ignorées, 100 %" '[ "$(champ statut)" = terminé ] && [ "$(champ progression)" = 100 ] && etape stack | grep -q "\"statut\": \"ignorée\"" && ! grep -q "^  \"fin\": null," .kabiri/factory/suivis/suivi.json && valide'
  "$X/suivi.sh" début improve "ajouter un export" >/dev/null
  verifier "nouvelle commande : ancien suivi gardé à part" '[ -f .kabiri/factory/suivis/suivi-precedent.json ] && [ "$(champ commande)" = improve ] && ! grep -q "T-003 bloquée" .kabiri/factory/suivis/suivi.json'
  J=$TMP/journal.jsonl; echo '{}' >"$J"
  releve "$J" "ACTIF : "
  verifier "surveillance : relevé d'activité dans le suivi" 'grep -q "^  \"activite\": {\"date\": \"[^\"]*\", \"texte\": \"ACTIF : " .kabiri/factory/suivis/suivi.json && valide'
  lancer env SURVEILLANCE_PAS=0.01 SURVEILLANCE_SILENCE=0 timeout 10 "$X/surveillance.sh" "$TMP/absent.jsonl"
  verifier "surveillance : alerte consignée, le suivi ne compte pas comme activité" 'echo "$sortie" | grep -q "SANS ACTIVITÉ" && grep -q "\"niveau\": \"alerte\", .*\"source\": \"surveillance\", \"texte\": \"surveillance : SANS ACTIVITÉ" .kabiri/factory/suivis/suivi.json'
fi

if t couts; then projet sc
  # Fausses transcriptions de Claude Code : session s1 et un sous-agent ; heure du suivi fixée.
  CCD=$TMP/cc; T1=$CCD/projects/-p/s1.jsonl; T2=$CCD/projects/-p/s1/subagents/agent-a.jsonl; mkdir -p "${T2%/*}"; : >"$T1"; : >"$T2"
  ligne() { # date id modèle vitesse entrée cache-5min cache-1h lecture sortie
    printf '{"parentUuid":"p","type":"assistant","message":{"model":"%s","id":"%s","type":"message","role":"assistant","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"echo \\"usage\\""}}],"usage":{"input_tokens":%s,"cache_creation_input_tokens":%s,"cache_read_input_tokens":%s,"output_tokens":%s,"cache_creation":{"ephemeral_1h_input_tokens":%s,"ephemeral_5m_input_tokens":%s},"iterations":[{"input_tokens":9,"output_tokens":9}],"speed":"%s"}},"timestamp":"%s","uuid":"u"}\n' \
      "$3" "$2" "$5" $(($6 + $7)) "$8" "$9" "$7" "$6" "$4" "$1"
  }
  s() { h=$1; shift; env CLAUDE_CONFIG_DIR="$CCD" CLAUDE_CODE_SESSION_ID=s1 SUIVI_MAINTENANT="2026-01-01T$h:00Z" "$X/suivi.sh" "$@" >/dev/null; }
  cout() { grep "^  \"cout\": " .kabiri/factory/suivis/suivi.json; }
  ligne 2026-01-01T09:59:00.100Z m0 claude-opus-5-5 standard 1000000 0 0 0 0 >>"$T1"   # avant la commande : ignoré
  s 10:00 début build
  verifier "début : coût nul, tarifs datés, valide" 'cout | grep -q "\"appels\": 0, .*\"usd\": 0.0000" && grep -q "^  \"tarifs\": \"20[0-9-]*\"," .kabiri/factory/suivis/suivi.json && valide'
  s 10:00 étape specifier en-cours
  ligne 2026-01-01T10:00:30.500Z m1 claude-opus-5-5 standard 1000000 0 0 0 0 >>"$T1"
  ligne 2026-01-01T10:00:31.000Z m1 claude-opus-5-5 standard 1000000 0 0 0 100000 >>"$T1"  # même message, dernier état : 4 + 2 $
  s 10:01 étape specifier fait
  verifier "appel compté une fois (dernier état), avant la commande ignoré : 6 $" 'cout | grep -q "\"appels\": 1, \"entree\": 1000000, .*\"sortie\": 100000, \"usd\": 6.0000" && etape specifier | grep -q "\"cout\": {\"appels\": 1, .*\"usd\": 6.0000"'
  s 10:01 étape stack en-cours
  ligne 2026-01-01T10:01:10.000Z m2 claude-opus-5-5 fast 0 0 0 0 1000000 >>"$T2"            # rapide : 20 × 2
  ligne 2026-01-01T10:01:20.000Z m3 claude-haiku-5-5 standard 200000 0 0 0 0 >>"$T2"       # prompt > 100K : 0,02 × 5
  ligne 2026-01-01T10:01:30.000Z m4 claude-sonnet-5-5 standard 0 1000000 1000000 1000000 0 >>"$T2" # 2,5 + 4 + 0,1
  ligne 2026-01-01T10:01:40.000Z m5 modele-inconnu standard 5 0 0 0 5 >>"$T2"
  printf '{"type":"assistant","message":{"model":"claude-opus-5-5","id":"m6"' >>"$T2"      # ligne en cours d'écriture
  s 10:02 étape stack fait
  verifier "sous-agent, mode rapide, seuil de prompt, cache 5 min et 1 h, modèle sans tarif, ligne incomplète attendue" 'etape stack | grep -q "\"cout\": {\"appels\": 4, \"entree\": 200005, \"cache_ecriture\": 2000000, \"cache_lecture\": 1000000, \"sortie\": 1000005, \"usd\": 46.7000, \"sans_tarif\": 1}" && valide'
  printf ',"type":"message","usage":{"input_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":50000},"speed":"standard"},"timestamp":"2026-01-01T10:02:30.000Z"}\n' >>"$T2"
  s 10:02 étape boucle en-cours "developer · T-002"
  s 10:02 tâche T-002 développement developer
  s 10:03 message info "tâche finie"
  verifier "ligne complétée lue une fois, comptée dans l'étape et la tâche en cours" 'etape boucle | grep -q "\"cout\": {\"appels\": 1, .*\"sortie\": 50000, \"usd\": 1.0000" && etape T-002 | grep -q "\"cout\": {\"appels\": 1, .*\"usd\": 1.0000" && etape T-003 | grep -q "\"cout\": {\"appels\": 0," && [ "$(grep -c "	m6	" .kabiri/factory/suivis/.usage.tsv)" = 1 ]'
  verifier "commande : total de toutes les étapes" 'cout | grep -q "\"appels\": 6, .*\"usd\": 53.7000, \"sans_tarif\": 1}" && valide'
  lancer env SUIVI_MAINTENANT=2026-01-01T10:04:00Z "$X/suivi.sh"
  verifier "résumé : coût estimé" 'echo "$sortie" | grep -q "^COÛT: 53.70 \$ estimés · 5350010 tokens · 6 appels · 1 sans tarif"'
  s 10:05 début improve "export"
  verifier "nouvelle commande : coûts repartis de zéro, usage antérieur écarté" 'cout | grep -q "\"appels\": 0," && [ ! -s .kabiri/factory/suivis/.usage.tsv ]'
  lancer env CLAUDE_CONFIG_DIR="$TMP/vide" CLAUDE_CODE_SESSION_ID= "$X/suivi.sh" message info "sans session"
  verifier "sans session ni transcription : suivi écrit, coût nul" '[ $code = 0 ] && cout | grep -q "\"appels\": 0," && valide'
  # improve : design s'ouvre pendant specifier, qui reprend après lui ; aucun appel compté deux fois
  s 10:05 étape specifier en-cours
  ligne 2026-01-01T10:05:30.000Z m7 claude-opus-5-5 standard 1000000 0 0 0 0 >>"$T1"   # specifier : 4 $
  s 10:06 étape design en-cours
  ligne 2026-01-01T10:06:30.000Z m8 claude-opus-5-5 standard 500000 0 0 0 0 >>"$T1"    # design : 2 $
  s 10:07 étape design fait
  ligne 2026-01-01T10:07:30.000Z m9 claude-opus-5-5 standard 250000 0 0 0 0 >>"$T1"    # specifier : 1 $
  s 10:08 étape specifier fait
  verifier "étapes imbriquées : chaque appel dans une seule étape, somme = commande" 'etape specifier | grep -q "\"cout\": {\"appels\": 2, .*\"usd\": 5.0000" && etape design | grep -q "\"cout\": {\"appels\": 1, .*\"usd\": 2.0000" && cout | grep -q "\"appels\": 3, .*\"usd\": 7.0000"'
  # Modèles : tarifs 5.6, coût par modèle, alerte de fin pour un modèle sans tarif
  verifier "modèles de la commande, par nom" 'grep "^  \"modeles\": " .kabiri/factory/suivis/suivi.json | grep -q "{\"modele\": \"claude-opus-5-5\", \"cout\": {\"appels\": 3, .*\"usd\": 7.0000"'
  s 10:10 début improve "modèles"; s 10:10 début release
  ligne 2026-01-01T10:10:10.000Z n1 claude-opus-5-6 fast 1000000 1000000 1000000 1000000 1000000 >>"$T1"      # (4 + 5 + 8 + 0,2 + 20) × 2
  ligne 2026-01-01T10:10:11.000Z n2 claude-sonnet-5-6 standard 1000000 1000000 1000000 1000000 1000000 >>"$T2" # 2 + 2,5 + 4 + 0,1 + 10
  ligne 2026-01-01T10:10:12.000Z n3 "<synthetic>" standard 0 0 0 0 0 >>"$T1"
  s 10:11 message info x
  verifier "tarifs d'Opus 5.6 et de Sonnet 5.6, message local ignoré" 'cout | grep -q "\"appels\": 2, .*\"usd\": 93.0000, \"sans_tarif\": 0" && grep "^  \"modeles\"" .kabiri/factory/suivis/suivi.json | grep -q "opus-5-6.*\"usd\": 74.4000.*sonnet-5-6.*\"usd\": 18.6000" && valide'
  s 10:12 fin terminé ok
  verifier "tout a un tarif : pas d'alerte" '! grep -q "Coût incomplet" .kabiri/factory/suivis/suivi.json'
  s 10:13 début improve y; ligne 2026-01-01T10:13:10.000Z n4 claude-opus-9 standard 5 0 0 0 5 >>"$T1"; ligne 2026-01-01T10:13:11.000Z n5 claude-opus-9 standard 5 0 0 0 5 >>"$T1"
  s 10:14 fin terminé ok
  verifier "modèle sans tarif : alerte à la fin" 'grep -q "\"niveau\": \"alerte\", .*Coût incomplet : modèle sans tarif dans prix.tsv : claude-opus-9 (2 appels)" .kabiri/factory/suivis/suivi.json && valide'
  lancer env SUIVI_MAINTENANT=2026-01-01T10:15:00Z "$X/suivi.sh"; verifier "résumé : modèles" 'echo "$sortie" | grep -qx "MODÈLES: claude-opus-9 sans tarif (2 appels)"'
fi

if t historique; then projet hi
  CCD=$TMP/claude-hi; mkdir -p "$CCD/projects/x/s1/subagents"; T1=$CCD/projects/x/s1.jsonl; T2=$CCD/projects/x/s1/subagents/agent-a.jsonl; HI=.kabiri/factory/suivis/historique.js
  echo '{"agentType":"factory:developer","model":"m"}' >"${T2%.jsonl}.meta.json"
  ligne() { printf '{"type":"assistant","message":{"model":"%s","id":"%s","usage":{"input_tokens":%s,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}},"timestamp":"%s"}\n' "$2" "$1" "$3" "$4"; }
  s() { h=$1; shift; env CLAUDE_CONFIG_DIR="$CCD" CLAUDE_CODE_SESSION_ID=s1 SUIVI_MAINTENANT="2026-01-01T$h:00Z" "$X/suivi.sh" "$@" >/dev/null; }
  s 10:00 début improve 'un "export"'
  verifier "commande en cours : pas dans l'historique, version de la factory dans le suivi, aucune page posée" '! grep -q "^demande(" $HI && grep -q "^  \"factory\": \[\"$(sed -n "s/.*\"version\": \"\(.*\)\".*/\1/p" "$R/plugin/.claude-plugin/plugin.json")\"\],$" .kabiri/factory/suivis/suivi.json && [ ! -e projet.html ] && valide'
  s 10:00 étape boucle en-cours; s 10:00 tâche T-002 développement
  ligne h2 claude-sonnet-5-6 1000000 2026-01-01T10:04:00.000Z >"$T2"    # developer : 2 $
  s 10:05 tâche T-002 relecture
  ligne h1 claude-opus-5-6 1000000 2026-01-01T10:06:00.000Z >"$T1"      # orchestrateur : 4 $
  ligne h3 claude-opus-5-6 1000000 2026-01-01T10:36:00.000Z >>"$T1"     # après 30 min de pause
  sed -i.bak '/^### T-002/,/^### T-003/s/^Statut: .*/Statut: fait/' .kabiri/factory/plan.md
  s 10:40 fin terminé
  verifier "fin : une ligne valide, sans total" '[ "$(grep -c "^demande(" $HI)" = 1 ] && historique_valide && grep -q "^projet({.*\"produit\": \"demo\"});$" $HI && grep -q "\"arguments\": \"un ..export..\", \"statut\": \"terminé\"" $HI'
  verifier "temps de travail : pause de 30 min exclue (6 + 4 min)" 'grep -q "\"version\": null, \"actif\": 600," $HI'
  verifier "usage par agent et modèle" 'grep -q "\"agent\": \"developer\", \"modele\": \"claude-sonnet-5-6\", \"appels\": 1, .*\"usd\": 2.0000" $HI && grep -q "\"agent\": \"orchestrateur\", \"modele\": \"claude-opus-5-6\", \"appels\": 2, .*\"usd\": 8.0000" $HI'
  verifier "seule la tâche travaillée, avec ses phases" 'grep -q "\"id\": \"T-002\", .*\"phases\": \[{\"phase\": \"développement\", \"duree\": 300, \"usd\": 2.0000}, {\"phase\": \"relecture\", \"duree\": 2100, \"usd\": 8.0000}\]" $HI && ! grep -q "T-001\|T-003" $HI'
  s 10:41 message info "après la fin"; s 10:42 fin terminé
  verifier "commande close de nouveau : sa ligne est remplacée" '[ "$(grep -c "^demande(" $HI)" = 1 ] && grep -q "\"fin\": \"2026-01-01T10:42:00Z\"" $HI'
  s 11:00 début release; s 11:10 début review
  verifier "commande remplacée sans avoir fini : arrêtée, l'ancienne reste" '[ "$(grep -c "^demande(" $HI)" = 2 ] && grep -q "\"commande\": \"release\", \"arguments\": \"\", \"statut\": \"arrêté\"" $HI && historique_valide'
  sed -i.bak 's/"debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:42:00Z"/"debut": "2026-01-01T09:59:00Z", "fin": "2026-01-01T11:20:00Z"/' $HI
  s 11:20 fin terminé; l=$(grep -v 'T11:10:00Z' $HI); printf '%s\n' "$l" >$HI; s 11:30 début improve z
  verifier "commande importée (même fin, autre début) : pas archivée deux fois" '[ "$(grep -c "^demande(" $HI)" = 2 ]'
fi

if t reprise; then projet re
  CCD=$TMP/claude-re; Q=$CCD/projects/$(printf '%s' "$PWD" | LC_ALL=C sed 's/[^A-Za-z0-9]/-/g'); mkdir -p "$Q/a1/subagents"; HI=.kabiri/factory/suivis/historique.js
  B='S=/x/simple-factory/factory/0.30.0/scripts; bash $S/suivi.sh'
  tape() { printf '{"type":"user","message":{"role":"user","content":"<command-message>x</command-message>\\n<command-name>/factory:%s</command-name>\\n<command-args>%s</command-args>"},"timestamp":"2026-01-01T%s.000Z"}\n' "$2" "$3" "$1"; }
  outil() { printf '{"type":"assistant","message":{"model":"claude-opus-5-6","id":"%s","content":[{"type":"tool_use","id":"t","name":"Bash","input":{"command":"%s"}}],"usage":{"input_tokens":%s,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}},"timestamp":"2026-01-01T%s.000Z"}\n' "$2" "$3" "$4" "$1"; }
  { tape 09:00:00 improve 'export \"csv\"\nen é'
    outil 09:00:10 r1 "$B début improve x; bash \$S/suivi.sh étape specifier en-cours" 1000000
    outil 09:05:00 r2 "$B étape specifier fait; bash \$S/suivi.sh étape boucle en-cours; bash \$S/suivi.sh tâche T-001 développement" 0
    outil 09:08:00 r3 "$B tâche T-001 relecture" 0
    outil 09:12:00 r4 "$B fin terminé \\\"ok\\\"; bash \$S/suivi.sh début release" 0
    outil 09:13:00 r5 "$B fin terminé" 500000; } >"$Q/a1.jsonl"
  echo '{"agentType":"factory:developer"}' >"$Q/a1/subagents/agent-z.meta.json"
  printf '{"message":{"model":"claude-sonnet-5-6","id":"d1","usage":{"input_tokens":1000000,"output_tokens":0}},"timestamp":"2026-01-01T09:06:00.000Z"}\n' >"$Q/a1/subagents/agent-z.jsonl"
  { tape 10:00:00 improve 'abandonnée'; outil 10:00:30 r6 "$B début improve y" 1000; tape 11:00:00 improve 'celle qui démarre'; outil 11:00:05 r7 "$B début improve z" 1000; } >"$Q/b2.jsonl"
  (echo x >re.txt && git add re.txt && GIT_AUTHOR_DATE=2026-01-01T09:10:00Z GIT_COMMITTER_DATE=2026-01-01T09:10:00Z git commit -qm 'feat(T-001): Le "titre"' && GIT_COMMITTER_DATE=2026-01-01T09:12:30Z git tag -a v0.7.0 -m v0.7.0)
  lancer env CLAUDE_CONFIG_DIR="$CCD" CLAUDE_CODE_SESSION_ID=b2 "$X/suivi.sh" début improve z
  verifier "projet sans historique : commandes passées reprises, pas celle qui démarre" '[ $code = 0 ] && echo "$sortie" | grep -q "^HISTORIQUE: 3 commandes" && [ "$(grep -c "^demande(" $HI)" = 3 ] && ! grep -q "celle qui démarre" $HI && historique_valide'
  verifier "texte, version de la factory, fin" 'grep -q "\"fin\": \"2026-01-01T09:12:01Z\", \"commande\": \"improve\", \"arguments\": \"export ..csv.. en é\", \"statut\": \"terminé\", \"factory\": \[\"0.30.0\"\], \"version\": null" $HI'
  verifier "livraison enchaînée dans la même session, avec sa version" 'grep -q "\"commande\": \"release\", .*\"version\": \"v0.7.0\", .*\"usd\": 2.0000" $HI'
  verifier "sans fin : arrêtée" 'grep -q "\"arguments\": \"abandonnée\", \"statut\": \"arrêté\"" $HI'
  verifier "tâche du commit, avec son agent et ses phases" 'grep -q "\"id\": \"T-001\", \"titre\": \"Le ..titre..\", .*\"debut\": \"2026-01-01T09:05:00Z\", \"fin\": \"2026-01-01T09:10:00Z\", .*\"agent\": \"developer\", \"modele\": \"claude-sonnet-5-6\", .*\"phase\": \"développement\", \"duree\": 180, \"usd\": 2.0000}, {\"phase\": \"relecture\", \"duree\": 120" $HI'
  cp $HI "$TMP/hi.js"; lancer env CLAUDE_CONFIG_DIR="$CCD" CLAUDE_CODE_SESSION_ID=b2 "$X/suivi.sh" début improve z
  verifier "une seule fois" '! echo "$sortie" | grep -q HISTORIQUE && cmp -s $HI "$TMP/hi.js"'
  rm -r .kabiri/factory/suivis; lancer env CLAUDE_CONFIG_DIR="$TMP/rien" CLAUDE_CODE_SESSION_ID= "$X/suivi.sh" début improve z
  verifier "sans transcription : historique vide, la commande démarre" '[ $code = 0 ] && grep -q "^projet(" $HI && ! grep -q "^demande(" $HI && [ "$(champ statut)" = en-cours ]'
fi

if hors_suite kanban; then
  if ! command -v node >/dev/null; then echo "  (Node absent : kanban non testé)"; else projet kb
  KJ=project/factory/suivis/kanban.json; k() { h=$1; shift; lancer env SUIVI_MAINTENANT="2026-01-01T$h:00Z" CLAUDE_CODE_SESSION_ID= "$X/kanban.sh" "$@"; }
  kanban_valide() { if python3 -c 'import jsonschema' 2>/dev/null; then python3 -c 'import json, jsonschema, sys; jsonschema.Draft202012Validator(json.load(open(sys.argv[2]))).validate(json.load(open(sys.argv[1])))' $KJ "$R/schemas/kanban.schema.json"; else node -e 'JSON.parse(require("fs").readFileSync(process.argv[1]))' $KJ; fi; }
  k 09:00 prochain; verifier "sans ticket : aucun, rien d'écrit" '[ $code = 0 ] && echo "$sortie" | grep -qx "TICKET: aucun" && [ ! -e $KJ ]'
  k 09:00 ajouter 'export "csv" ; $HOME `id`'; k 09:00 ajouter 'tri'
  verifier "ajouter : dans À trier, valide, double kanban.js identique" '[ $code = 0 ] && k 09:01 prochain && echo "$sortie" | grep -qx "TICKET: aucun" && kanban_valide && [ "$(sed "1s/^kanbanRecu(//;\$s/);\$//" project/factory/suivis/kanban.js)" = "$(cat $KJ)" ]'
  k 09:01 prendre 1; verifier "un ticket à trier ne se prend pas" '[ $code = 2 ] && echo "$sortie" | grep -q "pas dans « Prêt »"'
  k 09:01 ajouter "  "; verifier "demande vide refusée" '[ $code = 2 ]'
  lancer "$X/kanban.sh" servir; U=$(echo "$sortie" | sed -n 's/^PAGE: \(.*\)\/projet.html$/\1/p')
  PIDK=$(curl -s -m 5 "$U/api/etat" | sed 's/.*"pid":\([0-9]*\).*/\1/'); trap 'kill $PIDK 2>/dev/null; rm -rf "$TMP"' EXIT
  verifier "servir : la page à une adresse locale" '[ $code = 0 ] && curl -s -m 5 "$U/projet.html" | cmp -s - "$X/projet.html"'
  a=$sortie; lancer "$X/kanban.sh" servir; verifier "servir deux fois : même serveur" '[ "$sortie" = "$a" ] && curl -s -m 5 "$U/api/etat" | grep -q "\"pid\":$PIDK"'
  poster() { sortie=$(curl -s -m 5 -w ' %{http_code}' -H "Origin: ${ORIGINE:-$U}" -H 'X-Kanban: 1' --data-raw "$1" "$U/api/kanban"); }
  poster '{"action":"deplacer","id":1,"statut":"prêt"}'; poster '{"action":"creer","type":"livraison","statut":"prêt","local":true}'; poster '{"action":"deplacer","id":2,"statut":"prêt","avant":1}'
  k 09:01 liste; verifier "page : tickets rangés dans l'ordre voulu" '[ "$(echo "$sortie" | sed -n "s/^PRÊT: \(#[0-9]\).*/\1/p" | tr -d "\n")" = "#2#1#3" ] && kanban_valide'
  poster '{"action":"creer","type":"livraison","version":"v1; rm"}'; verifier "version invalide refusée" 'echo "$sortie" | grep -q " 400$"'
  cp $KJ "$TMP/k.json"; ORIGINE=http://exemple.com poster '{"action":"supprimer","id":1}'
  verifier "autre site : refusé, rien d'écrit" 'echo "$sortie" | grep -q " 403$" && cmp -s $KJ "$TMP/k.json" && [ "$(curl -s -m 5 -o /dev/null -w "%{http_code}" -H "Host: exemple.com" "$U/projet.html")" = 403 ]'
  verifier "le reste du projet n'est pas servi" '[ "$(curl -s -m 5 -o /dev/null -w "%{http_code}" "$U/project/factory/plan.md")" = 404 ]'
  sed -i.bak 's/"pret":"[^"]*"/"pret":"2026-01-01T09:02:00Z"/' $KJ
  k 09:10 prendre 2; verifier "prendre : en cours, suivi démarré avec la demande" '[ $code = 0 ] && [ "$(champ commande)" = improve ] && [ "$(champ arguments)" = tri ] && grep -q "\"id\":2,.*\"statut\":\"en-cours\",.*\"pris\":\"2026-01-01T09:10:00Z\",.*\"commande\":\"2026-01-01T09:10:00Z\"" $KJ && kanban_valide'
  k 09:11 prendre 1; verifier "un seul ticket en cours" '[ $code = 2 ] && echo "$sortie" | grep -q "#2 est déjà en cours"'
  poster '{"action":"supprimer","id":2}'; verifier "un ticket en cours ne se modifie pas" 'echo "$sortie" | grep -q " 400$"'
  k 09:12 prochain; verifier "interrompu : repris avant les autres" 'echo "$sortie" | grep -q "^TICKET: #2 .*à reprendre"'
  SUIVI_MAINTENANT=2026-01-01T09:20:00Z "$X/suivi.sh" fin terminé >/dev/null; k 09:20 fait 2
  k 09:21 prochain; verifier "fait : le suivant" 'echo "$sortie" | grep -q "^TICKET: #1 " && echo "$sortie" | grep -qF "DEMANDE: export \"csv\" ; \$HOME \`id\`"'
  k 09:22 prendre 1; verifier "texte du ticket jamais interprété" '[ $code = 0 ] && grep -qF "\"arguments\": \"export \\\"csv\\\" ; \$HOME \`id\`\"" project/factory/suivis/suivi.json'
  SUIVI_MAINTENANT=2026-01-01T09:25:00Z "$X/suivi.sh" fin échec >/dev/null; k 09:25 bloqué 1 "test rouge"
  verifier "bloqué : en tête de À trier avec sa cause" 'grep -q "\"id\":1,.*\"statut\":\"à-trier\",.*\"cause\":\"test rouge\"" $KJ && kanban_valide'
  k 09:26 prochain; verifier "livraison : ses arguments, et le ticket bloqué à confirmer" 'echo "$sortie" | grep -q "^TICKET: #3 · livraison" && echo "$sortie" | grep -qx "ARGUMENTS: local" && echo "$sortie" | grep -q "^À CONFIRMER: #1 .*test rouge"'
  k 09:27 prendre 3; verifier "livraison : suivi de release" '[ $code = 0 ] && [ "$(champ commande)" = release ] && [ "$(champ arguments)" = local ]'
  for i in 1 2 3 4 5 6; do "$X/kanban.sh" ajouter "p$i" >/dev/null & done; wait
  verifier "écritures simultanées : aucune perdue" '[ "$(grep -c "\"texte\":\"p[1-6]\"" $KJ)" = 6 ] && [ "$(grep -o "\"id\":[0-9]*" $KJ | sort -u | wc -l)" = 9 ]'
  kill "$PIDK"; fi
fi

# Faux claude, serveur de la page et aides, pour les blocs qui lancent des sessions.
faux_claude() {
  KJ=project/factory/suivis/kanban.json; mkdir -p "$TMP/bin"; export FAUX_KANBAN="$X/kanban.sh" FAUX_JOURNAL="$TMP/appels"; : >"$FAUX_JOURNAL"
  # Faux claude : note son appel, puis agit selon la demande lue sur son entrée ; pose ses questions par le vrai relais (_mcp).
  cat >"$TMP/bin/claude" <<'J'
#!/usr/bin/env node
const { spawn, spawnSync } = require("node:child_process"), fs = require("node:fs"), a = process.argv.slice(2), v = o => a[a.indexOf(o) + 1];
const texte = fs.readFileSync(0, "utf8"), reprise = a.includes("--resume"), consigne = v("--append-system-prompt"), n = /ticket #(\d+)/.exec(consigne)[1];
fs.appendFileSync(process.env.FAUX_JOURNAL, [n, reprise ? "reprise" : "neuve", reprise ? v("--resume") : v("--session-id"), v("--permission-mode"), process.env.CLAUDE_CODE_SESSION_ID || "-", /s'est interrompue/.test(consigne) ? "suite" : "début", texte.split("\n")[0]].join("|") + "\n");
const verdict = (...x) => { const r = spawnSync("bash", [process.env.FAUX_KANBAN, ...x], { encoding: "utf8" }); if (r.status) { console.error(r.stderr); process.exit(3); } };
const finir = () => console.log(JSON.stringify({ result: "ok", is_error: false }));
const demander = args => new Promise(ok => {
  const c = JSON.parse(v("--mcp-config")).mcpServers.kanban, p = spawn(c.command, c.args, { stdio: ["pipe", "pipe", "inherit"] });
  p.stdout.on("data", x => { ok(JSON.parse(JSON.parse(x).result.content[0].text)); p.stdin.end(); });
  p.stdin.write(JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: "demander", arguments: args } }) + "\n");
});
(async () => {
  if (/coupée/.test(texte)) { console.log(JSON.stringify({ result: "limite d'usage atteinte", is_error: true })); process.exit(1); }
  if (/ratée/.test(texte)) { verdict("bloqué", n, "test rouge"); return finir(); }
  if (/muette|sans verdict/.test(texte)) return finir(); // sans verdict
  if (/question/.test(texte)) {
    const r = await demander({ tool_name: "AskUserQuestion", input: { questions: [{ question: "Quelle couleur ?", header: "Couleur", multiSelect: false, options: [{ label: "Rouge", description: "" }] }] } });
    const b = await demander({ tool_name: "Bash", input: { command: "rm x" } });
    const triche = spawnSync("bash", [process.env.FAUX_KANBAN, "soumettre", "livraison"]).status;
    fs.writeFileSync(process.env.FAUX_JOURNAL + ".reponses", triche + "|" + r.updatedInput.answers["Quelle couleur ?"] + "|" + b.behavior + "|" + b.message);
  }
  verdict("fait", n); finir();
})();
J
  chmod +x "$TMP/bin/claude"
  k() { lancer env PATH="$TMP/bin:$PATH" CLAUDE_CODE_SESSION_ID=orchestrateur "$X/kanban.sh" "$@"; }
  colonnes() { sed -n 's/.*"id":\([0-9]*\),.*"statut":"\([^"]*\)".*/\1:\2/p' $KJ | sort | tr '\n' ' '; }
  k servir; U=$(echo "$sortie" | sed -n 's/^PAGE: \(.*\)\/projet.html$/\1/p')
  PIDK=$(curl -s -m 5 "$U/api/etat" | sed 's/.*"pid":\([0-9]*\).*/\1/'); trap 'kill $PIDK $PIDT 2>/dev/null; rm -rf "$TMP"' EXIT; PIDT=
  poster() { sortie=$(curl -s -m 5 -w ' %{http_code}' -H "Origin: $U" -H 'X-Kanban: 1' --data-raw "$1" "$U/api/kanban"); }
  pret() { poster "{\"action\":\"creer\",\"statut\":\"prêt\",\"texte\":\"$1\"}"; }
  jusqua() { for _ in $(seq 60); do eval "$1" && return 0; sleep 0.1; done; return 1; }
}

if hors_suite sessions; then
  if ! command -v node >/dev/null; then echo "  (Node absent : sessions du kanban non testées)"; else projet ks; sed -i.bak "s/^Statut: à-faire/Statut: fait/" project/factory/plan.md
  faux_claude
  pret "-tri"; pret "filtre"; poster '{"action":"creer","type":"livraison","statut":"prêt","local":true}'; k traiter une-fois
  verifier "colonne vidée : tous faits, code 0" '[ $code = 0 ] && echo "$sortie" | grep -q "^FIN: .*3 ticket" && [ "$(colonnes)" = "1:fait 2:fait 3:fait " ]'
  verifier "une session neuve par ticket, dans l'ordre, sans celle de l'orchestrateur" '[ "$(cut -d"|" -f1,2,4- "$FAUX_JOURNAL" | tr "\n" ";")" = "1|neuve|auto|-|début|/factory:improve -tri;2|neuve|auto|-|début|/factory:improve filtre;3|neuve|auto|-|début|/factory:release local;" ] && [ "$(cut -d"|" -f3 "$FAUX_JOURNAL" | sort -u | wc -l)" = 3 ]'
  verifier "le ticket garde sa session" 'grep -q "\"session\":\"$(sed -n 1p "$FAUX_JOURNAL" | cut -d"|" -f3)\"" $KJ'

  : >"$FAUX_JOURNAL"; pret "ratée"; pret "après"; k traiter une-fois
  verifier "ticket non réalisé : arrêt, le suivant n'est pas pris" '[ $code = 1 ] && echo "$sortie" | grep -q "^ARRÊT: #4 non réalisé : test rouge" && [ "$(colonnes)" = "1:fait 2:fait 3:fait 4:à-trier 5:prêt " ] && [ "$(wc -l <"$FAUX_JOURNAL")" -eq 1 ]'
  k traiter acceptEdits une-fois; verifier "relancé : reprend au suivant, dans le mode demandé" '[ $code = 0 ] && tail -1 "$FAUX_JOURNAL" | grep -q "^5|neuve|.*|acceptEdits|"'

  : >"$FAUX_JOURNAL"; pret "muette"; k traiter une-fois
  verifier "sans verdict : la même session relancée une fois, puis arrêt" '[ $code = 1 ] && echo "$sortie" | grep -q "^ARRÊT: #6 interrompu : session terminée sans verdict" && [ "$(cut -d"|" -f2 "$FAUX_JOURNAL" | tr "\n" " ")" = "neuve reprise " ] && [ "$(cut -d"|" -f3 "$FAUX_JOURNAL" | sort -u | wc -l)" = 1 ]'
  "$X/kanban.sh" bloqué 6 "abandon" >/dev/null; : >"$FAUX_JOURNAL"; pret "coupée"; k traiter une-fois
  verifier "session coupée : arrêt, ticket en cours avec sa cause" '[ $code = 1 ] && echo "$sortie" | grep -q "^ARRÊT: #7 interrompu : limite d.usage atteinte" && grep -q "\"id\":7,.*\"statut\":\"en-cours\",.*\"cause\":\"limite" $KJ'
  sed -i.bak 's/"texte":"coupée"/"texte":"rétablie"/' $KJ; k traiter une-fois
  verifier "puis repris le premier, dans une session neuve" '[ $code = 0 ] && tail -1 "$FAUX_JOURNAL" | grep -q "^7|neuve|.*|suite|"'

  pret "question"; PATH="$TMP/bin:$PATH" "$X/kanban.sh" traiter une-fois >"$TMP/traiter" 2>&1 & PIDT=$!
  lancer "$X/kanban.sh" attendre; verifier "question : signalée à l'orchestrateur" 'echo "$sortie" | grep -qx "QUESTION: #8 · Quelle couleur ?"'
  k traiter une-fois; verifier "un seul traitement à la fois" '[ $code = 2 ] && echo "$sortie" | grep -q "déjà en cours"'
  q() { sed -n 's/^ *"id": "\([^"]*\)",*$/\1/p' $KJ; }
  Q=$(q); poster "{\"action\":\"repondre\",\"question\":\"$Q\",\"reponses\":{}}"; verifier "réponse incomplète refusée" 'echo "$sortie" | grep -q " 400$" && [ "$(q)" = "$Q" ]'
  poster "{\"action\":\"repondre\",\"question\":\"$Q\",\"reponses\":{\"Quelle couleur ?\":\"plutôt vert\"}}"
  jusqua '[ -n "$(q)" ] && [ "$(q)" != "$Q" ]'; lancer "$X/kanban.sh" attendre
  verifier "autorisation : signalée à son tour" 'echo "$sortie" | grep -qx "QUESTION: #8 · autoriser Bash ?"'
  poster "{\"action\":\"repondre\",\"question\":\"$(q)\",\"accord\":false,\"message\":\"trop risqué\"}"
  wait $PIDT; code=$?; PIDT=; sortie=$(cat "$TMP/traiter")
  verifier "réponses reçues par la session, ticket fait" '[ $code = 0 ] && [ "$(cat "$FAUX_JOURNAL.reponses")" = "2|plutôt vert|deny|Refusé par l'"'"'humain : trop risqué" ] && grep -q "\"id\":8,.*\"statut\":\"fait\"" $KJ && [ -z "$(q)" ]'
  lancer "$X/kanban.sh" attendre; verifier "attendre : dit l'arrêt" '[ "$sortie" = "TRAITEMENT: arrêté" ]'
  if python3 -c 'import jsonschema' 2>/dev/null; then verifier "kanban au schéma" 'python3 -c "import json, jsonschema, sys; jsonschema.Draft202012Validator(json.load(open(sys.argv[2]))).validate(json.load(open(sys.argv[1])))" $KJ "$R/schemas/kanban.schema.json"'; fi
  soumettre() { sortie=$(printf '%s' "$1" | "$X/kanban.sh" soumettre "$2" 2>&1); code=$?; }
  soumettre 'l'"'"'export "csv" ; $HOME `id`' prêt; k liste
  verifier "soumettre : à la fin de Prêt, texte intact" '[ $code = 0 ] && echo "$sortie" | grep -qF "PRÊT: #9 L'"'"'export \"csv\" ; \$HOME \`id\`"'
  soumettre "livraison gratuite" à-trier; verifier "soumettre : à trier, une demande même si elle parle de livraison" '[ $code = 0 ] && echo "$sortie" | grep -qx "TICKET: #10 · demande · à-trier" && echo "$sortie" | grep -qx "TRAITEMENT: arrêté"'
  k soumettre livraison minor local; verifier "soumettre une livraison : ses arguments et sa place" '[ $code = 0 ] && echo "$sortie" | grep -qx "TICKET: #11 · livraison · prêt" && echo "$sortie" | grep -qx "ARGUMENTS: minor local" && echo "$sortie" | grep -q "^PLACE: 2 "'
  cp $KJ "$TMP/k.json"; soumettre "" prêt; a=$code; k soumettre livraison v1 v2; b=$code; k soumettre livraison toto
  verifier "soumettre : vide ou arguments faux, rien d'écrit" '[ $a$b$code = 222 ] && cmp -s $KJ "$TMP/k.json"'
  mkdir "$TMP/ailleurs"; (cd "$TMP/ailleurs" && echo x | "$X/kanban.sh" soumettre prêt >/dev/null 2>&1); code=$?; verifier "soumettre hors d'un projet : refusé, rien de créé" '[ $code = 2 ] && [ -z "$(ls -A "$TMP/ailleurs")" ]'
  for i in 9 11; do poster "{\"action\":\"supprimer\",\"id\":$i}"; done
  mkdir -p project/factory/maquettes; echo '<p>x' >project/factory/maquettes/a.html; ln -s "$P/project/factory/plan.md" project/factory/maquettes/b.html
  verifier "maquettes servies, isolées ; rien en dehors" 'curl -s -m 5 -D - "$U/project/factory/maquettes/a.html" | grep -qi "^content-security-policy: sandbox" && for f in b.html ..%2fplan.md ../plan.md; do [ "$(curl -s -m 5 --path-as-is -o /dev/null -w "%{http_code}" "$U/project/factory/maquettes/$f")" = 404 ] || false; done'
  # Mêmes questions, répondues depuis une session.
  pret "question"; PATH="$TMP/bin:$PATH" "$X/kanban.sh" traiter une-fois >"$TMP/traiter" 2>&1 & PIDT=$!
  repondre() { sortie=$(printf '%s' "$2" | "$X/kanban.sh" repondre "$1" ${3:-} 2>&1); code=$?; }
  jusqua '[ -n "$(q)" ]'; Q=$(q); lancer "$X/kanban.sh" questions
  verifier "questions : en entier, avec les options" 'echo "$sortie" | grep -q "\"id\":\"$Q\".*\"label\":\"Rouge\""'
  repondre "$Q" "" ; a=$code; repondre "$Q" "" autoriser; verifier "réponse vide ou autorisation pour une question : refusée" '[ $a$code = 22 ] && [ "$(q)" = "$Q" ]'
  sortie=$(echo Rouge | KANBAN_TICKET=9 "$X/kanban.sh" repondre "$Q" 2>&1); code=$?; verifier "une session de ticket ne répond pas à sa place" '[ $code = 2 ] && [ "$(q)" = "$Q" ]'
  repondre "$Q" 'Rouge. Précisions : "foncé" $x'; a=$code; jusqua '[ -n "$(q)" ] && [ "$(q)" != "$Q" ]'
  repondre "$Q" "Rouge"; verifier "déjà répondue : dit" '[ $a = 0 ] && [ $code = 2 ] && echo "$sortie" | grep -q "attend plus de réponse"'
  repondre "$(q)" "" refuser; wait $PIDT; code=$?; PIDT=
  verifier "réponses de la session reçues par le ticket" '[ $code = 0 ] && [ "$(cat "$FAUX_JOURNAL.reponses")" = "2|Rouge. Précisions : \"foncé\" \$x|deny|Refusé par l'"'"'humain." ]'
  echo z >demo/sale; pret "sale"; k prendre 13; k fait 13; verifier "travail non commité : pas « fait »" '[ $code = 2 ] && echo "$sortie" | grep -q "non commitées"'
  kill "$PIDK"; fi
fi

if hors_suite revues; then
  if ! command -v node >/dev/null; then echo "  (Node absent : revues non testées)"; else projet kr; sed -i.bak "s/^Statut: à-faire/Statut: fait/" project/factory/plan.md
  faux_claude; mkdir -p project/reviews
  revue() { # fichier, verdict, constats critiques, constats majeurs
    { printf '# Revue — Essai (v0.1.0)\nDate: 2026-01-0%s · Produit: demo · Commit: abc · Périmètre: dépôt entier\nVerdict: %s\n\n## Synthèse\nBref.\n\n## Constats\n' "$5" "$2"
      for s in "Critique:$3" "Majeure:$4"; do printf '### %s\n| ID | Aspect | Constat | Preuve | Évolution recommandée | Effort (S/M/L) |\n|---|---|---|---|---|---|\n' "${s%%:*}"
        for i in ${s#*:}; do printf '| %s | Sécurité | **Défaut %s.** Avec `a \\| b` et <b>$HOME</b>. | `x.js:1` | Corriger %s. | S |\n' "$i" "$i" "$i"; done; done
      printf '\n## Points solides\nTout.\n'; } >"project/reviews/$1"; }
  export -f revue
  sed -i.bak 's|^  verdict("fait", n); finir();|  if (/factory:(review\|security)/.test(texte)) { spawnSync("bash", ["-c", process.env.FAUX_REVUE]); verdict("rapport", "project/reviews/r.md"); }\n&|' "$TMP/bin/claude"
  r() { node -e 'const r=JSON.parse(require("fs").readFileSync("project/factory/suivis/revues.json"));console.log(eval(process.argv[1]))' "$1"; }
  tk() { node -e 'const t=JSON.parse(require("fs").readFileSync(process.argv[1])).tickets;console.log(eval(process.argv[2]))' $KJ "$1"; }
  k soumettre audit; a=$sortie; k soumettre revue; b=$sortie; k soumettre revue v0.1.0; c=$code; k soumettre revue v9.9.9; d=$code; k soumettre audit partout
  verifier "tickets de revue et d'audit : périmètre par défaut, version vérifiée" '[ $c$d$code = 022 ] && echo "$a" | grep -qx "PÉRIMÈTRE: tout le projet" && echo "$b" | grep -qx "PÉRIMÈTRE: ce qui n.est pas livré"'
  poster '{"action":"supprimer","id":3}'; k soumettre livraison; poster '{"action":"creer","texte":"idée"}'
  export FAUX_REVUE='revue r.md "à corriger avant livraison" "R-01 R-02" "R-03" 1'; k traiter une-fois
  verifier "chacun lance sa commande, avec son périmètre" '[ $code = 0 ] && [ "$(cut -d"|" -f1,7 "$FAUX_JOURNAL" | paste -sd";")" = "1|/factory:security dépôt entier;2|/factory:review dépôt entier" ] && [ "$(tk "t.filter(x=>x.rapport===\"r.md\"&&x.statut===\"fait\").length")" = 2 ]'
  verifier "à corriger : la livraison revient dans À trier, après un ticket par constat critique" '[ "$(tk "t.filter(x=>x.statut===\"à-trier\").map(x=>x.id+(x.constat?x.constat.id:x.type)).join()")" = "6R-01,7R-02,4livraison,5demande" ] && [ "$(tk "t.find(x=>x.id===4).cause")" = "Revue : à corriger avant livraison, #6, #7 d'"'"'abord" ]'
  verifier "constat : ticket rempli, texte gardé tel quel" '[ "$(tk "t.find(x=>x.id===6).titre")" = "Défaut R-01" ] && tk "t.find(x=>x.id===6).texte" | grep -qF "Avec \`a | b\` et <b>\$HOME</b>." && tk "t.find(x=>x.id===6).texte" | grep -qF "Solution proposée : Corriger R-01."'
  if python3 -c 'import jsonschema' 2>/dev/null; then verifier "kanban au schéma" 'python3 -c "import json, jsonschema, sys; jsonschema.Draft202012Validator(json.load(open(sys.argv[2]))).validate(json.load(open(sys.argv[1])))" $KJ "$R/schemas/kanban.schema.json"'; fi
  k rapport project/reviews/r.md; verifier "même rapport enregistré deux fois : pas de doublon" '[ $code = 0 ] && [ "$(tk "t.length")" = 6 ]'
  poster '{"action":"constats","rapport":"r.md"}'; a=$sortie; poster '{"action":"constats","rapport":"r.md"}'
  verifier "page : tickets des constats critiques et majeurs, une seule fois" 'echo "$a" | grep -q " 200$" && echo "$sortie" | grep -q " 400$" && [ "$(tk "t.filter(x=>x.constat).map(x=>x.constat.id+x.constat.bloquant).join()")" = "R-01true,R-02true,R-03false" ]'
  poster '{"action":"creer","texte":"x","constat":{"rapport":"../factory/plan.md","id":"R-01"}}'; verifier "constat inconnu refusé" 'echo "$sortie" | grep -q " 400$"'
  poster '{"action":"deplacer","id":4,"statut":"prêt"}'; k prochain; verifier "livraison remise avant ses corrections : à confirmer" 'echo "$sortie" | grep -q "^À CONFIRMER: #6 .*R-01" && ! echo "$sortie" | grep -q "#8"'
  revue r2.md "à corriger avant livraison" "" "R-01" 2; revue r3.md "livrable avec réserves" "" "R-01" 3; n=$(tk "t.length"); k rapport r3.md; a=$(tk "t.length"); k rapport r2.md
  verifier "livrable avec réserves : rien ne bouge ; à corriger sans critique : les majeurs" '[ "$n" = "$a" ] && echo "$sortie" | grep -q "^LIVRAISON REPORTÉE: #4 " && [ "$(tk "t.filter(x=>x.constat?.rapport===\"r2.md\").length")" = 1 ]'
  printf '# Notes\nTexte libre.\n' >project/reviews/notes.md; k rapport notes.md
  verifier "forme inattendue : refusée comme rapport, montrée en texte" '[ $code = 2 ] && curl -s -m 5 "$U/project/factory/suivis/revues.json" >"$TMP/r.json" && cmp -s "$TMP/r.json" project/factory/suivis/revues.json && [ "$(r "r.map(x=>x.fichier+x.type).join()")" = "r3.mdrevue,r2.mdrevue,r.mdrevue,notes.mdautre" ]'
  k soumettre revue; n=$(echo "$sortie" | sed -n 's/^TICKET: #\([0-9]*\).*/\1/p'); k prendre "$n"; k fait "$n"; verifier "revue sans rapport : pas « fait »" '[ $code = 2 ] && echo "$sortie" | grep -q "pas de rapport"'
  kill "$PIDK"; fi
fi

if hors_suite veille; then
  if ! command -v node >/dev/null; then echo "  (Node absent : surveillance du kanban non testée)"; else projet kv; sed -i.bak "s/^Statut: à-faire/Statut: fait/" project/factory/plan.md
  faux_claude
  # Surveillance continue : les tickets démarrent dès qu'ils sont dans « Prêt », sans relance.
  att() { lancer timeout 20 "$X/kanban.sh" attendre; }
  k reprendre; verifier "reprendre sans surveillance : refusé" '[ $code = 2 ]'
  : >"$FAUX_JOURNAL"; PATH="$TMP/bin:$PATH" KANBAN_DELAI=3 "$X/kanban.sh" traiter >"$TMP/traiter" 2>&1 & PIDT=$!
  jusqua '[ -e project/factory/suivis/.traiter ]'; poster '{"action":"creer","texte":"idée"}'; pret "veille"; sleep 1
  verifier "surveillance : le ticket laissé un moment dans Prêt avant d'être pris" 'kill -0 $PIDT && [ ! -s "$FAUX_JOURNAL" ]'
  att; s=$sortie; echo "$s" | grep -q "^FAIT:" || { att; s="$s
$sortie"; }; sortie=$s
  verifier "surveillance : ticket créé en route pris seul et signalé ; À trier laissé" 'echo "$s" | grep -q "^PRIS: #2 Veille" && echo "$s" | grep -q "^FAIT: #2 .*reste 0" && kill -0 $PIDT && [ "$(cut -d"|" -f1 "$FAUX_JOURNAL")" = 2 ]'
  jusqua_ev() { s=; for _ in 1 2 3 4 5; do att; s="$s$sortie
"; echo "$s" | grep -q "$1" && break; done; sortie=$s; }
  pret "ratée"; pret "ensuite"; jusqua_ev "^PAUSE:"; sleep 1.5
  verifier "échec : pause signalée, le suivant attend, la surveillance reste" 'echo "$s" | grep -q "^PAUSE: #3 non réalisé : test rouge" && kill -0 $PIDT && grep -q "\"id\":4,.*\"statut\":\"prêt\"" $KJ'
  k reprendre; a=$code; jusqua_ev "^FAIT:"; verifier "reprendre : le suivant est pris" '[ $a = 0 ] && echo "$s" | grep -q "^FAIT: #4 "'
  pret "ratée"; jusqua_ev "^PAUSE:"; pret "nouveau"; jusqua_ev "^FAIT:"; verifier "pause levée par un ticket mis dans Prêt" 'echo "$s" | grep -q "^FAIT: #6 "'
  "$X/suivi.sh" début improve ailleurs >/dev/null; pret "patient"; jusqua_ev "^ATTENTE:"
  verifier "autre commande en cours : le ticket attend, et c'est dit" 'echo "$s" | grep -q "^ATTENTE: #7 pas commencé : la commande improve" && grep -q "\"id\":7,.*\"statut\":\"prêt\"" $KJ'
  "$X/suivi.sh" fin terminé >/dev/null; jusqua_ev "^FAIT:"; verifier "commande finie : le ticket part seul" 'echo "$s" | grep -q "^FAIT: #7 "'
  echo z >demo/sale; pret "bloqué par le code"; jusqua_ev "^ATTENTE:"; verifier "code non commité : le ticket attend" 'echo "$s" | grep -q "^ATTENTE: #8 .*non commitées"'
  kill $PIDT; wait $PIDT 2>/dev/null; PIDT=; att; verifier "surveillance arrêtée : dit, et plus rien ne tourne" 'echo "$sortie" | grep -qx "TRAITEMENT: arrêté" && [ ! -e project/factory/suivis/.traiter ]'
  kill "$PIDK"; fi
fi

if hors_suite titres; then
  if ! command -v node >/dev/null; then echo "  (Node absent : titres non testés)"; else projet kt; unset KANBAN_SANS_TITRE
  KJ=project/factory/suivis/kanban.json; mkdir -p "$TMP/bin"
  cat >"$TMP/bin/claude" <<'J'
#!/usr/bin/env bash
t=$(cat); echo x >>"${0%/*}/appels"
case $t in *panne*) exit 1;; *bavard*) printf 'x%.0s' $(seq 200);; *) echo "« trier la liste $(printf '%s' "$t" | grep -c autrement) ». ";; esac
J
  chmod +x "$TMP/bin/claude"; : >"$TMP/bin/appels"; export PATH="$TMP/bin:$PATH"
  long="quand je clique sur la date, rien ne se passe, trie du plus récent au plus ancien"
  s() { sortie=$(printf '%s' "$2" | "$X/kanban.sh" soumettre $1 2>&1); code=$?; }
  titre() { node -e 'const t=JSON.parse(require("fs").readFileSync(process.argv[1])).tickets.find(t=>t.id==process.argv[2]);console.log(t.titre+"|"+t.titre_auto)' $KJ "$1"; }
  jusqua() { for _ in $(seq 60); do eval "$1" && return 0; sleep 0.1; done; return 1; }
  s prêt "$long"; verifier "titre trouvé d'après la demande, nettoyé" '[ $code = 0 ] && echo "$sortie" | grep -q "^TITRE: en préparation" && jusqua "[ \"\$(titre 1)\" = \"Trier la liste 0|true\" ]"'
  s prêt 'corrige l'"'"'export "csv".'; s "prêt titre" "Mon titre
$long"; verifier "demande courte ou titre donné : aucun appel" '[ "$(titre 2)" = "Corrige l'"'"'export \"csv\"|true" ] && [ "$(titre 3)" = "Mon titre|false" ] && grep -q "\"id\":3,.*\"texte\":\"$long\"" $KJ && [ "$(wc -l <"$TMP/bin/appels")" -eq 1 ]'
  s "prêt titre" "sans demande"; a=$code; s "prêt titre" "$(printf 'x%.0s' $(seq 81))
y"; verifier "titre seul ou trop long : refusé" '[ $a$code = 22 ]'
  s prêt "bavard, $long"; s prêt "panne, $long"; jusqua '[ "$(wc -l <"$TMP/bin/appels")" -eq 3 ]'; sleep 0.3
  verifier "réponse trop longue ou panne : sans titre, le ticket reste" '[ "$(titre 4)$(titre 5)" = "null|truenull|true" ]'
  lancer "$X/kanban.sh" servir; U=$(echo "$sortie" | sed -n 's/^PAGE: \(.*\)\/projet.html$/\1/p')
  PIDK=$(curl -s -m 5 "$U/api/etat" | sed 's/.*"pid":\([0-9]*\).*/\1/'); trap 'kill $PIDK 2>/dev/null; rm -rf "$TMP"' EXIT
  verifier "servir : réessaie ceux qui n'en ont pas" 'jusqua "[ \"\$(wc -l <\"$TMP/bin/appels\")\" -eq 5 ]"'
  poster() { sortie=$(curl -s -m 5 -w ' %{http_code}' -H "Origin: $U" -H 'X-Kanban: 1' --data-raw "$1" "$U/api/kanban"); }
  poster "{\"action\":\"modifier\",\"id\":1,\"titre\":\"Trier la liste 0\",\"texte\":\"autrement : $long\"}"; poster "{\"action\":\"modifier\",\"id\":3,\"titre\":\"Mon titre\",\"texte\":\"autrement : $long\"}"
  verifier "demande changée : titre trouvé refait, titre donné gardé" 'jusqua "[ \"\$(titre 1)\" = \"Trier la liste 1|true\" ]" && [ "$(titre 3)" = "Mon titre|false" ]'
  poster "{\"action\":\"modifier\",\"id\":3,\"titre\":\"\",\"texte\":\"$long\"}"; verifier "titre vidé : trouvé à la place" 'jusqua "[ \"\$(titre 3)\" = \"Trier la liste 0|true\" ]"'
  if python3 -c 'import jsonschema' 2>/dev/null; then verifier "kanban au schéma" 'python3 -c "import json, jsonschema, sys; jsonschema.Draft202012Validator(json.load(open(sys.argv[2]))).validate(json.load(open(sys.argv[1])))" $KJ "$R/schemas/kanban.schema.json"'; fi
  kill "$PIDK"; fi
fi

if t contrastes; then
  lancer "$X/contrastes.sh" '#000:#fff' '#777777:#ffffff:grand'
  verifier "ratios calculés" '[ $code = 0 ] && echo "$sortie" | grep -q "21,00:1 AA ok" && echo "$sortie" | grep -q "4,48:1 AA ok (seuil 3:1)"'
  lancer "$X/contrastes.sh" '#777777:#ffffff'
  verifier "sous le seuil : code 1" '[ $code = 1 ] && echo "$sortie" | grep -q "SOUS LE SEUIL"'
fi

if t maquette; then
  printf '<!doctype html><html lang="fr"><body style="margin:0"><div style="width:1500px">x</div></body></html>' >"$TMP/m.html"
  lancer "$X/rendre-maquette.sh" "$TMP/m.html" "$TMP/m.png" 390x844
  if [ $code = 2 ]; then echo "  (Playwright absent : rendu non testé)"
  else verifier "rendu et débordement" '[ $code = 0 ] && [ -s "$TMP/m.png" ] && echo "$sortie" | grep -q "DÉBORDEMENT HORIZONTAL: 1110 px"'
    printf '<!doctype html><html lang="fr"><body>y</body></html>' >"$TMP/n.html"
    lancer "$X/rendre-maquette.sh" "$TMP/m.html" "$TMP/m2.png" + "$TMP/n.html" "$TMP/n.png" 1280x800 sombre
    verifier "deux pages en un appel : une ligne RENDU: chacune, débordement de la seule première" '[ $code = 0 ] && [ -s "$TMP/m2.png" ] && [ -s "$TMP/n.png" ] && [ "$(echo "$sortie" | grep -c "^RENDU: ")" = 2 ] && echo "$sortie" | grep -q "n.png (1280x800, sombre" && [ "$(echo "$sortie" | grep -c "DÉBORDEMENT")" = 1 ]'; fi
  lancer "$X/rendre-maquette.sh" "$TMP/m.html" "$TMP/m3.png" + "$TMP/absente.html" "$TMP/a.png"
  verifier "page manquante dans le 2e groupe : code 2, rien de rendu" '[ $code = 2 ] && echo "$sortie" | grep -q "page introuvable : $TMP/absente.html" && [ ! -e "$TMP/m3.png" ]'
  lancer "$X/rendre-maquette.sh" "$TMP/m.html" "$TMP/m3.png" +
  verifier "« + » final sans page : code 2" '[ $code = 2 ] && echo "$sortie" | grep -q "page introuvable"'
fi

echo "$ok réussis, $ko échoués"
[ $ko = 0 ]
