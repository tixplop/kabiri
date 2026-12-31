#!/usr/bin/env bash
# Tests des scripts de la factory, sur un faux projet créé dans un dossier temporaire.
# Usage : bash tests/run.sh             tous les blocs, chacun dans son processus, au plus un par cœur (TESTS_SIMULTANES=<n>)
#         bash tests/run.sh <motif>     seulement les blocs dont le nom contient le motif, à la suite
#         bash tests/run.sh =<nom>      seulement ce bloc
# Un bloc : « if t <nom>; then … fi », sans dépendance envers un autre bloc.
R=$(cd "$(dirname "$0")/.." && pwd)
X=$R/plugin/scripts
ok=0 ko=0
# Les scripts appellent le Kabiri testé, jamais le KABIRI_PROGRAMME reçu : celui de scripts.rs (KABIRI_TESTE),
# sinon compilé ici, une fois pour tous les blocs.
if [ -z "${KABIRI_TESTE:-}" ]; then
  (cd "$R/.." && cargo build --quiet) || exit 1
  KABIRI_TESTE=$R/../target/debug/kabiri
fi
export KABIRI_TESTE KABIRI_PROGRAMME="$KABIRI_TESTE"
unset KABIRI_PROJET KABIRI_TESTS # ceux d'une session qui lance les tests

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
# releve <journal> <texte> [option] : lancée jusqu'à son relevé contenant <texte> dans suivi.json ; sa sortie dans $sortie.
releve() {
  env SURVEILLANCE_PAS=0.01 timeout 3 "$X/surveillance.sh" "$1" "${@:3}" >"$TMP/releve" 2>&1 & p=$!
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
# Marque le faux projet comme pris en charge.
adopter() { sed -i '1a Origine: code existant' .kabiri/factory/plan.md; }
# Projet existant, jamais géré : ni .kabiri/ ni tag. t.sh écrit la commande lancée dans .trace et échoue si
# le fichier ECHEC contient son nom.
projet_existant() {
  P=$TMP/$1; rm -rf "$P"; mkdir -p "$P/src"; cd "$P" || exit 1
  git init -q && git config user.email t@t && git config user.name t
  printf '%s\n' 'echo "$*" >> .trace; echo "lancé : $*"; ! grep -qx "$1" ECHEC 2>/dev/null' >t.sh
  printf '%s\n' .trace ECHEC >.gitignore; echo a >src/a.txt; git add -A && git commit -qm init
}
# repere [<commande install>] [<commande test>] : les fichiers du repérage d'une prise en charge.
repere() {
  mkdir -p .kabiri/factory; echo '*' >.kabiri/.gitignore; : >.kabiri/factory/decisions.md
  printf '%s\n' 'Produit: demo' 'Origine: code existant' '' '## Commandes' \
    "- install: ${1:-timeout -k 10 60 sh t.sh installer}" \
    "- test: ${2:-rm -rf .test-data && mkdir .test-data && TMPDIR=\$PWD/.test-data timeout -k 10 60 sh t.sh tout}" \
    '- lint: timeout -k 10 60 true' '- Limite données de test: 3 Go' '' '## Tâches' >.kabiri/factory/plan.md
}
# exigences : les fichiers conformes de l'étape des exigences (une REQ, deux critères).
exigences() {
  printf '%s\n' 'Interface: cli' '' '### REQ-001 — saluer' 'Statut: active' 'Source: src/a.txt' \
    '- AC-001-1: salue' '- AC-001-2: rend 0' >.kabiri/factory/spec.md
  printf '%s\n' '# Archive du plan' '' '### T-001 — Existant pris en charge' 'Statut: fait' 'REQ: REQ-001' \
    'Tests: AC-001-1 testé (tests/x) · AC-001-2 sans test' >.kabiri/factory/plan-archive.md
  echo 'Préparer : CARTE.md, .test-data/, .gitignore, limite de temps, JUnit et duplication.' >.kabiri/factory/preparation.md
}
# depot_distant : un dépôt nu local, origin du projet courant, avec sa branche.
depot_distant() {
  git init -q --bare "$P.git" && git remote add origin "$P.git" && git push -q origin HEAD 2>/dev/null
}

t() { case "$FILTRE" in "=$1") ;; =*) return 1 ;; *) case "$1" in *"$FILTRE"*) ;; *) return 1 ;; esac ;; esac; echo "· $1"; }
FILTRE=$1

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

# Limite du test de tâche (REQ-102) : t.sh rend le code, la sortie et le rapport JUnit posés par le bloc ; un
# faux timeout note les limites sans attendre. Les vraies coupures (1 s) ne sont qu'à la fin.
if t test-tache-limite; then projet tl
  cat >t.sh <<'S'
echo "$*" >>.trace; mkdir -p .test-data/junit
[ ! -f R-$1 ] || cp R-$1 .test-data/junit/r.xml
[ ! -f SORTIE-$1 ] || cat SORTIE-$1
[ ! -f DORT-$1 ] || . ./DORT-$1
exit $(cat CODE-$1 2>/dev/null || echo 0)
S
  printf '%s\n' .limites 'CODE-*' 'SORTIE-*' 'R-*' 'DORT-*' >>.gitignore; git add -A; git commit -qm t
  mkdir "$TMP/bin"; printf '#!/bin/sh\necho "$3" >>.limites; shift 3; exec "$@"\n' >"$TMP/bin/timeout"; chmod +x "$TMP/bin/timeout"
  vrai_path=$PATH; export PATH="$TMP/bin:$PATH"
  L=.kabiri/factory/last-test.log; D=.kabiri/factory/durees/taches.tsv
  # neuf : un diff et un état neufs. tt [options…] : repart sans trace, puis lance.
  neuf() { rm -rf CODE-* SORTIE-* R-* DORT-* .kabiri/factory/durees; git add -A; git commit -qm n --allow-empty; echo x >>web/b.ts; }
  tt() { : >.trace; : >.limites; lancer "$X/test-tache.sh" "$@"; }
  limites() { paste -sd" " .limites; }
  dit() { printf '%s\n' "$sortie" | grep -q -- "$1"; }
  refusee() { [ $code = 3 ] && dit "RELANCE REFUSÉE" && [ ! -s .trace ]; }

  neuf; tt --limite 100
  verifier "REQ102_AC1 --limite porte la limite à <s>" '[ $code = 0 ] && [ "$(limites)" = 100 ]'
  neuf; tt --limite 5
  verifier "REQ102_AC1 jamais abaissée" '[ $code = 0 ] && [ "$(limites)" = 60 ]'
  neuf; echo y >>srv/a.rs; tt --limite 90 --integ srv/a.rs --e2e e2e/p.spec.ts
  verifier "REQ102_AC1 chaque commande, avec --integ et --e2e" '[ $code = 0 ] && [ "$(limites)" = "90 90 90" ] && [ "$(paste -sd"|" .trace)" = "serveur srv/a.rs|web|e2e e2e/p.spec.ts" ]'
  for v in abc -5 1.5 ""; do
    tt --limite "$v"
    verifier "REQ102_AC1 valeur « $v » refusée" '[ $code = 2 ] && dit "^ERREUR: --limite" && [ ! -s .trace ]'
  done
  tt --accord
  verifier "REQ102_AC1 --accord sans --limite refusée" '[ $code = 2 ] && dit "^ERREUR: --accord" && [ ! -s .trace ]'

  # Coupure sans échec : une relance, puis l accord de l humain pour chacune des suivantes.
  neuf; echo 124 >CODE-web; tt
  verifier "REQ102_AC6 dit la limite atteinte et aucun échec vu, sans affirmer un blocage" '[ $code = 124 ] && dit "^LIMITE DE TEMPS ATTEINTE: .*aucun test en échec n.a été vu" && ! dit "bloque" && ! dit "ÉCHEC VU"'
  verifier "REQ102_AC6 donne la commande de relance" '[ "$(printf "%s\n" "$sortie" | grep "^RELANCE POSSIBLE: ")" = "RELANCE POSSIBLE: bash $X/test-tache.sh --limite 1800" ]'
  verifier "REQ102_AC7 limite, durée et fichiers inconnus sans rapport" 'dit "^LIMITE DE TEMPS ATTEINTE: limite 60 s, durée [0-9]* s, fichiers de tests finis : inconnu ;"'
  tt; verifier "REQ102_AC2 sans --limite : refusée" 'refusee'
  tt --limite 60; verifier "REQ102_AC2 limite égale : refusée" 'refusee'
  tt --limite 30; verifier "REQ102_AC2 limite plus courte : refusée" 'refusee'
  tt --limite 61
  verifier "REQ102_AC2 limite plus longue : une relance" '[ $code = 124 ] && [ "$(cat .trace)" = web ] && [ "$(limites)" = 61 ]'
  verifier "REQ102_AC6 relance coupée : accord de l humain, sans commande" 'dit "accord de l.humain" && ! dit "RELANCE POSSIBLE" && ! dit "test-tache.sh --" && ! dit "bloque"'
  verifier "REQ102_AC7 la seconde coupure donne les deux" 'dit "^LIMITE À ARBITRER: coupure 1 : limite 60 s, durée [0-9]* s, fichiers de tests finis : inconnu ; coupure 2 : limite 61 s, durée [0-9]* s, fichiers de tests finis : inconnu"'
  tt --limite 100; verifier "REQ102_AC3 seconde relance refusée sans accord" 'refusee && dit "accord de l.humain"'
  tt --accord --limite 61; verifier "REQ102_AC3 accord sans limite plus longue : refusée" 'refusee'
  tt --accord --limite 100
  verifier "REQ102_AC3 avec --accord : relancée" '[ $code = 124 ] && [ "$(cat .trace)" = web ] && dit "^LIMITE À ARBITRER: .*coupure 3 : limite 100 s"'
  tt --limite 200; verifier "REQ102_AC3 un accord vaut pour une seule relance" 'refusee'
  rm CODE-web; tt --accord --limite 200
  verifier "REQ102_AC3 accord suivant, limite plus longue : verte" '[ $code = 0 ] && [ "$(limites)" = 200 ]'

  neuf; echo 124 >CODE-web; tt; tt --limite 61; echo y >>web/b.ts; tt
  verifier "REQ102_AC10 code changé : compte remis à zéro" '[ $code = 124 ] && [ "$(cat .trace)" = web ] && dit "RELANCE POSSIBLE" && ! dit "ARBITRER" && [ "$(grep -c "^coupure: " $L)" = 1 ]'
  tt --limite 61; verifier "REQ102_AC10 et sa relance de nouveau acceptée" '[ $code = 124 ] && [ "$(cat .trace)" = web ]'

  # La commande de relance proposée, telle quelle, avec les mêmes --integ et --e2e ; le double au-delà de 900 s.
  neuf; echo y >>srv/a.rs; echo 124 >CODE-e2e; tt --limite 1000 --integ srv/a.rs --e2e "e2e/p q.spec.ts"
  r=$(printf '%s\n' "$sortie" | sed -n 's/^RELANCE POSSIBLE: //p')
  verifier "REQ102_AC6 mêmes --integ et --e2e, double de la limite atteinte" '[ "$r" = "bash $X/test-tache.sh --limite 2000 --integ srv/a.rs --e2e e2e/p\\ q.spec.ts" ]'
  rm CODE-e2e; : >.trace; : >.limites; lancer bash -c "$r"
  verifier "REQ102_AC2 la commande proposée est acceptée" '[ $code = 0 ] && [ "$(limites)" = "2000 2000 2000" ]'

  # Échec sans coupure : jamais de relance.
  neuf; echo 1 >CODE-web; tt; tt --limite 500
  verifier "REQ102_AC4 rouge : --limite refusée" 'refusee'
  tt --accord --limite 500; verifier "REQ102_AC4 rouge : --accord refusée" 'refusee'

  # Coupure avec un échec, loin de la fin du journal.
  cas() { # titre, ligne de la sortie du test en échec
    neuf; echo 124 >CODE-web; { echo "$2"; seq -f "suite %g" 100; } >SORTIE-web; tt
    ligne=$2
    verifier "REQ102_AC5 $1 : pas de relance, le test est montré" '[ $code = 124 ] && dit "^LIMITE DE TEMPS ATTEINTE: " && ! dit "RELANCE POSSIBLE" && ! dit "aucun test en échec" && printf "%s\n" "$sortie" | grep -qxF -- "ÉCHEC VU: $ligne"'
    tt --accord --limite 500; verifier "REQ102_AC4 $1 : relance refusée" 'refusee'
  }
  cas nextest "        FAIL [   0.010s] (1/3) nx casse"
  cas "limite propre du test" "     TIMEOUT [  10.004s] (2/3) nx lent"
  cas "cargo test" "test tri ... FAILED"
  cas tap "not ok 3 - tri"
  cas "playwright liste" "  ✘  2 e2e/p.spec.ts:3 › tri (1.2s)"
  cas "playwright points, échec" "··F··"
  cas "playwright points, limite du test" "··T"
  cas "playwright points, x" "x·"
  cas "node points" ".X."
  cas "points ASCII" "..F.."
  neuf; echo 124 >CODE-web
  printf '%s\n' '<testsuites><testsuite name="nx">' '<testcase name="casse" classname="nx" time="0.1">' '<failure type="test failure">boum</failure>' '</testcase></testsuite></testsuites>' >R-web; tt
  verifier "REQ102_AC5 rapport JUnit : pas de relance, le test est nommé" '[ $code = 124 ] && ! dit "RELANCE POSSIBLE" && dit "^ÉCHEC VU: nx › casse"'
  neuf; echo 124 >CODE-web; echo '<testsuite><testcase name="e" classname="nx"><error message="x"/></testcase></testsuite>' >R-web; tt
  verifier "REQ102_AC5 erreur JUnit : pas de relance" '! dit "RELANCE POSSIBLE" && dit "^ÉCHEC VU: nx › e"'

  # La vraie sortie de cargo-nextest coupé par timeout (DEC-072) : les tests interrompus ne sont pas en échec.
  neuf; echo 124 >CODE-web
  cat >SORTIE-web <<'S'
    Starting 3 tests across 1 binary
  Cancelling due to signal: 2 tests still running
     SIGTERM [   2.868s] (2/3) nx long2
  stdout ───

    running 1 test

    (test aborted with signal 15: SIGTERM)

     SIGTERM [   2.871s] (3/3) nx long
  stdout ───

    running 1 test
    FAIL écrit par le test interrompu

    (test aborted with signal 15: SIGTERM)

────────────
     Summary [   2.872s] 3 tests run: 1 passed, 2 failed, 0 skipped
     SIGTERM [   2.868s] (2/3) nx long2
     SIGTERM [   2.871s] (3/3) nx long
error: test run failed
S
  cat >R-web <<'S'
<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="nextest-run" tests="4" failures="2" errors="0">
    <testsuite name="nx" tests="4" errors="0" failures="2">
        <testcase name="court" classname="fini" time="0.002"/>
        <testcase name="long2" classname="nx" time="2.868">
            <failure message="process aborted with signal 15 (SIGTERM)" type="test abort">process aborted with signal 15 (SIGTERM)</failure>
            <system-out>
running 1 test
</system-out>
            <system-err></system-err>
        </testcase>
        <testcase name="autre" classname="nx" time="0.002"/>
        <testcase name="court2" classname="fini" time="0.002"/>
    </testsuite>
</testsuites>
S
  tt
  verifier "REQ102_AC6 nextest coupé : aucun échec vu, relance possible" '[ $code = 124 ] && dit "RELANCE POSSIBLE" && ! dit "ÉCHEC VU"'
  verifier "REQ102_AC7 fichiers finis : sans ceux d un test interrompu" 'dit "fichiers de tests finis : 1 ;"'
  # La partie coupée sans rapport : inconnu, même si une partie d avant en a écrit un.
  neuf; echo '<testsuite><testcase name="a" classname="m"/></testsuite>' >R-web; echo 124 >CODE-e2e; tt --e2e e2e/p.spec.ts
  verifier "REQ102_AC7 partie coupée sans rapport : inconnu" 'dit "fichiers de tests finis : inconnu ;"'

  # Limite adaptée à la dernière durée verte de chaque partie.
  neuf; tt --integ srv/a.rs --e2e e2e/p.spec.ts; echo y >>srv/a.rs; tt --integ srv/a.rs --e2e e2e/p.spec.ts
  verifier "REQ102_AC8 une ligne par partie verte : nom sans les fichiers, durée, date" '[ "$(cut -f1 $D | sort | paste -sd" ")" = "e2e serveur web" ] && [ "$(awk -F"\t" "NF == 3 && \$2 ~ /^[0-9]+\$/ && \$3 ~ /^[0-9]{4}-/" $D | wc -l)" = 3 ]'
  printf 'serveur\t100\td\nweb\t10\td\ne2e\t30\td\n' >$D; echo y >>srv/a.rs; tt --integ srv/a.rs --e2e e2e/p.spec.ts
  verifier "REQ102_AC8 trois fois la dernière durée, si c est plus" '[ $code = 0 ] && [ "$(limites)" = "300 60 90" ]'
  neuf; mkdir -p .kabiri/factory/durees; printf 'web\t50\td\n' >$D; echo 124 >CODE-web; tt
  verifier "REQ102_AC8 partie coupée : limite relevée, durée verte gardée" '[ $code = 124 ] && [ "$(limites)" = 150 ] && [ "$(cat $D)" = "$(printf "web\t50\td")" ] && dit "limite 150 s"'
  printf 'web\tabc\n' >$D; echo y >>web/b.ts; tt
  verifier "REQ102_AC8 durée illisible : la limite du plan" '[ "$(limites)" = 60 ]'
  neuf; mkdir -p .kabiri/factory/durees; printf 'rapide\t100\td\n' >$D; echo y >neuf.cfg; tt
  verifier "REQ102_AC8 le test rapide aussi" '[ $code = 0 ] && [ "$(cat .trace)" = rapide ] && [ "$(limites)" = 300 ]'
  neuf; sed -i 's/^- test zone web web\/: .*/- test zone web web\/: sh t.sh web/' .kabiri/factory/plan.md; tt
  verifier "REQ102_AC9 commande sans limite : une par défaut" '[ $code = 0 ] && [ "$(limites)" = 300 ]'

  # Vraies coupures.
  export PATH=$vrai_path
  neuf; sed -i 's/^- test zone web web\/: .*/- test zone web web\/: timeout -k 1 1 sh t.sh web/' .kabiri/factory/plan.md
  echo 'sleep 5' >DORT-web; tt
  verifier "REQ102_AC9 coupure réelle : 124, tracée" '[ $code = 124 ] && head -1 $L | grep -q "^empreinte: .* exit: 124 données: [0-9]* Mo zones: web" && dit "limite 1 s, durée [1-9]"'
  lancer "$X/verifier-tache.sh" T-002
  verifier "REQ102_AC9 verifier-tache la refuse" '[ $code = 1 ] && dit "test de tâche rouge (exit 124 : limite de temps atteinte)"'
  lancer "$X/commit-tache.sh" T-002
  verifier "REQ102_AC9 commit-tache la refuse" '[ $code = 1 ] && dit "^REFUSÉ"'
  echo "trap '' TERM; sleep 5" >DORT-web; echo y >>web/b.ts; tt
  verifier "REQ102_AC9 SIGTERM ignoré (137) : sort en 124" '[ $code = 124 ] && head -1 $L | grep -q " exit: 124 " && dit "^LIMITE DE TEMPS ATTEINTE"'
  rm DORT-web; echo 137 >CODE-web; echo z >>web/b.ts; tt
  verifier "REQ102_AC9 137 avant la limite : pas une coupure" '[ $code = 137 ] && ! dit "LIMITE DE TEMPS"'
fi

if t verifier-tache; then projet vt
  mkdir -p srv && printf '%s\n' "fn REQ001_AC1() {}" >srv/recherche.rs
  "$X/test-tache.sh" >/dev/null
  lancer "$X/verifier-tache.sh" T-002
  verifier "AC-001-2 sans test, carte sans REQ-001 (srv/ couvre le fichier)" '[ $code = 1 ] && echo "$sortie" | grep -q "AC-001-2 sans test" && ! echo "$sortie" | grep -q "AC-001-3" && echo "$sortie" | grep -q "pas de ligne pour REQ-001" && ! echo "$sortie" | grep -q "recherche.rs"'
  printf '%s\n' "fn req001_ac1_ac2() {}" >srv/recherche.rs; echo "- REQ-001 recherche → srv/recherche.rs" >>CARTE.md
  lancer "$X/verifier-tache.sh" T-002 --auto
  verifier "auto-contrôle : sans le test tracé (périmé ici)" '[ $code = 0 ] && echo "$sortie" | grep -q "VERDICT: OK"'
  printf '%s\n' "fn REQ001_AC1() {}" "fn REQ001_AC2() {}" >srv/recherche.rs
  lancer "$X/verifier-tache.sh" T-002 --auto
  verifier "REQ063_AC6 : un test seul par AC, accepté" '[ $code = 0 ] && echo "$sortie" | grep -q "VERDICT: OK"'
  printf '%s\n' "fn REQ001_AC1_AC3() {}" >srv/recherche.rs
  lancer "$X/verifier-tache.sh" T-002 --auto
  verifier "REQ063_AC6 : test groupé qui oublie un AC, refusé" '[ $code = 1 ] && echo "$sortie" | grep -q "AC-001-2 sans test" && ! echo "$sortie" | grep -q "AC-001-1 sans test"'
  printf '%s\n' "fn req001_ac1_ac2() {}" >srv/recherche.rs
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
  { echo "Contrat:"; echo "- route GET /recherche?q=<texte>"; echo "Détail:"; for i in $(seq 1 60); do echo "- piège $i à éviter dans la recherche"; done; } >"$TMP/blocs"
  sed -i "/^Tests: AC-001-1/r $TMP/blocs" .kabiri/factory/plan.md
  lancer env CONTEXTE_MAXT=100 "$X/contexte.sh" T-002
  verifier "REQ051_AC6 Contrat: et Détail: en entier, sortie réduite au budget" '[ $code = 0 ] && [[ $sortie == *"$(cat "$TMP/blocs")"* ]] && echo "$sortie" | tail -1 | grep -q "réduit au budget (100 caractères)"'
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
  # Journal des tests : 40 lignes, 400 pour un projet pris en charge ; l'écran et le lint ne changent pas.
  projet sl
  printf '%s\n' 'echo "$*" >> .trace; seq -f "$1 %g" 500; ! grep -qx "$1" ECHEC 2>/dev/null' >t.sh; git commit -qam bavard; echo tout >ECHEC
  journal() { tail -n +2 .kabiri/factory/full-test.log; }
  lancer "$X/suite.sh"; ecran=$(echo "$sortie" | grep '^tout ')
  verifier "REQ043_AC8 sans la ligne Origine : journal de 40 lignes" '[ "$(journal)" = "$(seq -f "tout %g" 461 500)" ] && [ "$ecran" = "$(seq -f "tout %g" 471 500)" ]'
  adopter
  lancer "$X/suite.sh"
  verifier "REQ043_AC3 projet pris en charge : 400 lignes gardées" '[ $code = 1 ] && [ "$(journal)" = "$(seq -f "tout %g" 101 500)" ]'
  verifier "REQ043_AC3 sortie à l écran inchangée" '[ "$(echo "$sortie" | grep "^tout ")" = "$ecran" ] && [ "$(echo "$sortie" | wc -l)" = 31 ]'
  rm ECHEC; lancer "$X/suite.sh" --forcer
  verifier "REQ043_AC3 le lint garde 20 lignes" '[ $code = 0 ] && [ "$(journal | grep -c "^tout ")" = 400 ] && [ "$(journal | sed "1,/^--- lint/d")" = "$(seq -f "lint %g" 481 500)" ]'
fi

if t suite-lots; then projet sul
  # Cœurs : faux nproc et faux sysctl en tête du PATH, sinon le résultat dépend de la machine.
  mkdir "$TMP/bin"; printf '#!/bin/sh\n[ -n "$COEURS" ] && echo "$COEURS"\n' >"$TMP/bin/nproc"; printf '#!/bin/sh\n[ -n "$COEURS_BSD" ] && echo "$COEURS_BSD"\n' >"$TMP/bin/sysctl"
  chmod +x "$TMP/bin/nproc" "$TMP/bin/sysctl"; export PATH="$TMP/bin:$PATH" COEURS=1 COEURS_BSD=
  # t.sh : « préparer », « lint » ou « lot <x> ». ECHEC : « <nom> <code> » ; LENT : noms qui dépassent 1 s.
  # ATTENTE : le lot a attend le début du b, puis a et b laissent au c le temps de démarrer trop tôt.
  cat >t.sh <<'S'
attendre() { i=0; while ! grep -qx "$1" .trace && [ $i -lt $2 ]; do sleep 0.02; i=$((i+1)); done; }
n=$1
if [ $1 = lot ]; then n=$2; echo "début $n" >>.trace; else echo "$n" >>.trace; fi
if [ -n "${ATTENTE:-}" ]; then case $n in a) attendre "début b" $ATTENTE; attendre "début c" 15 ;; b) attendre "début c" 15 ;; esac; fi
[ $n != a ] || [ -z "${APRES:-}" ] || attendre "$APRES" 250
! grep -qx $n LENT 2>/dev/null || sleep 1.2
case $n in
  préparer) [ ! -e .test-data/vieux ] && : >.test-data/pret ;;
  [abc]) mkdir -p .test-data/junit; echo "<testcase classname=\"lot\" name=\"$n\" time=\"1\"/>" >.test-data/junit/$n.xml ;;
esac || exit 9
seq -f "$n %g" ${LIGNES:-2}
[ $1 != lot ] || echo "fin $n" >>.trace
c=$(sed -n "s/^$n //p" ECHEC 2>/dev/null); exit ${c:-0}
S
  echo LENT >>.gitignore
  sed -i 's/^- lint: .*/&\n- préparer: timeout -k 10 60 sh t.sh préparer\n- test lot serveur: timeout -k 10 60 sh t.sh lot a   (tests Rust)\n- test lot page web: `timeout -k 10 60 sh t.sh lot b`\n- test lot e2e: timeout -k 10 60 sh t.sh lot c/' .kabiri/factory/plan.md
  cp .kabiri/factory/plan.md "$TMP/plan.md"; git add -A; git commit -qm lots
  # suite [VAR=val…] : repart sans trace ni échec prévu, puis lance la suite.
  suite() { : >.trace; lancer env "$@" "$X/suite.sh" --forcer; }
  trace() { paste -sd"|" .trace; }
  journal() { tail -n +2 .kabiri/factory/full-test.log; }
  simultanes() { awk '/^début /{n++; if (n > m) m = n} /^fin /{n--} END {print m + 0}' .trace; }
  un_par_un="préparer|début a|fin a|début b|fin b|début c|fin c|lint"
  # section <titre> <préfixe> : le journal attendu d'un lot vert ou rouge, ses 40 dernières lignes sur 50.
  section() { echo "--- $1"; seq -f "$2 %g" 11 50; }

  mkdir .test-data; : >.test-data/vieux
  suite
  verifier "REQ067_AC1 préparer, puis tous les lots, puis le lint ; pas la commande test" '[ $code = 0 ] && echo "$sortie" | grep -q "^SUITE: verte" && [ "$(trace)" = "$un_par_un" ]'
  verifier "REQ067_AC1 .test-data vidé une seule fois, avant préparer" '[ ! -e .test-data/vieux ] && [ -e .test-data/pret ] && [ "$(ls .test-data/junit | paste -sd" ")" = "a.xml b.xml c.xml" ]'
  sed -i '/^- préparer:/d' .kabiri/factory/plan.md; rm -rf .test-data
  suite
  verifier "REQ067_AC1 sans ligne préparer : .test-data créé, lots puis lint" '[ $code = 0 ] && [ "$(trace)" = "${un_par_un#préparer|}" ] && [ -e .test-data/junit/c.xml ]'
  cp "$TMP/plan.md" .kabiri/factory/plan.md

  echo "préparer 7" >ECHEC
  suite LIGNES=50
  verifier "REQ067_AC2 préparer en échec : son code, ni lot ni lint" '[ $code = 7 ] && echo "$sortie" | grep -q "^SUITE: rouge · " && [ "$(trace)" = préparer ]'
  verifier "REQ067_AC2 fin du journal de préparer, sous son nom" '[ "$(journal)" = "$(section préparer préparer)" ] && head -1 .kabiri/factory/full-test.log | grep -q " exit: 7 "'
  rm ECHEC

  suite COEURS=4 ATTENTE=250
  verifier "REQ067_AC3 4 cœurs : deux lots en même temps, jamais trois" '[ $code = 0 ] && [ "$(simultanes)" = 2 ] && [ "$(grep "^début " .trace | sort | paste -sd"|")" = "début a|début b|début c" ]'
  suite COEURS=3 ATTENTE=15
  verifier "REQ067_AC3 3 cœurs : un par un" '[ $code = 0 ] && [ "$(trace)" = "$un_par_un" ]'
  suite COEURS= ATTENTE=15
  verifier "REQ067_AC3 nombre de cœurs inconnu : un par un" '[ $code = 0 ] && [ "$(trace)" = "$un_par_un" ]'
  suite COEURS= COEURS_BSD=8 ATTENTE=250
  verifier "REQ067_AC3 sans nproc (macOS) : sysctl donne les cœurs" '[ $code = 0 ] && [ "$(simultanes)" = 2 ]'

  echo "a 3" >ECHEC
  suite
  verifier "REQ067_AC4 lot rouge : les autres vont au bout, pas de lint" '[ $code = 3 ] && echo "$sortie" | grep -q "^SUITE: rouge · " && [ "$(trace)" = "préparer|début a|fin a|début b|fin b|début c|fin c" ] && ! journal | grep -q "^--- lint"'

  rm ECHEC
  suite LIGNES=50
  verifier "REQ067_AC5 fin du journal de chaque lot, sous son nom, sans celui de préparer" '[ "$(journal | sed "/^--- lint/,\$d")" = "$(section "lot serveur" a; section "lot page web" b; section "lot e2e" c)" ]'
  printf '%s\n' "a 3" "b 5" >ECHEC
  suite LIGNES=50 COEURS=8 APRES="fin b"
  verifier "REQ067_AC5 lots rouges en dernier, dans l ordre du plan" '[ "$(journal)" = "$(section "lot e2e" c; section "lot serveur" a; section "lot page web" b)" ]'
  verifier "REQ067_AC6 code du premier lot rouge du plan, fini après le second" '[ $code = 3 ] && echo "$sortie" | grep -q "^SUITE: rouge · " && [ "$(grep "^fin [ab]" .trace | paste -sd"|")" = "fin b|fin a" ]'
  adopter
  suite LIGNES=50
  verifier "REQ067_AC5 projet pris en charge : 400 lignes par lot" '[ "$(journal | grep -c "^[abc] ")" = 150 ]'
  cp "$TMP/plan.md" .kabiri/factory/plan.md

  # printf sans fin de ligne : le titre suivant ne se colle pas au journal.
  sed -i 's/^- test lot serveur: .*/- test lot serveur: timeout -k 10 60 printf fini/' .kabiri/factory/plan.md; rm ECHEC
  suite
  verifier "REQ067_AC5 journal sans fin de ligne : le titre suivant reste à part" 'journal | grep -qx fini && journal | grep -qx -- "--- lot page web"'
  cp "$TMP/plan.md" .kabiri/factory/plan.md

  # Machine lente : la dernière suite verte a duré 1 s, ce qui porterait à 3 s la limite de 1 s des deux cas
  # suivants (AC7) : --limite 1 l'en empêche.
  mkdir -p .kabiri/factory/durees; printf 'd\tc\t1\t3\t0\t1\n' >>.kabiri/factory/durees/suites.tsv
  sed -i 's/timeout -k 10 60 sh t.sh lot b/timeout -k 10 1 sh t.sh lot b/' .kabiri/factory/plan.md; echo b >LENT; echo "a 3" >ECHEC
  : >.trace; lancer "$X/suite.sh" --forcer --limite 1
  verifier "REQ067_AC6 lot coupé par sa limite : 124, avant le code d un lot rouge" '[ $code = 124 ] && echo "$sortie" | grep -q "^SUITE: rouge (limite de temps atteinte)" && [ "$(tail -1 .trace)" = "fin c" ]'
  rm ECHEC
  sed -i 's/ timeout -k 10 60 sh t.sh préparer/ timeout -k 10 1 sh t.sh préparer/' .kabiri/factory/plan.md; echo préparer >LENT
  : >.trace; lancer "$X/suite.sh" --forcer --limite 1
  verifier "REQ067_AC6 préparer coupé par sa limite : 124, aucun lot" '[ $code = 124 ] && echo "$sortie" | grep -q "^SUITE: rouge (limite de temps atteinte)" && [ "$(trace)" = préparer ]'
  # Limites : un faux timeout note celle reçue par chaque commande, sans rien attendre (la coupure réelle : AC6).
  rm LENT; printf '#!/bin/sh\nl=$3; shift 3; echo "$l $*" >>.limites; exec "$@"\n' >"$TMP/bin/timeout"; chmod +x "$TMP/bin/timeout"
  limites() { grep -E 't\.sh (préparer|lot)' .limites | LC_ALL=C sort | paste -sd"|"; }
  relevees() { echo "$1 sh t.sh lot b|$1 sh t.sh préparer|60 sh t.sh lot a|60 sh t.sh lot c"; }
  : >.limites; rm -rf .kabiri/factory/durees .kabiri/factory/full-test.log; : >.trace; lancer "$X/suite.sh" --forcer --limite 10
  verifier "REQ067_AC7 --limite relève préparer et chaque lot" '[ $code = 0 ] && [ "$(limites)" = "$(relevees 10)" ]'
  mkdir -p .kabiri/factory/durees; printf 'd\tc\t5\t5\t0\t1\n' >.kabiri/factory/durees/suites.tsv; : >.limites
  suite
  verifier "REQ067_AC7 trois fois la dernière suite verte relève préparer et chaque lot" '[ $code = 0 ] && [ "$(limites)" = "$(relevees 15)" ]'
  cp "$TMP/plan.md" .kabiri/factory/plan.md; rm -rf .kabiri/factory/durees .kabiri/factory/full-test.log
  : >.limites; : >.trace; lancer "$X/suite.sh" --forcer --limite 1
  verifier "REQ067_AC7 --limite plus courte que la sienne : la sienne reste" '[ $code = 0 ] && [ "$(limites)" = "60 sh t.sh lot a|60 sh t.sh lot b|60 sh t.sh lot c|60 sh t.sh préparer" ]'
  rm "$TMP/bin/timeout" .limites

  rm -rf .kabiri/factory/durees
  : >.trace; APRES=libre "$X/suite.sh" --forcer >"$TMP/premiere.log" 2>&1 & p1=$!
  for i in $(seq 100); do grep -qx "début a" .trace && break; sleep 0.05; done
  lancer "$X/suite.sh" --forcer
  verifier "REQ067_AC8 seconde suite pendant les lots : refusée" '[ $code = 75 ] && echo "$sortie" | grep -q "TESTS DÉJÀ EN COURS"'
  lancer "$X/test-tache.sh"
  verifier "REQ067_AC8 test de tâche pendant les lots : refusé" '[ $code = 75 ]'
  sleep 1; echo libre >>.trace; wait $p1; code=$?
  verifier "REQ067_AC8 durees.sh reçoit la durée de la suite entière et les tests de tous les lots" '[ $code = 0 ] && awk -F"\t" "{ exit !(\$3 >= 1 && \$5 == 3) }" .kabiri/factory/durees/suites.tsv && [ "$(cut -f1 .kabiri/factory/durees/tests.tsv | sort | paste -sd"|")" = "lot › a|lot › b|lot › c" ]'
  # Sans flock (macOS) : le dossier verrou est rendu à la fin d'une suite en lots.
  echo 'command() { [ "$*" != "-v flock" ] && builtin command "$@"; }' >"$TMP/sansflock.sh"
  rm -f .kabiri/factory/.tests.lock
  suite BASH_ENV="$TMP/sansflock.sh"
  verifier "REQ067_AC8 sans flock : verrou rendu après les lots" '[ $code = 0 ] && [ "$(trace)" = "$un_par_un" ] && [ ! -e .kabiri/factory/.tests.lock ] && [ ! -e .kabiri/factory/.tests.lock.d ]'

  sed -i '/^- test lot /d' .kabiri/factory/plan.md; sed -i 's/ timeout -k 10 60 sh t.sh tout .*/ timeout -k 10 60 sh t.sh tout/' .kabiri/factory/plan.md
  mkdir -p .test-data; : >.test-data/vieux
  suite
  verifier "REQ067_AC9 sans ligne test lot : commande test puis lint, préparer ignorée, aucun titre de lot" '[ $code = 0 ] && [ "$(trace)" = "tout|lint" ] && ! journal | grep -q "^--- \(lot\|préparer\)"'
fi

# Tour des tests entre les deux copies (REQ-098) : la copie A le tient jusqu'à « rendre », la copie B l'attend.
# Tout s'attend sur un signal (marque, fichier) : aucune durée réelle n'est mesurée.
if t tour; then
  export TOUR=$TMP/etat/tests.lock; mkdir -p "$TMP/etat" "$TMP/bin"
  marque=.kabiri/factory/.tests.attente
  echo 'command() { [ "$*" != "-v flock" ] && builtin command "$@"; }' >"$TMP/sansflock.sh"
  # copie <nom> : un faux projet dont t.sh note ce qu'il reçoit et si le tour est tenu pendant qu'il tourne.
  copie() {
    projet "$1"
    printf '%s\n' 'echo "$*" >>.trace; echo "${KABIRI_TESTS-absente}" >>.var' \
      '{ [ ! -d "$TOUR.d" ] && flock -n "$TOUR" true && echo "$1 libre" || echo "$1 tenu"; } >>.tenu 2>/dev/null' '! grep -qx "$1" ECHEC 2>/dev/null' >t.sh
    printf '%s\n' .var .tenu >>.gitignore; git commit -qam copie
  }
  attendre() { local i; for i in $(seq 500); do eval "$1" && return 0; sleep 0.02; done; return 1; }
  en_attente() { attendre '[ -s "$marque" ] && kill -0 "$(cat "$marque")" 2>/dev/null'; }
  # prendre [VAR=…] : A lance tour.sh et garde le tour ($tenant).
  prendre() {
    rm -f "$TMP/libre" "$TMP/pris"
    (cd "$A" && exec env KABIRI_TESTS="$TOUR" "$@" "$X/tour.sh" >"$TMP/a.log" 2>&1 <<<"echo >$TMP/pris; for i in \$(seq 1000); do [ -e $TMP/libre ] && break; sleep 0.02; done") & tenant=$!
    attendre '[ -e "$TMP/pris" ]'
  }
  rendre() { : >"$TMP/libre"; wait $tenant; }
  lancer_b() { env KABIRI_TESTS="$TOUR" "$@" >"$TMP/b.log" 2>&1 <&0 & b=$!; } # <&0 : sinon entrée vide en arrière-plan
  finir() { wait $b; code=$?; sortie=$(cat "$TMP/b.log"); }
  trace() { paste -sd"|" .trace; }
  # attend <description> <trace attendue> <commande…> : la commande de B attend le tour de A, puis passe.
  attend() {
    : >.trace; : >.var; : >.tenu; prendre BASH_ENV="${v:-}"; lancer_b "${@:3}"
    verifier "$1 : attend son tour, rien lancé" 'en_attente && [ ! -s .trace ]'
    rendre; finir; attendu=$2
    verifier "$1 : passe ensuite, sans refus, marque retirée" '[ $code = 0 ] && [ "$(trace)" = "$attendu" ] && [ ! -e "$marque" ] && ! echo "$sortie" | grep -q "TESTS DÉJÀ EN COURS"'
    verifier "$1 : tour tenu pendant toute la commande, qui ne reçoit pas la variable" '! grep -q libre .tenu && [ "$(sort -u .var)" = absente ]'
  }
  # enveloppee <nom> : la commande que commande.sh donne à un agent avec deux copies.
  enveloppee() { KABIRI_TESTS=$TOUR "$X/commande.sh" "$1" 2>/dev/null; }
  # agent <commande> : lancée comme un agent la lance.
  agent() { printf 'set -o pipefail; %s 2>&1 | tail -40' "$1"; }

  copie ta; A=$P; copie tb; B=$P
  sed -i 's/^- test ciblé: .*/- test ciblé: timeout -k 10 60 sh t.sh cible <filtre>/' .kabiri/factory/plan.md

  c=$(enveloppee "test ciblé"); c=${c//<filtre>/\"deux mots\"}
  attend "REQ098_AC1_AC2 test ciblé" "cible deux mots" bash -c "$(agent "$c")"
  if command -v zsh >/dev/null; then attend "REQ098_AC1 test ciblé sous zsh" "cible deux mots" zsh -c "$(agent "$c")"; fi
  echo cible >ECHEC; lancer env KABIRI_TESTS="$TOUR" bash -c "$(agent "$c")"; rm ECHEC
  verifier "REQ098_AC1 la commande enveloppée rend le code de la commande" '[ $code = 1 ]'
  e=$(enveloppee "test e2e"); e=${e//<fichiers>/a.spec.js}
  attend "REQ098_AC2 test e2e" "e2e a.spec.js" bash -c "$(agent "$e")"
  attend "REQ098_AC2 test rapide" rapide bash -c "$(agent "$(enveloppee "test rapide")")"
  echo x >>web/b.ts
  attend "REQ098_AC1_AC2 test de tâche" web "$X/test-tache.sh"
  attend "REQ098_AC2 suite complète et son lint" "tout|lint" "$X/suite.sh" --forcer
  cp .kabiri/factory/plan.md "$TMP/plan.md"
  sed -i 's/^- lint: .*/&\n- test lot un: timeout -k 10 60 sh t.sh lot-a/' .kabiri/factory/plan.md
  attend "REQ067_AC8_REQ098_AC2 suite en lots" "lot-a|lint" "$X/suite.sh" --forcer
  cp "$TMP/plan.md" .kabiri/factory/plan.md

  # L'attente hors de la limite et de la durée : faux timeout qui note ce qu'il lance, fausse horloge.
  printf '#!/bin/sh\necho "$3" >>"%s"; shift 3; exec "$@"\n' "$TMP/limites" >"$TMP/bin/timeout"
  printf '#!/bin/sh\n[ "$*" = +%%s ] && exec cat "%s"; exec %s "$@"\n' "$TMP/horloge" "$(type -P date)" >"$TMP/bin/date"
  chmod +x "$TMP/bin/timeout" "$TMP/bin/date"
  git commit -qam propre # la durée n'est enregistrée que sur un arbre propre
  : >"$TMP/limites"; echo 1000 >"$TMP/horloge"; rm -rf .kabiri/factory/durees; prendre
  lancer_b PATH="$TMP/bin:$PATH" "$X/suite.sh" --forcer
  verifier "REQ098_AC3 pendant l'attente, aucune limite de temps ne court" 'en_attente && [ ! -s "$TMP/limites" ]'
  echo 1500 >"$TMP/horloge"; rendre; finir
  verifier "REQ098_AC3 la durée enregistrée ne compte pas l'attente" '[ $code = 0 ] && [ "$(head -1 "$TMP/limites")" = 60 ] && echo "$sortie" | grep -qx "SUITE: verte · durée: 0 s" && grep -q "durée: 0 s" .kabiri/factory/full-test.log && [ "$(cut -f3 .kabiri/factory/durees/suites.tsv)" = 0 ]'
  : >"$TMP/limites"; prendre; lancer_b PATH="$TMP/bin:$PATH" bash -c "$(agent "$c")"
  verifier "REQ098_AC3 commande enveloppée : sa limite ne court qu'après l'attente" 'en_attente && [ ! -s "$TMP/limites" ]'
  rendre; finir
  verifier "REQ098_AC3 commande enveloppée : limite inchangée" '[ $code = 0 ] && [ "$(cat "$TMP/limites")" = 60 ]'
  rm "$TMP/bin/timeout" "$TMP/bin/date"

  # surveillance.sh : une marque vivante vaut une commande en cours ; ensuite il surveille comme avant.
  prendre; lancer_b "$X/tour.sh" </dev/null; en_attente
  lancer premiere "$TMP/absent.jsonl" SURVEILLANCE_SILENCE=0
  verifier "REQ098_AC4 pendant l'attente : pas de SANS ACTIVITÉ" 'echo "$sortie" | grep -q "^ACTIF : .*commande limitée en cours : oui"'
  rendre; finir
  lancer premiere "$TMP/absent.jsonl" SURVEILLANCE_SILENCE=0
  verifier "REQ098_AC4 attente finie : silence de nouveau signalé" 'echo "$sortie" | grep -q "^SANS ACTIVITÉ"'
  sleep 0.01 & mort=$!; wait $mort; echo $mort >"$marque"
  lancer premiere "$TMP/absent.jsonl" SURVEILLANCE_SILENCE=0
  verifier "REQ098_AC4 marque d'un processus mort : ne compte pas" 'echo "$sortie" | grep -q "^SANS ACTIVITÉ"'
  rm "$marque"

  # Arrêts, avec et sans flock : BASH_ENV cache flock aux scripts.
  for mode in flock sansflock; do
    if [ $mode = flock ]; then command -v flock >/dev/null || continue; v=; else v=$TMP/sansflock.sh; fi
    # Un ticket arrêté pendant qu'il attend : tout son groupe de processus est tué.
    : >.trace; prendre BASH_ENV="$v"
    set -m; (exec env KABIRI_TESTS="$TOUR" BASH_ENV="$v" "$X/tour.sh" >"$TMP/b.log" 2>&1 <<<"echo arrete >>.trace") & b=$!; set +m
    verifier "REQ098_AC7 $mode : l'attente marche" 'en_attente && [ ! -s .trace ]'
    kill -KILL -- -$b; wait $b 2>/dev/null
    rendre; lancer timeout 5 env KABIRI_TESTS="$TOUR" BASH_ENV="$v" "$X/tour.sh" <<<"echo suivant >>.trace"
    verifier "REQ098_AC5 $mode : arrêté en attente, il quitte la file" '[ $code = 0 ] && [ "$(trace)" = suivant ]'
    # La commande qui a son tour, tuée brutalement, avec un processus qui lui survit.
    : >.trace; rm -f "$TMP/pris" "$TMP/oublie"
    (cd "$A" && exec env KABIRI_TESTS="$TOUR" BASH_ENV="$v" "$X/tour.sh" >/dev/null 2>&1 <<<"sleep 30 & echo \$! >$TMP/oublie; echo >$TMP/pris; wait") & tenant=$!
    attendre '[ -e "$TMP/pris" ]'
    lancer_b BASH_ENV="$v" "$X/tour.sh" <<<"echo passe >>.trace"
    en_attente; kill -KILL $tenant; wait $tenant 2>/dev/null
    attendre '! kill -0 $b 2>/dev/null' || kill $b; finir
    verifier "REQ098_AC5 $mode : détenteur tué, l'autre passe malgré un processus resté" '[ $code = 0 ] && [ "$(trace)" = passe ] && kill -0 "$(cat "$TMP/oublie")"'
    kill "$(cat "$TMP/oublie")" 2>/dev/null
    # La suite en lots tuée brutalement : ses lots, restés seuls, ne gardent pas le tour.
    cp .kabiri/factory/plan.md "$TMP/plan.md"
    sed -i 's/^- lint: .*/&\n- test lot un: timeout -k 10 60 sh lot.sh\n- test lot deux: timeout -k 10 60 sh lot.sh/' .kabiri/factory/plan.md
    echo "echo >>$TMP/lots; for i in \$(seq 500); do [ -e $TMP/libre ] && break; sleep 0.02; done; echo >>$TMP/finis" >lot.sh
    : >.trace; rm -f "$TMP/libre" "$TMP/lots" "$TMP/finis"
    (exec env KABIRI_TESTS="$TOUR" BASH_ENV="$v" "$X/suite.sh" --forcer >/dev/null 2>&1) & tenant=$!
    attendre '[ -s "$TMP/lots" ]'
    lancer_b BASH_ENV="$v" "$X/tour.sh" <<<"echo passe >>.trace"
    en_attente; kill -KILL $tenant; wait $tenant 2>/dev/null
    attendre '! kill -0 $b 2>/dev/null' || kill $b; finir
    verifier "REQ098_AC5 $mode : suite en lots tuée, l'autre passe" '[ $code = 0 ] && [ "$(trace)" = passe ] && [ ! -e "$TMP/finis" ]'
    : >"$TMP/libre"; attendre '[ "$(cat "$TMP/finis" 2>/dev/null | wc -l)" = 2 ]'
    rm lot.sh; cp "$TMP/plan.md" .kabiri/factory/plan.md
    # Un serveur oublié par une commande finie ne garde pas le tour.
    lancer env KABIRI_TESTS="$TOUR" BASH_ENV="$v" "$X/tour.sh" <<<"sleep 30 >/dev/null 2>&1 & echo \$! >$TMP/oublie"
    lancer timeout 5 env KABIRI_TESTS="$TOUR" BASH_ENV="$v" "$X/tour.sh" <<<true
    verifier "REQ098_AC5 $mode : un serveur oublié ne garde pas le tour" '[ $code = 0 ] && kill -0 "$(cat "$TMP/oublie")"'
    kill "$(cat "$TMP/oublie")" 2>/dev/null
    verifier "REQ098_AC7 $mode : verrou rendu" '[ ! -e "$TOUR.d" ]'
  done
  # suite.sh et test-tache.sh ne transmettent pas non plus le verrou à un serveur oublié.
  if command -v flock >/dev/null; then
    cp t.sh "$TMP/t.sh"; echo "sleep 30 >/dev/null 2>&1 & echo \$! >>$TMP/oublies" >>t.sh; echo y >>web/b.ts; : >"$TMP/oublies"
    lancer env KABIRI_TESTS="$TOUR" "$X/test-tache.sh"
    verifier "REQ098_AC5 test de tâche fini : le serveur oublié n a pas le tour" '[ -s "$TMP/oublies" ] && flock -n "$TOUR" true'
    kill $(cat "$TMP/oublies") 2>/dev/null; : >"$TMP/oublies"
    lancer env KABIRI_TESTS="$TOUR" "$X/suite.sh" --forcer
    verifier "REQ098_AC5 suite finie : le serveur oublié n a pas le tour" '[ -s "$TMP/oublies" ] && flock -n "$TOUR" true'
    kill $(cat "$TMP/oublies") 2>/dev/null; cp "$TMP/t.sh" t.sh
  fi
  # Sans flock : verrou laissé par un processus mort repris, puis rendu.
  mkdir "$TOUR.d"; echo $mort >"$TOUR.d/pid"; : >.trace # diff changé : t.sh rendu
  lancer timeout 5 env KABIRI_TESTS="$TOUR" BASH_ENV="$TMP/sansflock.sh" "$X/test-tache.sh"
  verifier "REQ098_AC7 sans flock : verrou abandonné repris puis rendu" '[ $code = 0 ] && [ "$(trace)" = web ] && [ ! -e "$TOUR.d" ]'
  echo z >>web/b.ts; v=$TMP/sansflock.sh
  attend "REQ098_AC7 sans flock : test de tâche" web env BASH_ENV="$TMP/sansflock.sh" "$X/test-tache.sh"

  v=
  # Dans une même copie : la seconde commande est refusée aussitôt, que la première attende ou tourne.
  echo w >>web/b.ts; : >.trace; prendre; lancer_b "$X/test-tache.sh"; en_attente
  lancer env KABIRI_TESTS="$TOUR" timeout 5 "$X/suite.sh" --forcer
  verifier "REQ098_AC6 suite pendant qu un test de tâche attend : refusée, code 75" '[ $code = 75 ] && echo "$sortie" | grep -q "TESTS DÉJÀ EN COURS"'
  lancer env KABIRI_TESTS="$TOUR" timeout 5 "$X/test-tache.sh"
  verifier "REQ098_AC6 second test de tâche : refusé, code 75" '[ $code = 75 ] && [ ! -s .trace ]'
  rendre; finir

  # Sans Kabiri, ou avec un seul ticket : rien ne change.
  lancer "$X/commande.sh" "test ciblé"
  verifier "REQ098_AC7 sans la variable : commande telle quelle" '[ "$sortie" = "timeout -k 10 60 sh t.sh cible <filtre>" ]'
  for n in lint install; do
    sed -i '/^- install: /d; s/^- lint: .*/&\n- install: timeout -k 10 60 true/' .kabiri/factory/plan.md
    verifier "REQ098_AC7 $n : jamais enveloppée" '[ "$(enveloppee '"$n"')" = "$("$X/commande.sh" '"$n"')" ]'
  done
  for n in --zones --toutes; do
    verifier "REQ098_AC7 $n : inchangé" '[ "$(enveloppee '"$n"')" = "$("$X/commande.sh" '"$n"')" ]'
  done
  : >.trace; prendre
  lancer env KABIRI_TESTS="$TOUR" timeout 5 "$X/commande.sh" --lancer lint
  verifier "REQ098_AC7 --lancer n attend pas" '[ $code = 0 ] && [ "$(trace)" = lint ]'
  echo v >>web/b.ts; : >.trace; lancer timeout 5 "$X/test-tache.sh"
  verifier "REQ098_AC7 sans la variable : aucune attente" '[ $code = 0 ] && [ "$(trace)" = web ]'
  rendre
  : >.trace; lancer env KABIRI_TESTS="$TOUR" timeout 5 bash -c "$(agent "$c")"
  verifier "REQ098_AC7 un seul ticket : aucune attente" '[ $code = 0 ] && [ "$(trace)" = "cible deux mots" ] && [ ! -e "$marque" ]'
  # Verrou commun impossible à créer : erreur dite, rien lancé.
  for v in "" "$TMP/sansflock.sh"; do
    : >.trace; lancer env KABIRI_TESTS="$TMP/nulle/part/tests.lock" BASH_ENV="$v" timeout 5 "$X/tour.sh" <<<"echo non >>.trace"
    verifier "REQ098_AC2 verrou commun impossible : erreur, rien lancé" '[ $code = 2 ] && echo "$sortie" | grep -q "^ERREUR: " && [ ! -s .trace ]'
  done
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
  verifier "REQ051_AC5 tâche sans Détail: : rien" '[ $code = 0 ] && ! echo "$sortie" | grep -q "Détail:"'
  verifier "REQ051_AC7 plan sans les deux blocs : valide" '[ $code = 0 ] && [ "$(echo "$sortie" | tail -1)" = "VERDICT: OK" ]'
  cp .kabiri/factory/plan.md "$TMP/sain"
  # detail <T-nnn> : le plan sain, avec l'entrée standard sous la ligne Statut: de la tâche.
  detail() {
    cat >"$TMP/detail"
    awk -v t="### $1 " -v f="$TMP/detail" 'index($0, t) == 1 {e = 1} {print} e && /^Statut: / {while ((getline l < f) > 0) print l; e = 0}' "$TMP/sain" >.kabiri/factory/plan.md
  }
  alerte() { echo "$sortie" | grep -qx "AVERTISSEMENT: $1 : Détail: de $2 mots (250 au plus)"; }
  echo "Détail: $(seq -s ' ' 251)" | detail T-002
  lancer "$X/verifier-plan.sh"
  verifier "REQ051_AC5 251 mots : avertissement, plan valide" '[ $code = 0 ] && alerte T-002 251 && [ "$(echo "$sortie" | tail -1)" = "VERDICT: OK" ]'
  echo "Détail: $(seq -s ' ' 250)" | detail T-002
  lancer "$X/verifier-plan.sh"
  verifier "REQ051_AC5 250 mots, titre non compté : rien" '[ $code = 0 ] && ! echo "$sortie" | grep -q "Détail:"'
  # Texte à la ligne suivante, tirets comptés (1 + 248 + 1 + 1), arrêt à la ligne de champ Contrat:.
  printf '%s\n' 'Détail:' "- $(seq -s ' ' 248)" '' '- fin' 'Contrat: hors du compte' | detail T-002
  lancer "$X/verifier-plan.sh"
  verifier "REQ051_AC5 texte sous le titre, tirets comptés, autre champ non compté" '[ $code = 0 ] && alerte T-002 251'
  { cat "$TMP/sain"; printf '%s\n' 'Détail:' "$(seq -s ' ' 200)" "$(seq -s ' ' 60)"; } >.kabiri/factory/plan.md
  lancer "$X/verifier-plan.sh"
  verifier "REQ051_AC5 bloc jusqu'à la fin de la dernière tâche" '[ $code = 0 ] && alerte T-005 260'
  echo "Détail: $(seq -s ' ' 300)" | detail T-001
  printf '%s\n' '# Archive du plan' '' '### T-900 — ancienne' 'Statut: fait' 'REQ: aucune' "Détail: $(seq -s ' ' 300)" >.kabiri/factory/plan-archive.md
  lancer "$X/verifier-plan.sh"
  verifier "REQ051_AC5 tâche faite : rien" '[ $code = 0 ] && ! echo "$sortie" | grep -q "Détail:"'
  verifier "REQ051_AC7 plan et archive d'avant la règle, Détail: libre : valides tels quels" '[ $code = 0 ] && [ "$(echo "$sortie" | tail -1)" = "VERDICT: OK" ]'
  # lots <ligne>… : le plan sain, avec ces lignes à la place de la commande test.
  lots() {
    printf '%s\n' "$@" >"$TMP/lots"
    awk -v f="$TMP/lots" '/^- test: / {while ((getline l < f) > 0) print l; next} {print}' "$TMP/sain" >.kabiri/factory/plan.md
    lancer "$X/verifier-plan.sh"
  }
  L='TMPDIR=$PWD/.test-data timeout -k 10 60 sh t.sh'
  A="- test lot coeur: $L a"; B="- test lot page: $L b"
  VIDE='rm -rf .test-data && mkdir .test-data &&'
  accepte() { [ $code = 0 ] && [ "$(echo "$sortie" | tail -1)" = "VERDICT: OK" ]; }
  defauts() { echo "$sortie" | grep '^DÉFAUT: '; }
  cp "$TMP/sain" .kabiri/factory/plan.md; lancer "$X/verifier-plan.sh"
  verifier "REQ068_AC1 plan avec test, sans lot : accepté" 'grep -q "^- test: " .kabiri/factory/plan.md && accepte'
  lots "$A" "$B"
  verifier "REQ068_AC1 sans test, deux lots et test rapide, sans préparer : accepté" '! grep -qE "^- (test|préparer): " .kabiri/factory/plan.md && accepte'
  lots "- préparer: timeout -k 10 60 sh t.sh p" "$A" "$B"
  verifier "REQ068_AC1 REQ068_AC5 préparer avec sa limite de temps : accepté" 'accepte'
  lots
  verifier "REQ068_AC2 ni test ni lot" '[ $code = 1 ] && [ "$(defauts)" = "DÉFAUT: ni commande test ni lots de test" ]'
  lots "$A"
  verifier "REQ068_AC2 un seul lot" '[ $code = 1 ] && [ "$(defauts)" = "DÉFAUT: un seul lot de test : il en faut au moins deux, sinon la commande test" ]'
  lots "$A" "$B"; sed -i '/^- test rapide: /d' .kabiri/factory/plan.md; lancer "$X/verifier-plan.sh"
  verifier "REQ068_AC2 lots sans test rapide" '[ $code = 1 ] && [ "$(defauts)" = "DÉFAUT: lots de test sans commande test rapide" ] && ! echo "$sortie" | grep -q "AVERTISSEMENT: pas de commande test rapide"'
  lots "- test: $VIDE $L tout" "$A" "$B"
  verifier "REQ068_AC3 test et lots ensemble" '[ $code = 1 ] && [ "$(defauts)" = "DÉFAUT: la commande test et les lots de test sont là ensemble : les lots remplacent test" ]'
  for efface in "$VIDE" 'rm -rf .test-data/*;' 'rm -rf "$PWD/.test-data/" &&' 'rm -fr build .test-data;'; do
    lots "$A" "- test lot page: $efface $L b"
    verifier "REQ068_AC4 lot qui efface .test-data/ ($efface)" '[ $code = 1 ] && [ "$(defauts)" = "DÉFAUT: test lot page : efface .test-data/" ]'
  done
  lots "$A" "- test lot page: rm -rf .test-data/page && mkdir -p .test-data/page && $L b"
  verifier "REQ068_AC4 lot qui efface son sous-dossier : accepté" 'accepte'
  lots "$A" "- test lot page: timeout -k 10 60 docker run --rm -e TMPDIR=/app/.test-data img sh t.sh b"
  verifier "REQ068_AC4 option --rm de Docker, qui n'efface rien : accepté" 'accepte'
  lots "- préparer: sh t.sh p" "$A" "$B"
  verifier "REQ068_AC5 préparer sans limite de temps" '[ $code = 1 ] && [ "$(defauts)" = "DÉFAUT: préparer : pas de limite de temps (timeout -k 10 <s>)" ]'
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
  # Journal d'une suite rouge, gardé au début d'une évolution d'un projet pris en charge.
  J=.kabiri/factory/full-test.log A=.kabiri/factory/suite-avant.log
  journal() { printf 'commit: abc1234 exit: %s durée: 3 s arbre: propre données: 0 Mo\n%s\n' "$1" "$2" >$J; }
  journal 1 'FAIL recherche'
  lancer "$X/archiver-plan.sh"
  verifier "REQ043_AC8 sans la ligne Origine : pas de suite-avant.log" '[ $code = 0 ] && [ ! -e $A ]'
  adopter
  lancer "$X/archiver-plan.sh"
  verifier "REQ043_AC2 suite rouge : journal copié" '[ $code = 0 ] && cmp -s $J $A'
  journal 0 'tout passe'; lancer "$X/archiver-plan.sh"
  verifier "REQ043_AC2 suite verte : ancienne copie effacée" '[ $code = 0 ] && [ ! -e $A ]'
  journal 124 'FAIL tri'; "$X/archiver-plan.sh" >/dev/null
  verifier "REQ043_AC2 suite coupée par la limite : copiée" 'cmp -s $J $A'
  journal 1 'AUCUN TEST : rien à lancer'; lancer "$X/archiver-plan.sh"
  verifier "REQ043_AC2 AUCUN TEST : ancienne copie effacée" '[ $code = 0 ] && [ ! -e $A ]'
  journal 1 'FAIL tri'; "$X/archiver-plan.sh" >/dev/null; rm $J; lancer "$X/archiver-plan.sh"
  verifier "REQ043_AC2 pas de journal : ancienne copie effacée" '[ $code = 0 ] && [ ! -e $A ]'
fi

if t bump; then projet bu
  "$X/bump.sh" minor >/dev/null; lancer "$X/bump.sh" patch
  verifier "le plus fort est gardé" 'echo "$sortie" | grep -q "BUMP À LIVRER: minor" && [ "$(grep -c "^Bump à livrer" .kabiri/factory/plan.md)" = 1 ] && sed -n 2p .kabiri/factory/plan.md | grep -q "Bump à livrer: minor"'
  "$X/bump.sh" major >/dev/null
  verifier "major l emporte" 'grep -q "^Bump à livrer: major" .kabiri/factory/plan.md'
  T=.kabiri/factory/bump-du-ticket
  verifier "REQ091_AC6 hors de Kabiri : pas de bump du ticket" '[ ! -e $T ]'
  # Dans la copie d'un ticket, son propre changement est noté à part du plus fort des évolutions.
  for cas in patch:patch minor:minor patch:minor major:major minor:major; do
    KABIRI_PROJET=$TMP/projet lancer "$X/bump.sh" "${cas%:*}"
    verifier "REQ091_AC6 bump du ticket après ${cas%:*} : ${cas#*:}" '[ $code = 0 ] && [ "$(cat $T)" = "${cas#*:}" ] && grep -q "^Bump à livrer: major" .kabiri/factory/plan.md'
  done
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
  # Projet pris en charge dont les tests échouaient déjà : aucune livraison tant que la suite est rouge.
  projet rp; adopter; echo tout >ECHEC
  "$X/suite.sh" >/dev/null; "$X/archiver-plan.sh" >/dev/null
  echo x >>srv/a.rs; git commit -qam "feat: x"; "$X/suite.sh" >/dev/null
  lancer "$X/release.sh"
  verifier "REQ043_AC5 seuls échecs anciens : code 4, aucun tag" '[ -f .kabiri/factory/suite-avant.log ] && [ $code = 4 ] && echo "$sortie" | grep -q "SUITE: pas verte" && [ "$(git tag)" = v0.1.0 ]'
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
  verifier "déjà aligné" 'echo "$sortie" | grep -q "DÉJÀ ALIGNÉ: v0.1.0" && echo "$sortie" | grep -qx "VERSION ALIGNÉE: v0.1.0"'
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
  # La version que la construction tague (DEC-010) : sans tag, puis dans un projet déjà tagué.
  for cas in "aucun 1.0.0 v0.1.0" "v0.1.0 0.1.0 v0.2.0" "v1.2.0 1.2.0 v1.3.0"; do
    read -r tag manifeste attendue <<<"$cas"; projet "ve-$tag"
    printf '{\n  "name": "demo",\n  "version": "%s"\n}\n' "$manifeste" >package.json; git add -A; git commit -qm "chore: socle"
    git tag -d v0.1.0 >/dev/null; [ "$tag" = aucun ] || git tag "$tag"
    echo x >>srv/a.rs; git commit -qam "feat(T-001): socle"
    lancer "$X/version.sh" aligner
    verifier "tag $tag : $attendue annoncée, écrite et taguable" '[ $code = 0 ] && echo "$sortie" | grep -qx "VERSION ALIGNÉE: $attendue" && grep -q "\"version\": \"${attendue#v}\"" package.json && git tag "$attendue"'
  done
  lancer "$X/version.sh" aligner
  verifier "rien à livrer : la version déjà taguée" '[ $code = 0 ] && echo "$sortie" | grep -qx "VERSION ALIGNÉE: v1.3.0 (déjà taguée)"'
fi

if t version-avance; then projet va
  # Produit ancien : pubspec en 1.14.0+20 alors que les tags sont en v0.15.0. Jamais de retour en arrière.
  printf 'name: app\nversion: 1.14.0+20\n' >pubspec.yaml; git add -A; git commit -qm "feat: v"; git tag v0.15.0
  echo x >>srv/a.rs; git commit -qam "fix(T-002): x"; "$X/bump.sh" patch >/dev/null
  lancer "$X/version.sh" aligner
  verifier "base = manifeste au tag, build +1" 'grep -q "^version: 1.14.1+21" pubspec.yaml && echo "$sortie" | grep -q "base 1.14.0"'
  "$X/suite.sh" >/dev/null; lancer "$X/release.sh" --simuler
  verifier "la release ne rebumpe pas une version déjà alignée" 'echo "$sortie" | grep -q "VERSION: v1.14.1" && ! echo "$sortie" | grep -q "À ALIGNER"'
  # Le numéro de build est un nombre en base 10, jamais un texte évalué : « +texte, numéro attendu ».
  i=0
  for cas in '08 9' 'abc 1' '12abc 1' 'x[$(>temoin)] 1'; do
    read -r build attendu <<<"$cas"; i=$((i + 1))
    printf 'name: app\nversion: 1.0.0+%s\n' "$build" >pubspec.yaml
    lancer "$X/version.sh" ecrire "v2.0.$i"
    verifier "REQ076_AC1 REQ076_AC2 : +$build donne +$attendu, sans rien exécuter" '[ $code = 0 ] && [ ! -e temoin ] && grep -qxF "version: 2.0.$i+$attendu" pubspec.yaml'
  done
  printf 'name: app\nversion: 1.0.0\n' >pubspec.yaml
  lancer "$X/version.sh" ecrire v3.0.0
  verifier "sans numéro de build : la version reste sans +" '[ $code = 0 ] && grep -qxF "version: 3.0.0" pubspec.yaml'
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
  lancer env SURVEILLANCE_PAS=0.01 timeout 10 "$X/surveillance.sh" "$TMP/autre.jsonl"
  verifier "REQ105_AC2 REQ105_AC7 format inconnu : une alerte, puis arrêt pour réveiller l'orchestrateur" '[ $code = 0 ] && [ "$(echo "$sortie" | wc -l)" -eq 1 ] && echo "$sortie" | grep -q "^FORMAT DU JOURNAL INCONNU" && grep -q "\"activite\": {.*FORMAT DU JOURNAL INCONNU" .kabiri/factory/suivis/suivi.json'
  "$X/suivi.sh" activité x >/dev/null
  releve "$TMP/autre.jsonl" "FORMAT DU JOURNAL INCONNU" --format-connu
  verifier "REQ105_AC7 format déjà signalé : elle continue, muette" '[ -z "$sortie" ] && grep -q "\"activite\": {.*FORMAT DU JOURNAL INCONNU" .kabiri/factory/suivis/suivi.json'
  lancer env SURVEILLANCE_PAS=0.01 SURVEILLANCE_SILENCE=0 timeout 10 "$X/surveillance.sh" "$TMP/autre.jsonl" --format-connu
  verifier "REQ105_AC7 format déjà signalé : les autres alertes restent" 'echo "$sortie" | grep -q "^SANS ACTIVITÉ"'

  mkdir -p "$TMP/bin"; printf '#!/bin/sh\nprintf "4000\\tx\\n"\n' >"$TMP/bin/du"; chmod +x "$TMP/bin/du"
  lancer env PATH="$TMP/bin:$PATH" SURVEILLANCE_PAS=0.01 timeout 10 "$X/surveillance.sh" "$J"
  verifier "REQ105_AC2 données de test au-delà de la limite : alerte et arrêt" '[ $code = 0 ] && [ "$sortie" = "DONNÉES DE TEST: 4000 Mo (limite 3 Go)" ]'
  rm "$TMP/bin/du"

  # Fin de l'agent : le journal est donné par un lien, sa note est à côté du vrai fichier.
  mkdir "$TMP/agents"; A=$TMP/agents/agent-a1.jsonl; N=$TMP/agents/agent-a1.meta.json; L=$TMP/a1.output; ln -s "$A" "$L"
  note() { echo '{"agentType":"factory:developer","spawnDepth":1'"$1"'}' >"$N"; }
  dit() { echo '{"isSidechain":true,"message":{"role":"assistant","content":['"$1"']},"type":"assistant","uuid":"'"$RANDOM$RANDOM"'"'"${2:-}"'}' >>"$A"; }
  outil() { dit '{"type":"tool_use","id":"toolu_1","name":"'"$1"'","input":{"command":"'"$RANDOM"'"}}'; }
  attache() { echo '{"attachment":{"type":"x"},"type":"attachment"}' >>"$A"; }
  neuf() { : >"$A"; note; outil Bash; }
  rapport() { outil SubagentHandback; attache; note ',"finished":true'; }
  # veiller [VAR=…] : surveillance en arrière-plan ; continue_ [n] : n relevés de plus (2 : dix contrôles au moins)
  # sans qu'elle s'arrête, 1 pour la savoir lancée ;
  # arretee : elle s'arrête seule, code 0. Sa sortie dans $sortie.
  veiller() { env SURVEILLANCE_PAS=0.01 SURVEILLANCE_RELEVES=sortie "$@" timeout 10 "$X/surveillance.sh" "$L" >"$TMP/veille" 2>&1 & v=$!; }
  continue_() {
    local n; n=$(($(grep -c ACTIF "$TMP/veille") + ${1:-2}))
    while kill -0 $v 2>/dev/null && [ "$(grep -c ACTIF "$TMP/veille")" -lt $n ]; do sleep 0.01; done
    kill -0 $v 2>/dev/null
  }
  arretee() { wait $v; code=$?; sortie=$(cat "$TMP/veille"); [ $code = 0 ] && ! grep -qv '^ACTIF' "$TMP/veille"; }
  couper() { kill $v 2>/dev/null; wait $v 2>/dev/null; }

  neuf; "$X/suivi.sh" activité x >/dev/null
  env SURVEILLANCE_PAS=0.01 timeout 10 "$X/surveillance.sh" "$L" >"$TMP/veille" 2>&1 & v=$!
  while kill -0 $v 2>/dev/null && ! grep -q '"activite": {.*ACTIF' .kabiri/factory/suivis/suivi.json; do sleep 0.01; done
  rapport; verifier "REQ105_AC1 REQ105_AC3 du lancement à la fin de l'agent : rien d'écrit" 'arretee && [ -z "$sortie" ]'
  rm .kabiri/factory/suivis/suivi.json # les cas suivants se lisent sur la sortie : relevés plus rapides
  neuf; veiller; verifier "REQ105_AC4 agent au travail, entre deux appels : elle continue" continue_
  rapport; verifier "REQ105_AC3 agent fini : arrêt seul, sans alerte" arretee
  neuf; veiller; continue_ 1; dit '{"type":"text","text":"API Error"}' ',"isApiErrorMessage":true'; note ',"finished":true'
  verifier "REQ105_AC3 agent en échec : arrêt seul" arretee
  neuf; veiller; continue_ 1; outil Bash; note ',"finished":true'
  verifier "REQ105_AC3 agent au bout de ses tours, sans rapport : arrêt seul" arretee
  neuf; note ',"finished":true'; touch -t 202001010000 "$N"; veiller; continue_ 1; outil Bash
  verifier "REQ105_AC5 REQ105_AC6 note de fin plus vieille que le journal : elle continue" continue_; couper
  neuf; veiller; continue_ 1; echo '{"message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]},"type":"user","uuid":"i1"}' >>"$A"
  verifier "REQ105_AC3 agent arrêté (TaskStop) : arrêt seul" arretee
  neuf; veiller; continue_ 1; outil SubagentHandback; verifier "REQ105_AC6 rapport sans note de fin : elle continue" continue_; couper
  neuf; rm "$N"; veiller; continue_ 1; outil SubagentHandback; verifier "REQ105_AC6 note absente : elle continue" continue_
  echo '{"finis' >"$N"; verifier "REQ105_AC6 note illisible : elle continue" continue_; couper
  # Tour fini en attendant sa commande de fond : Claude Code note déjà « finished ».
  neuf; veiller; continue_ 1; dit '{"type":"text","text":"J’attends la fin des tests."}'; note ',"finished":true'
  verifier "REQ105_AC4 REQ105_AC6 agent qui attend sa commande de fond : elle continue" continue_
  note; outil Bash; rapport; verifier "REQ105_AC3 puis elle s'arrête avec son rapport" arretee
  # Reprise : la fin précédente est encore là, puis effacée par Claude Code.
  veiller; verifier "REQ105_AC5 agent repris, ancienne fin encore notée : elle continue" continue_
  note; outil Bash; verifier "REQ105_AC5 agent repris au travail : elle continue" continue_
  rapport; verifier "REQ105_AC5 agent repris puis fini : arrêt seul" arretee
  # Commande longue et muette : une commande limitée en cours dans le projet.
  neuf; (exec timeout -k 1 30 sleep 30) & c=$!
  sleep 0.3
  veiller SURVEILLANCE_SILENCE=0; verifier "REQ105_AC4 commande longue et muette : ni arrêt ni alerte" 'continue_ && ! grep -q "SANS ACTIVITÉ" "$TMP/veille"'
  kill $c; wait $c 2>/dev/null; wait $v; sortie=$(cat "$TMP/veille")
  verifier "REQ105_AC2 REQ105_AC6 commande finie, agent sans signe de fin : SANS ACTIVITÉ" 'echo "$sortie" | tail -1 | grep -q "^SANS ACTIVITÉ"'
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
  verifier "build : la dernière étape ne porte pas de numéro de version (DEC-010)" 'etape livraison | grep -q "\"titre\": \"Livraison\""'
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
  verifier "commande en cours : pas dans l'historique, version de la factory dans le suivi, aucune page posée" '! grep -q "^demande(" $HI && grep -q "^  \"factory\": \[\"$("$KABIRI_PROGRAMME" --version | cut -d" " -f2)\"\],$" .kabiri/factory/suivis/suivi.json && [ ! -e projet.html ] && valide'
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
  verifier "seule la tâche travaillée, avec ses phases" 'grep -q "\"id\": \"T-002\", .*\"phases\": \[{\"phase\": \"développement\", \"duree\": 300, \"usd\": 2.0000, \"tokens\": 1000000}, {\"phase\": \"relecture\", \"duree\": 2100, \"usd\": 8.0000, \"tokens\": 2000000}\]" $HI && ! grep -q "T-001\|T-003" $HI'
  s 10:41 message info "après la fin"; s 10:42 fin terminé
  verifier "commande close de nouveau : sa ligne est remplacée" '[ "$(grep -c "^demande(" $HI)" = 1 ] && grep -q "\"fin\": \"2026-01-01T10:42:00Z\"" $HI'
  s 11:00 début release; s 11:10 début review
  verifier "commande remplacée sans avoir fini : arrêtée, l'ancienne reste" '[ "$(grep -c "^demande(" $HI)" = 2 ] && grep -q "\"commande\": \"release\", \"arguments\": \"\", \"statut\": \"arrêté\"" $HI && historique_valide'
  sed -i.bak 's/"debut": "2026-01-01T10:00:00Z", "fin": "2026-01-01T10:42:00Z"/"debut": "2026-01-01T09:59:00Z", "fin": "2026-01-01T11:20:00Z"/' $HI
  s 11:20 fin terminé; l=$(grep -v 'T11:10:00Z' $HI); printf '%s\n' "$l" >$HI; s 11:30 début improve z
  verifier "commande importée (même fin, autre début) : pas archivée deux fois" '[ "$(grep -c "^demande(" $HI)" = 2 ]'
  s 12:00 début adopt; s 12:00 étape reperage en-cours
  verifier "REQ036_AC7 : suivi d'une prise en charge conforme au schéma" '[ "$(champ commande)" = adopt ] && etape reperage | grep -q "\"titre\": \"Repérage\"" && valide'
  s 12:01 fin terminé
  verifier "REQ036_AC7 : sa ligne d'historique conforme au schéma" 'grep -q "\"commande\": \"adopt\"" $HI && historique_valide'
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
  verifier "tâche du commit, avec son agent et ses phases" 'grep -q "\"id\": \"T-001\", \"titre\": \"Le ..titre..\", .*\"debut\": \"2026-01-01T09:05:00Z\", \"fin\": \"2026-01-01T09:10:00Z\", .*\"agent\": \"developer\", \"modele\": \"claude-sonnet-5-6\", .*\"phase\": \"développement\", \"duree\": 180, \"usd\": 2.0000, \"tokens\": 1000000}, {\"phase\": \"relecture\", \"duree\": 120" $HI'
  cp $HI "$TMP/hi.js"; lancer env CLAUDE_CONFIG_DIR="$CCD" CLAUDE_CODE_SESSION_ID=b2 "$X/suivi.sh" début improve z
  verifier "une seule fois" '! echo "$sortie" | grep -q HISTORIQUE && cmp -s $HI "$TMP/hi.js"'
  rm -r .kabiri/factory/suivis; lancer env CLAUDE_CONFIG_DIR="$TMP/rien" CLAUDE_CODE_SESSION_ID= "$X/suivi.sh" début improve z
  verifier "sans transcription : historique vide, la commande démarre" '[ $code = 0 ] && grep -q "^projet(" $HI && ! grep -q "^demande(" $HI && [ "$(champ statut)" = en-cours ]'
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

if t adopt-depart; then
  E=.kabiri/factory/prise-en-charge.tsv
  arrete() { [ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*$1"; }
  mkdir -p "$TMP/nu" && cd "$TMP/nu" || exit 1
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 hors d'un dépôt git : arrêt expliqué, rien d'écrit" 'arrete "racine d.un dépôt git" && [ -z "$(ls -A)" ]'
  git init -q
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 aucun commit : arrêt, rien d'écrit" 'arrete "aucun commit" && [ "$(ls -A)" = .git ]'
  projet_existant ad; cd src || exit 1
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 sous-dossier : arrêt, rien d'écrit" 'arrete "pas la racine" && [ ! -e .kabiri ] && [ ! -e ../.kabiri ]'
  cd "$P" || exit 1; echo n >neuf.txt
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 fichier non suivi : arrêt qui le nomme, rien d'écrit" 'arrete "non commités.*neuf.txt" && [ ! -e .kabiri ]'
  rm neuf.txt; echo b >>src/a.txt
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 fichier suivi modifié : arrêt, rien d'écrit" 'arrete "non commités.*src/a.txt" && [ ! -e .kabiri ]'
  git add src/a.txt
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC1 modification indexée, sur « tests » : arrêt, rien lancé ni écrit" 'arrete "non commités.*src/a.txt" && [ ! -e .kabiri ] && [ ! -e .trace ]'
  git reset -q --hard
  lancer "$X/adopt.sh"; verifier "sans sous-commande : erreur d'usage" '[ $code = 2 ] && [ ! -e .kabiri ]'
  lancer "$X/adopt.sh" autre; verifier "sous-commande inconnue : erreur d'usage" '[ $code = 2 ] && echo "$sortie" | grep -q "usage : adopt.sh" && [ ! -e .kabiri ]'

  # Kabiri gère déjà le projet : rien n'est ajouté à sa mémoire.
  mkdir -p .kabiri/factory; echo 'Produit: demo' >.kabiri/factory/plan.md
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 plan sans « Origine: code existant » : déjà géré" 'arrete "gère déjà" && [ "$(find .kabiri -type f)" = .kabiri/factory/plan.md ]'
  rm .kabiri/factory/plan.md; echo x >.kabiri/factory/spec.md
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 spec.md sans plan : déjà géré" 'arrete "gère déjà" && [ ! -e .kabiri/.gitignore ]'
  rm .kabiri/factory/spec.md; mkdir .kabiri/specs; echo idée >.kabiri/specs/produit.md
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 spécification écrite sans plan : déjà géré" 'arrete "gère déjà" && [ ! -e .kabiri/.gitignore ]'
  : >.kabiri/specs/produit.md; rmdir .kabiri/factory; echo 4000 >.kabiri/port
  lancer "$X/adopt.sh" etat
  verifier "port, instance et spécification vide ne gênent pas : repérage, mémoire ignorée de git" '[ $code = 0 ] && [ "$sortie" = "ÉTAPE: reperage" ] && [ -d .kabiri/factory ] && [ "$(cat .kabiri/.gitignore)" = "*" ] && [ -z "$(git status --porcelain)" ]'

  # Reprise : la première étape non finie.
  etape_est() { lancer "$X/adopt.sh" etat; [ $code = 0 ] && [ "$sortie" = "ÉTAPE: $1" ]; }
  : >.kabiri/factory/decisions.md
  verifier "REQ037_AC5 sans plan.md : repérage" 'etape_est reperage'
  repere; rm .kabiri/factory/decisions.md
  verifier "REQ037_AC5 sans decisions.md : repérage" 'etape_est reperage'
  repere
  verifier "REQ037_AC5 repérage fini : tests" 'etape_est tests'
  echo testé >$E
  for f in spec plan-archive preparation; do
    for g in spec plan-archive preparation; do echo x >.kabiri/factory/$g.md; done; rm .kabiri/factory/$f.md
    verifier "REQ037_AC5 sans $f.md : exigences" 'etape_est exigences'
  done
  exigences
  verifier "REQ037_AC5 sans tag : version" 'etape_est version'
  git checkout -q -b autre; git commit -q --allow-empty -m ailleurs; git tag v2.0.0; git checkout -q -
  verifier "REQ037_AC5 tag hors de HEAD : version" 'etape_est version'
  git tag v1.0.0
  verifier "REQ037_AC5 tag atteignable : clôture" 'etape_est cloture'
  echo '- Hypothèse à confirmer: a' >>.kabiri/factory/spec.md
  verifier "REQ037_AC5 hypothèse à confirmer dans spec.md : version" 'etape_est version'
  exigences; echo 'Hypothèse à confirmer: b' >.kabiri/factory/decisions.md
  verifier "REQ037_AC5 hypothèse à confirmer dans decisions.md : version" 'etape_est version'

  "$X/suivi.sh" début adopt >/dev/null; echo fini >>$E
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC1 prise en charge finie : arrêt, consigné en alerte dans le suivi" 'arrete "déjà pris en charge" && grep -q "\"niveau\": \"alerte\", .*\"source\": \"adopt\", \"texte\": \".*déjà pris en charge" .kabiri/factory/suivis/suivi.json'
fi

if t adopt-tests; then
  E=.kabiri/factory/prise-en-charge.tsv
  trace() { paste -sd'|' .trace; }
  note() { grep -qx "$1" $E; }

  projet_existant rouge; repere; printf 'installer\ntout\n' >ECHEC
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC4 installation en échec et suite rouge : signalées, la prise en charge continue" '[ $code = 0 ] && echo "$sortie" | grep -q "^INSTALLATION: en échec (code 1)" && echo "$sortie" | grep -q "^SUITE: rouge" && echo "$sortie" | grep -q "lancé : tout" && grep -q "lancé : installer" .kabiri/factory/install.log && note testé'
  verifier "REQ037_AC4 la suite est lancée une fois, après l'installation" '[ "$(trace)" = "installer|tout" ]'
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC4_AC5 relance : ni installation ni suite, résultat redonné" '[ $code = 0 ] && [ "$(trace)" = "installer|tout" ] && echo "$sortie" | grep -q "^INSTALLATION: en échec (code 1)" && echo "$sortie" | grep -q "^SUITE: déjà lancée" && echo "$sortie" | grep -q "lancé : tout" && [ "$(grep -cx testé $E)" = 1 ] && [ "$(grep -cx lancé $E)" = 1 ]'
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC5 après les tests : exigences" '[ "$sortie" = "ÉTAPE: exigences" ]'

  projet_existant aucun; repere 'timeout -k 10 60 true' "timeout -k 10 10 bash -c 'echo \"AUCUN TEST : rien\"; ps -o args= -p \$PPID; exit 1'"
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC4 aucun test : signalé, la prise en charge continue, limite portée à 30 minutes" '[ $code = 0 ] && echo "$sortie" | grep -q "^INSTALLATION: réussie" && echo "$sortie" | grep -q "^SUITE: rouge" && echo "$sortie" | grep -q "^AUCUN TEST : rien" && echo "$sortie" | grep -q "^timeout -k 10 1800 " && note testé'

  projet_existant coupe; repere '' "timeout -k 10 60 sh -c 'exit 124'"
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC4 suite coupée par la limite de temps : signalée, la prise en charge continue" '[ $code = 0 ] && echo "$sortie" | grep -q "^SUITE: rouge (limite de temps atteinte)" && note testé'

  projet_existant modif; repere '' "timeout -k 10 60 sh -c 'sh t.sh tout; echo x >>src/a.txt; echo y >t.sh; echo j >journal.log'"
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC2 suite qui modifie des fichiers suivis : arrêt qui les nomme, sans les restaurer" '[ $code = 3 ] && echo "$sortie" | grep -qx "MODIFIÉ: src/a.txt" && echo "$sortie" | grep -qx "MODIFIÉ: t.sh" && echo "$sortie" | grep -q "^ARRÊT: .*src/a.txt, t.sh.*[Rr]estaure.*commite" && [ "$(paste -sd"|" src/a.txt)" = "a|x" ] && [ "$(cat t.sh)" = y ]'
  verifier "REQ037_AC2_AC3 faits notés avant l'arrêt, fichier non suivi exclu" 'note testé && note "modifié	src/a.txt" && note "exclu	journal.log" && echo "$sortie" | grep -qx "EXCLU: journal.log"'
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC2 toujours modifié : « etat » s'arrête et le nomme" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*src/a.txt"'
  git checkout -q src/a.txt t.sh
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC2 dépôt remis en ordre : la commande continue" '[ $code = 0 ] && [ "$sortie" = "ÉTAPE: exigences" ]'
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC2 sans relancer les tests" '[ $code = 0 ] && [ "$(trace)" = "installer|tout" ]'
  echo n >humain.txt
  lancer "$X/adopt.sh" etat
  verifier "fichier non suivi ajouté après les tests : non commité, pas exclu" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: fichiers non commités.*humain.txt" && ! grep -q humain .git/info/exclude'

  projet_existant inst; repere "timeout -k 10 60 sh -c 'sh t.sh installer; echo x >>src/a.txt'"
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC2 installation qui modifie un fichier suivi : arrêt avant la suite" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*src/a.txt" && [ "$(trace)" = installer ] && note "installé	0" && ! note testé'
  git commit -qam "remis en ordre"
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC2_AC5 modification commitée : la suite est lancée, l'installation non refaite" '[ $code = 0 ] && [ "$(trace)" = "installer|tout" ] && note testé'

  # Noms à protéger, dossier, exclusion déjà remplie sans saut de ligne final.
  projet_existant excl
  cat >"$TMP/creer.sh" <<'C'
for n in 'avec espace [1].log' 'etoile*.log' 'quoi?.log' 'anti\slash' 'fin  ' 'dossier neuf/f'; do mkdir -p "$(dirname "$n")"; echo >"$n"; done
mkdir -p .test-data; echo >.test-data/x
C
  repere 'timeout -k 10 60 touch deps.lock' "timeout -k 10 60 sh $TMP/creer.sh"
  mkdir -p .git/info; printf '*.bak' >.git/info/exclude
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC3 fichiers laissés : exclus, dépôt propre, .gitignore intact" '[ $code = 0 ] && [ -z "$(git status --porcelain)" ] && [ "$(paste -sd"|" .gitignore)" = ".trace|ECHEC" ]'
  verifier "REQ037_AC3 lignes d exclusion protégées, .test-data/ comprise" '(for l in "*.bak" ".test-data/" "/deps.lock" "/avec espace \[1].log" "/etoile\*.log" "/quoi\?.log" "/anti\\\\slash" "/fin\\ \\ " "/dossier neuf/"; do grep -qxF -- "$l" .git/info/exclude || { echo "absente : $l"; exit 1; }; done)'
  verifier "REQ037_AC3 chaque fichier nommé" 'echo "$sortie" | grep -qxF "EXCLU: avec espace [1].log" && echo "$sortie" | grep -qxF "EXCLU: dossier neuf/" && note "exclu	etoile\*.log"'
  echo >'etoileX.log'; echo >'avec espace 1.log'; echo >'quoiX.log'
  verifier "REQ037_AC3 un nom spécial n exclut que lui" '[ "$(git ls-files --others --exclude-standard | wc -l)" = 3 ]'
  rm 'etoileX.log' 'avec espace 1.log' 'quoiX.log'
  cp .git/info/exclude "$TMP/avant"; lancer "$X/adopt.sh" tests
  verifier "REQ037_AC3 sans doublon" '[ $code = 0 ] && cmp -s .git/info/exclude "$TMP/avant" && [ -z "$(sort .git/info/exclude | uniq -d)" ] && [ -z "$(sort $E | uniq -d)" ]'

  # Coupure après full-test.log et avant « testé ».
  projet_existant coupure; repere; "$X/adopt.sh" tests >/dev/null
  sed -i.bak '/^testé$/d' $E; echo r >reste.log
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC5 coupée avant « testé » : étape tests, malgré les fichiers laissés" '[ $code = 0 ] && [ "$sortie" = "ÉTAPE: tests" ]'
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC5 reprise : ni installation ni suite, fichiers exclus" '[ $code = 0 ] && [ "$(trace)" = "installer|tout" ] && note testé && note "exclu	reste.log" && echo "$sortie" | grep -q "^SUITE: déjà lancée"'

  # Coupure pendant les exclusions qui suivent la suite : un faux git tue adopt.sh à ce moment.
  projet_existant tuee; repere '' "timeout -k 10 60 sh -c 'sh t.sh tout; echo r >reste.log'"
  mkdir "$TMP/faux-git"
  printf '%s\n' '#!/bin/sh' 'if [ "$1 $2" = "ls-files --others" ] && [ -f .kabiri/factory/full-test.log ]; then kill -9 "$(cat "$PID")"; exit 1; fi' \
    "exec $(command -v git) \"\$@\"" >"$TMP/faux-git/git"
  chmod +x "$TMP/faux-git/git"
  lancer env PATH="$TMP/faux-git:$PATH" PID="$TMP/pid" bash -c 'echo $$ >"$PID"; exec "$0" tests' "$X/adopt.sh"
  verifier "REQ037_AC5 tuée pendant les exclusions de la suite : « testé » pas encore noté" '[ $code = 137 ] && ! note testé && [ "$(trace)" = "installer|tout" ]'
  lancer "$X/adopt.sh" tests
  verifier "REQ037_AC3_AC5 reprise : fichiers de la suite exclus, sans la relancer" '[ $code = 0 ] && [ "$(trace)" = "installer|tout" ] && note testé && note "exclu	reste.log" && [ -z "$(git status --porcelain)" ]'

  if command -v flock >/dev/null; then
    projet_existant verrou; repere
    lancer flock .kabiri/factory/.tests.lock "$X/adopt.sh" tests
    verifier "autre test en cours : code 75, « testé » non noté" '[ $code = 75 ] && echo "$sortie" | grep -q "TESTS DÉJÀ EN COURS" && ! note testé && [ "$(trace)" = installer ]'
    lancer "$X/adopt.sh" tests
    verifier "REQ037_AC5 ensuite : la suite seule est lancée" '[ $code = 0 ] && [ "$(trace)" = "installer|tout" ]'
  fi
fi

if t adopt-verifier; then
  E=.kabiri/factory/prise-en-charge.tsv F=.kabiri/factory
  projet_existant av; depot_distant
  depart=$(git rev-parse HEAD; git for-each-ref; git status --porcelain; git ls-files -s)
  distant=$(git -C "$P.git" for-each-ref)
  repere; "$X/adopt.sh" tests >/dev/null; exigences
  lancer "$X/verifier-plan.sh"
  verifier "REQ036_AC2 prise en charge conforme : verifier-plan.sh passe" '[ $code = 0 ] && [ "$(echo "$sortie" | tail -1)" = "VERDICT: OK" ]'
  lancer "$X/adopt.sh" verifier
  verifier "REQ036_AC2 prise en charge conforme : adopt.sh verifier passe" '[ $code = 0 ] && [ "$(echo "$sortie" | tail -1)" = "VERDICT: OK" ]'

  # Un défaut à la fois sur ce même projet.
  seul() { [ $code = 1 ] && echo "$sortie" | grep -q "^DÉFAUT: .*$1" && echo "$sortie" | grep -qx "VERDICT: 1 défauts"; }
  casse() { cp "$F/$1" "$TMP/sauve"; sed "$2" "$TMP/sauve" >"$F/$1"; lancer "$X/adopt.sh" verifier; cp "$TMP/sauve" "$F/$1"; }
  casse plan.md 's/^Produit: demo/Produit: Démo/'
  verifier "REQ036_AC2 nom du produit invalide : refusé" 'seul "Produit:"'
  casse plan.md 's/^\(- install:\) timeout -k 10 60 /\1 /'
  verifier "REQ036_AC2 commande sans limite de temps : refusée" 'seul "install : pas de limite de temps"'
  casse plan.md '/^- test:/s/.*/- test: timeout -k 10 60 sh t.sh tout/'
  verifier "REQ036_AC2 test hors de .test-data/ : refusé" 'seul "test : n.écrit pas dans .test-data"'
  casse spec.md '/^Source:/d'
  verifier "REQ036_AC3 exigence sans Source: : refusée et nommée" 'seul "REQ-001.*Source:"'
  casse spec.md 's/^Source:.*/Source:  /'
  verifier "REQ036_AC3 Source: vide : refusée" 'seul "REQ-001.*Source:"'
  casse plan.md 's/^## Tâches/## Tâches\n### T-002 — x\nStatut: fait\nREQ: aucune/'
  verifier "REQ036_AC3 tâche dans plan.md : refusée et nommée" 'seul "plan.md.*tâche.*T-002"'
  casse plan.md '/^Origine:/d'
  verifier "REQ036_AC3 sans « Origine: code existant » : refusé" 'seul "Origine: code existant"'
  casse plan-archive.md 's/Existant pris en charge/Autre/'
  verifier "REQ036_AC3 sans la tâche « Existant pris en charge » : refusé" 'seul "Existant pris en charge.*absente"'
  casse plan-archive.md 's/^Statut: fait/Statut: à-faire/'
  verifier "REQ036_AC3 tâche « Existant pris en charge » non faite : refusée" '[ $code = 1 ] && echo "$sortie" | grep -q "^DÉFAUT: .*Existant pris en charge.*absente"'
  casse plan-archive.md 's/ · AC-001-2 sans test//'
  verifier "REQ036_AC3 critère sans « testé » ni « sans test » : refusé et nommé" 'seul "AC-001-2.*testé.*sans test"'
  casse plan-archive.md 's/AC-001-2 sans test/AC-001-2 à voir/'
  verifier "REQ036_AC3 autre mention que « testé » ou « sans test » : refusée" 'seul "AC-001-2"'
  rm $F/plan-archive.md; lancer "$X/adopt.sh" verifier
  verifier "REQ036_AC3 sans plan-archive.md : tâche absente signalée" '[ $code = 1 ] && echo "$sortie" | grep -q "^DÉFAUT: .*Existant pris en charge.*absente"'
  exigences

  # Aucun test : la commande échoue en le disant ; une suite verte sans aucun critère testé est refusée.
  sans='s/AC-001-1 testé (tests\/x)/AC-001-1 sans test/'
  verifier "REQ036_AC4 suite verte avec un critère testé : acceptée" 'head -1 $F/full-test.log | grep -q " exit: 0 "'
  casse plan-archive.md "$sans"
  verifier "REQ036_AC4 suite verte et tous les critères « sans test » : refusée" 'seul "suite verte.*sans test.*AUCUN TEST"'
  sed -i.bak '1s/ exit: 0 / exit: 1 /' $F/full-test.log
  casse plan-archive.md "$sans"
  verifier "REQ036_AC4 suite rouge et tous les critères « sans test » : acceptée" '[ $code = 0 ] && [ "$(echo "$sortie" | tail -1)" = "VERDICT: OK" ]'
  mv $F/full-test.log.bak $F/full-test.log

  # Longueur et contenu de preparation.md.
  cp $F/preparation.md "$TMP/preparation"
  rm $F/preparation.md; lancer "$X/adopt.sh" verifier
  verifier "REQ036_AC6 preparation.md absent : refusé" 'seul "preparation.md.*vide"'
  printf ' \n\t\n' >$F/preparation.md; lancer "$X/adopt.sh" verifier
  verifier "REQ036_AC6 preparation.md vide : refusé" 'seul "preparation.md.*vide"'
  mots='CARTE.md .test-data/ .gitignore limite de temps JUnit duplication '
  plein=$(printf '%*s' $((4000 - ${#mots} - 2)) '' | sed 's/ /é/g')
  printf '\n  %s😀%s \n\n' "$mots" "$plein" >$F/preparation.md
  for l in C C.UTF-8; do
    lancer env LC_ALL=$l "$X/adopt.sh" verifier
    verifier "REQ036_AC6 4 000 caractères (é pour 1, émoji pour 2, blancs du bord ôtés), LC_ALL=$l : accepté" '[ $code = 0 ]'
  done
  printf '%s😀%sé\n' "$mots" "$plein" >$F/preparation.md
  lancer env LC_ALL=C.UTF-8 "$X/adopt.sh" verifier
  verifier "REQ036_AC6 4 001 caractères : refusé" 'seul "preparation.md.*4001 caractères"'
  for m in CARTE.md .test-data/ .gitignore 'limite de temps' JUnit duplication; do
    sed "s|$m|autre|" "$TMP/preparation" >$F/preparation.md; lancer "$X/adopt.sh" verifier
    verifier "REQ036_AC6 sans « $m » : refusé et nommé" 'seul "preparation.md.*« $m »"'
  done
  cp "$TMP/preparation" $F/preparation.md; cp $E "$TMP/faits"
  printf 'exclu\tavec espace [1].log\nmodifié\tsrc/a.txt\n' >>$E; lancer "$X/adopt.sh" verifier
  verifier "REQ036_AC6 fichiers exclu et modifié non cités : refusés et nommés" '[ $code = 1 ] && echo "$sortie" | grep -qF "avec espace [1].log" && echo "$sortie" | grep -q "^DÉFAUT: .*src/a.txt" && echo "$sortie" | grep -qx "VERDICT: 2 défauts"'
  echo 'Voir avec espace [1].log et src/a.txt.' >>$F/preparation.md; lancer "$X/adopt.sh" verifier
  verifier "REQ036_AC6 fichiers cités : accepté" '[ $code = 0 ]'
  cp "$TMP/preparation" $F/preparation.md; cp "$TMP/faits" $E

  # Reprise : des fichiers en défaut ramènent aux exigences, sans rien refaire.
  sed -i.bak '/^Source:/d' $F/spec.md; rm $F/spec.md.bak; cat $F/spec.md $F/plan-archive.md $F/preparation.md >"$TMP/avant"
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC5 exigences en défaut : étape exigences, avec les défauts" '[ $code = 0 ] && [ "$(echo "$sortie" | head -1)" = "ÉTAPE: exigences" ] && echo "$sortie" | grep -q "^DÉFAUT: .*Source:" && [ "$(echo "$sortie" | wc -l)" = 2 ]'
  verifier "REQ037_AC5 ni installation ni suite refaites, fichiers laissés tels quels" '[ "$(paste -sd"|" .trace)" = "installer|tout" ] && cat $F/spec.md $F/plan-archive.md $F/preparation.md | cmp -s - "$TMP/avant"'

  # Clôture : refusée tant qu'il manque quelque chose.
  git tag v0.1.0
  lancer "$X/adopt.sh" clore
  verifier "REQ036_AC3 clôture avec un défaut : refusée, défaut nommé" '[ $code = 3 ] && echo "$sortie" | grep -q "^DÉFAUT: .*Source:" && echo "$sortie" | grep -q "^ARRÊT: " && ! grep -qx fini $E'
  exigences; git tag -d v0.1.0 >/dev/null
  lancer "$X/adopt.sh" clore
  verifier "REQ037_AC5 clôture sans tag : refusée" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*tag" && ! grep -qx fini $E'
  lancer "$X/adopt.sh" tag v0.1.0; echo b >>src/a.txt
  lancer "$X/adopt.sh" clore
  verifier "REQ037_AC6 clôture avec un fichier modifié : refusée" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*src/a.txt" && ! grep -qx fini $E'
  git checkout -q src/a.txt
  lancer "$X/adopt.sh" clore
  verifier "REQ037_AC6 clôture" '[ $code = 0 ] && grep -qx fini $E'
  verifier "REQ037_AC6 à la fin : HEAD, branches et fichiers du départ, aucun commit, rien de poussé" '[ "$(git rev-parse HEAD; git for-each-ref | grep -v refs/tags/; git status --porcelain; git ls-files -s)" = "$depart" ] && [ "$(git -C "$P.git" for-each-ref)" = "$distant" ]'
  printf '%s\n' '### T-002 — évolution' 'Statut: à-faire' 'REQ: REQ-001' >>$F/plan.md
  lancer "$X/adopt.sh" etat
  verifier "REQ037_AC6 finie : pas de relance, même après des évolutions" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: projet déjà pris en charge"'

  # Versions des manifestes.
  projet_existant avm
  printf '{\n  "name": "demo",\n  "version": "1.2.0"\n}\n' >package.json
  printf '[package]\nname = "demo"\nversion = "2.0.0"\n' >Cargo.toml
  mkdir app outil; printf 'name: demo\nversion: 1.2.0+7\n' >app/pubspec.yaml; printf '{\n  "name": "outil"\n}\n' >outil/package.json
  git add -A && git commit -qm manifestes; repere; exigences
  lancer "$X/adopt.sh" verifier
  verifier "REQ036_AC5 versions différentes : refusées, manifestes nommés, celui sans version ignoré" 'seul "package.json 1.2.0" && seul "Cargo.toml 2.0.0" && seul "app/pubspec.yaml 1.2.0+7" && seul "Fichiers de version:" && ! echo "$sortie" | grep -q outil'
  casse plan.md 's/^Origine:.*/&\nFichiers de version: package.json, app\/pubspec.yaml/'
  verifier "REQ036_AC5 « Fichiers de version: » limité au produit, +build ignoré : accepté" '[ $code = 0 ] && [ "$(echo "$sortie" | tail -1)" = "VERDICT: OK" ]'

  # AC4 : un projet sans test.
  projet_existant avs; repere '' "rm -rf .test-data && mkdir .test-data && TMPDIR=\$PWD/.test-data timeout -k 10 10 bash -c 'echo \"AUCUN TEST : rien\"; exit 1'"
  lancer "$X/adopt.sh" tests; exigences; sed -i.bak 's/testé (tests\/x)/sans test/' $F/plan-archive.md; rm $F/plan-archive.md.bak
  verifier "REQ036_AC4 sans test : la suite échoue et écrit « AUCUN TEST »" 'echo "$sortie" | grep -q "^SUITE: rouge" && grep -q "^AUCUN TEST : rien" $F/full-test.log'
  lancer "$X/adopt.sh" verifier
  verifier "REQ036_AC4 sans test et suite rouge : conforme" '[ $code = 0 ]'
fi

if t adopt-version; then
  refs() { git rev-parse HEAD; git for-each-ref; git status --porcelain; }
  # nouveau <projet> : projet existant repéré, sans manifeste ni tag.
  nouveau() { projet_existant "$1"; repere; }
  commit() { git add -A && git commit -qm x; }
  ailleurs() { git checkout -q -b ailleurs; git commit -q --allow-empty -m ailleurs; for x in "$@"; do git tag "$x"; done; git checkout -q -; }
  propose() { lancer "$X/adopt.sh" version; [ $code = 0 ] && [ "$sortie" = "VERSION PROPOSÉE: $1" ]; }

  nouveau v1
  verifier "REQ038_AC2 sans aucune version : v0.1.0" 'propose "v0.1.0 (aucune version trouvée)"'
  printf '{\n  "version": "0.0.0"\n}\n' >package.json; commit
  verifier "REQ038_AC2 0.0.0 seule : v0.1.0" 'propose "v0.1.0 (aucune version trouvée)"'
  printf '{\n  "version": "1.2.3"\n}\n' >package.json; commit
  verifier "REQ038_AC2 manifeste seul : sa version, et d'où elle vient" 'propose "v1.2.3 (package.json)"'
  printf 'name: demo\nversion: 1.4.0-beta.2+7\n' >pubspec.yaml; commit
  verifier "REQ038_AC2 version d essai et numéro de build retirés, la plus grande" 'propose "v1.4.0 (pubspec.yaml)"'
  git tag 1.4.0; git tag web-v9.0.0; git tag v9.0.0-rc1
  verifier "REQ038_AC2_AC3 tag sans « v » sur HEAD : même version ; autres formes ignorées" 'propose "v1.4.0 (pubspec.yaml, tag 1.4.0)"'
  git tag 1.5.0
  verifier "REQ038_AC2 tag sans « v » plus grand que les manifestes" 'propose "v1.5.0 (tag 1.5.0)"'

  nouveau v2; ailleurs 1.5.0
  verifier "REQ038_AC3 tag sans « v » ailleurs que sur HEAD : version corrective suivante" 'propose "v1.5.1 (tag 1.5.0 ; 1.5.0 déjà prise)"'
  git tag 1.5.1 ailleurs
  verifier "REQ038_AC3 corrective déjà prise aussi : la suivante" 'propose "v1.5.2 (tag 1.5.1 ; 1.5.1 déjà prise)"'

  nouveau v3; depot_distant; printf '{\n  "version": "1.0.0"\n}\n' >package.json; commit; ailleurs v2.3.4 v1.0.0-web
  verifier "REQ038_AC2_AC3 plus grand tag vX.Y.Z sur une autre branche : la suivante" 'propose "v2.3.5 (tag v2.3.4 ; 2.3.4 déjà prise)"'
  avant=$(refs; git -C "$P.git" for-each-ref)
  for v in '' 1.2 v1.2.3-beta abc 'v3.0.0 x' 03.0.0 $'3.0.0\nx' vv3.0.0; do
    lancer "$X/adopt.sh" tag "$v"
    verifier "REQ038_AC4 version mal écrite « $v » : refusée, rien posé" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*mal écrite" && [ "$(refs; git -C "$P.git" for-each-ref)" = "$avant" ]'
  done
  lancer "$X/adopt.sh" tag 2.3.4
  verifier "REQ038_AC4 version déjà prise : refusée" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*v2.3.4.*déjà prise" && [ "$(refs; git -C "$P.git" for-each-ref)" = "$avant" ]'
  git tag 3.0.0 ailleurs; avant=$(refs; git -C "$P.git" for-each-ref)
  lancer "$X/adopt.sh" tag v3.0.0
  verifier "REQ038_AC4 prise sans « v » sur un autre commit : refusée" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*3.0.0.*déjà prise" && [ "$(refs; git -C "$P.git" for-each-ref)" = "$avant" ]'
  lancer "$X/adopt.sh" tag v2.0.0
  verifier "REQ038_AC4 pas plus grande que tous les tags : refusée" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*v2.0.0.*plus grande.*v2.3.4" && [ "$(refs; git -C "$P.git" for-each-ref)" = "$avant" ]'
  echo b >>src/a.txt; lancer "$X/adopt.sh" tag v4.0.0
  verifier "REQ038_AC4 arbre non propre : refusé, rien posé" '[ $code = 3 ] && echo "$sortie" | grep -q "^ARRÊT: .*non commités" && ! git rev-parse -q --verify refs/tags/v4.0.0 >/dev/null'
  git checkout -q src/a.txt
  tete=$(git rev-parse HEAD) distant=$(git -C "$P.git" for-each-ref)
  lancer "$X/adopt.sh" tag 4.0.0
  verifier "REQ038_AC4 sans « v » : tag v4.0.0 simple sur HEAD, sans commit ni push" '[ $code = 0 ] && [ "$(git rev-parse v4.0.0)" = "$tete" ] && [ "$(git cat-file -t refs/tags/v4.0.0)" = commit ] && [ "$(git rev-parse HEAD)" = "$tete" ] && [ -z "$(git status --porcelain)" ] && [ "$(git -C "$P.git" for-each-ref)" = "$distant" ]'
  avant=$(refs)
  lancer "$X/adopt.sh" version
  verifier "REQ038_AC1 tag atteignable : aucune version proposée" '[ $code = 0 ] && [ "$sortie" = "TAG: v4.0.0 (atteignable) : rien à poser" ]'
  lancer "$X/adopt.sh" tag v5.0.0
  verifier "REQ038_AC1 tag atteignable : aucun tag posé" '[ $code = 0 ] && [ "$sortie" = "TAG: v4.0.0 (atteignable) : rien à poser" ] && [ "$(refs)" = "$avant" ]'

  nouveau v4; git tag 1.0.0
  lancer "$X/adopt.sh" tag v1.0.0
  verifier "REQ038_AC4 avec « v », déjà sans « v » sur HEAD : posé" '[ $code = 0 ] && [ "$(git rev-parse v1.0.0)" = "$(git rev-parse HEAD)" ]'
  lancer "$X/adopt.sh" tag
  verifier "tag sans version : erreur d'usage" '[ $code = 2 ] && echo "$sortie" | grep -q "usage : adopt.sh"'
  rm .kabiri/factory/plan.md
  lancer "$X/adopt.sh" version
  verifier "sans plan.md : erreur d'usage" '[ $code = 2 ] && echo "$sortie" | grep -q "^ERREUR: pas de "'
fi

echo "$ok réussis, $ko échoués"
[ $ko = 0 ]
