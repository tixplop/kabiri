# shellcheck shell=bash
# Fonctions communes aux scripts de la factory. À sourcer depuis la racine du projet
# (le dossier qui contient .kabiri/factory/, à côté du code). Aucune dépendance hors bash, git, awk, coreutils.

F=.kabiri/factory
PLAN=$F/plan.md
SPEC=$F/spec.md
ARBRE_VIDE=4b825dc642cb6eb9a060e54bf8d69288fbee4904 # arbre git vide : base du diff avant le premier commit

S=. # dépôt produit : la racine du projet

# Lancé depuis un sous-dossier : remonte à la racine du projet. Jamais vers un autre projet : un dossier qui a son
# propre .git ou .kabiri/ sans plan arrête la remontée.
if [ ! -f "$PLAN" ]; then
  _d=$(pwd -P)
  while [ "$_d" != / ]; do
    if [ -f "$_d/$PLAN" ]; then cd "$_d"; break; fi
    if [ -e "$_d/.git" ] || [ -e "$_d/.kabiri" ]; then break; fi
    _d=$(dirname "$_d")
  done
  unset _d
fi
# La mémoire vit dans le dossier du code : elle s'ignore elle-même, sinon « git add -A » la commiterait.
if [ -d .kabiri ] && [ ! -f .kabiri/.gitignore ]; then echo '*' >.kabiri/.gitignore; fi

erreur() { echo "ERREUR: $*" >&2; suivi message erreur "$*"; exit 2; }

# suivi <action> … : consigne dans .kabiri/factory/suivis/suivi.json (suivi.sh), seulement si une commande y est
# suivie ; silencieux, ne fait jamais échouer le script appelant. Source : le nom du script appelant.
suivi() {
  [ -z "${SUIVI_INTERNE:-}" ] && [ -f "$F/suivis/suivi.json" ] || return 0
  SUIVI_SOURCE=${SUIVI_SOURCE:-$(basename "$0" .sh)} bash "$(dirname "${BASH_SOURCE[0]}")/suivi.sh" "$@" >/dev/null 2>&1
  return 0
}

# Nom du produit (ligne Produit: de plan.md), vide sans plan.
produit() { sed -n 's/^Produit: *\([A-Za-z0-9._-]*\).*/\1/p' "$PLAN" 2>/dev/null | head -1; }

# Le projet existait avant Kabiri : la prise en charge l'écrit dans plan.md.
code_existant() { grep -q '^Origine: code existant' "$PLAN" 2>/dev/null; }

exiger_produit() { [ -f "$PLAN" ] || erreur "pas de $PLAN (lance depuis la racine du projet)"; }

# Base du diff : HEAD, ou l'arbre vide si le dépôt n'a encore aucun commit.
base() { git -C "$S" rev-parse -q --verify HEAD >/dev/null 2>&1 && echo HEAD || echo $ARBRE_VIDE; }

# Indexe tout et donne l'empreinte du diff par rapport à HEAD (12 caractères).
empreinte() {
  git -C "$S" add -A >/dev/null 2>&1
  git -C "$S" diff --cached "$(base)" | sha1sum | cut -c1-12
}

fichiers_diff() { git -C "$S" add -A >/dev/null 2>&1; git -C "$S" diff --cached "$(base)" --name-only; }

# Lignes "- <nom>: <commande>" de la section ## Commandes, nom compris. Retire les backticks
# englobants et un commentaire final séparé par deux espaces au moins : `…   (explication)`.
lignes_commandes() {
  awk '/^## /{ins = ($0 ~ /^## Commandes/); next}
    ins && /^- [^:]+: / {
      i = index($0, ": "); n = substr($0, 3, i - 3); c = substr($0, i + 2)
      sub(/^[ \t]+/, "", c)
      if (c ~ /^`/) { sub(/^`/, "", c); sub(/`[^`]*$/, "", c) }
      sub(/[ \t][ \t]+\([^()]*\)[ \t]*$/, "", c); sub(/[ \t]+$/, "", c)
      print n "\t" c }' "$PLAN" 2>/dev/null
}

# commande <nom> : la commande de plan.md (vide si absente).
commande() { lignes_commandes | awk -F'\t' -v n="$1" '$1 == n {print $2; exit}'; }

# Zones de test, une par ligne : nom<TAB>chemins séparés par des espaces<TAB>commande.
zones() {
  lignes_commandes | awk -F'\t' '$1 ~ /^test zone / {
    t = substr($1, 11); gsub(/[\[\],`]/, " ", t); n = split(t, a, " ")
    c = ""; for (i = 2; i <= n; i++) c = c (c ? " " : "") a[i]
    print a[1] "\t" c "\t" $2 }'
}

limite_go() { l=$(sed -n 's/.*Limite données de test: *\([0-9]*\) Go.*/\1/p' "$PLAN" 2>/dev/null | head -1); echo "${l:-3}"; }

# Enveloppe une commande sans limite de temps.
limiter() {
  case "$1" in
    *timeout\ -k*) printf '%s' "$1" ;;
    *) printf 'timeout -k 10 %s bash -c %q' "$2" "$1" ;;
  esac
}

# relever_limites <commande> <s> : porte à <s> chaque « timeout -k <n> <limite> » plus court.
relever_limites() {
  printf '%s\n' "$1" | awk -v l="$2" '{ r = $0; s = ""
    while (match(r, /timeout -k [0-9]+ [0-9]+/)) { m = substr(r, RSTART, RLENGTH); split(m, a, " "); if (a[4] + 0 < l) m = "timeout -k " a[3] " " l
      s = s substr(r, 1, RSTART - 1) m; r = substr(r, RSTART + RLENGTH) }
    print s r }'
}

# Fonction awk : attribut <n> d'une balise XML d'un rapport JUnit, entités décodées.
AWK_ATTR='function attr(s, n) { if (!match(s, " " n "=\"[^\"]*\"")) return ""; s = substr(s, RSTART + length(n) + 3, RLENGTH - length(n) - 4)
  gsub(/&lt;/, "<", s); gsub(/&gt;/, ">", s); gsub(/&quot;/, "\"", s); gsub(/&apos;|&#39;/, "\047", s); gsub(/&#(10|xA|9|x9);/, " ", s); gsub(/&amp;/, "\\&", s); return s }'

# Lance une commande dans le dépôt produit, sortie tronquée ; le code de sortie survit au pipe.
# Les verrous des tests (descripteurs 8 et 9) ne sont pas transmis : un serveur oublié par un test ne les garderait pas.
# KABIRI_TESTS non plus : des tests qui lancent ces scripts attendraient le tour que tient leur propre commande.
lancer() { (exec 8>&- 9>&-; unset KABIRI_TESTS; cd "$S" && set -o pipefail && bash -c "$1" 2>&1 | tail -n "${2:-40}"); }

# Une seule commande de test à la fois dans une copie : chacune vide .test-data/ (les lots de suite.sh le partagent).
# Pris par test-tache.sh et suite.sh jusqu'à leur fin ; déjà pris : code 75. Puis le tour des deux copies (attendre_tour).
# Sans flock (macOS) : dossier verrou qui porte le pid, repris si ce processus n'existe plus.
verrou_tests() {
  if command -v flock >/dev/null; then
    exec 8>"$F/.tests.lock"; flock -n 8 && { attendre_tour; return 0; }
  elif prendre_dossier "$F/.tests.lock.d"; then
    V_TESTS=$F/.tests.lock.d; trap liberer_tests EXIT; attendre_tour; return 0
  fi
  echo "TESTS DÉJÀ EN COURS: une autre commande de test de la factory tourne dans ce projet ; deux à la fois s'effaceraient leurs données (.test-data/). Attends sa notification, puis relance."
  exit 75
}
# prendre_dossier <dossier> : le verrou sans flock. Celui d'un processus mort est repris, comme celui resté sans pid
# depuis plus d'une minute ; sans pid et neuf, son détenteur est en train de l'écrire.
prendre_dossier() {
  local p
  if [ -d "$1" ]; then
    p=$(cat "$1/pid" 2>/dev/null)
    if [ -n "$p" ]; then kill -0 "$p" 2>/dev/null || rm -rf "$1"
    elif [ -n "$(find "$1" -maxdepth 0 -mmin +1 2>/dev/null)" ]; then rm -rf "$1"; fi
  fi
  mkdir "$1" 2>/dev/null && echo $$ >"$1/pid"
}
# Tour des tests entre les deux copies (DEC-070) : avec KABIRI_TESTS (posée par Kabiri), attend que la commande de
# l'autre copie finisse ; descripteur 9. Pendant l'attente, $F/.tests.attente porte le pid de qui attend.
attendre_tour() {
  [ -n "${KABIRI_TESTS:-}" ] || return 0
  local impossible="verrou des tests impossible à prendre : $KABIRI_TESTS"
  [ -d "$(dirname "$KABIRI_TESTS")" ] || erreur "$impossible"
  if command -v flock >/dev/null; then
    exec 9>"$KABIRI_TESTS" || erreur "$impossible"
    flock -n 9 || { echo $$ >"$F/.tests.attente"; flock 9 || erreur "$impossible"; }
  else
    until prendre_dossier "$KABIRI_TESTS.d"; do echo $$ >"$F/.tests.attente"; sleep 0.5; done
    V_TOUR=$KABIRI_TESTS.d; trap liberer_tests EXIT
  fi
  [ "$(cat "$F/.tests.attente" 2>/dev/null)" != $$ ] || rm -f "$F/.tests.attente"
}
liberer_tests() { [ -z "${V_TESTS:-}" ] || rm -rf "$V_TESTS"; [ -z "${V_TOUR:-}" ] || rm -rf "$V_TOUR"; }

donnees_mo() { m=$(du -sm "$S/.test-data" 2>/dev/null | cut -f1); echo "${m:-0}"; }

# Bloc d'une tâche (de "### T-nnn" jusqu'au titre suivant), dans plan.md.
bloc_tache() { awk -v t="### $1 " 'index($0, t) == 1 {e = 1; print; next} e && /^##/ {exit} e' "${2:-$PLAN}"; }

# champ_tache T-nnn Champ : valeur de la ligne "Champ: …" de la tâche.
champ_tache() { bloc_tache "$1" | sed -n "s/^$2: *//p" | head -1; }

# Modifie la ligne "Champ: …" d'une tâche (l'ajoute après Statut: si absente ; valeur vide : supprime).
# Une seule ligne par champ : les doublons laissés par une version antérieure disparaissent.
poser_champ() {
  p=$(bloc_tache "$1" | grep -c "^$2: ")
  awk -v t="### $1 " -v c="$2" -v v="$3" -v p="$p" '
    function fin() { if (e && !fait && v != "") { print c ": " v } }
    index($0, t) == 1 { e = 1; fait = 0; print; next }
    e && /^##/ { fin(); e = 0 }
    e && index($0, c ": ") == 1 { if (v != "" && !fait) print c ": " v; fait = 1; next }
    e && /^Statut: / && c != "Statut" && !p { print; if (!fait && v != "") print c ": " v; fait = 1; next }
    { print }
    END { fin() }' "$PLAN" >"$PLAN.tmp" && mv "$PLAN.tmp" "$PLAN"
}

# Toutes les tâches : id<TAB>statut<TAB>titre.
taches() {
  awk '/^### T-[0-9]+ /{ if (id) print id "\t" st "\t" ti; id = $2; ti = $0; sub(/^### T-[0-9]+ *[—-]* */, "", ti); st = "?"; next }
       /^##/ { if (id) print id "\t" st "\t" ti; id = "" }
       id && /^Statut: / { st = $2 }
       END { if (id) print id "\t" st "\t" ti }' "${1:-$PLAN}" 2>/dev/null
}

# --- Versions ---------------------------------------------------------------------------------
# Une seule source : le tag vX.Y.Z. Les manifestes (package.json, Cargo.toml, pyproject.toml,
# pubspec.yaml) ne sont écrits que par version.sh, jamais par une tâche.

# Plus grand tag vX.Y.Z atteignable depuis HEAD (les tags hors semver sont ignorés) ; tag_max : sur tout le dépôt.
dernier_tag() { git -C "$S" tag --merged HEAD --list 'v[0-9]*' 2>/dev/null | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -1; }
tag_max() { git -C "$S" tag --list 'v[0-9]*' 2>/dev/null | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -1; }
max_version() { printf '%s\n' "$@" | sed 's/^v//; s/+.*//' | grep -E '^[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -1; }
semver() { echo "${1#v}" | awk -F. -v b="$2" '{ if (b == "major") print "v" ($1 + 1) ".0.0"; else if (b == "minor") print "v" $1 "." ($2 + 1) ".0"; else print "v" $1 "." $2 "." ($3 + 1) }'; }

# Manifestes du produit : ligne "Fichiers de version:" de plan.md, sinon détectés (racine et un niveau).
manifestes() {
  l=$(sed -n 's/^Fichiers de version: *//p' "$PLAN" 2>/dev/null | head -1)
  if [ -n "$l" ]; then echo "$l" | tr ', ' '\n\n' | grep .; return; fi
  git -C "$S" ls-files -- package.json '*/package.json' Cargo.toml '*/Cargo.toml' pyproject.toml '*/pyproject.toml' pubspec.yaml '*/pubspec.yaml' 2>/dev/null |
    awk -F/ 'NF <= 2' | grep -v node_modules
}

# version_de <fichier> [<rév>] : version du manifeste (avec +build pour pubspec), vide s'il n'en a pas.
# Sans rév : le fichier sur le disque ; « index » : la version indexée.
version_de() {
  case "${2:-}" in
    "") c=$(cat "$S/$1" 2>/dev/null) ;;
    index) c=$(git -C "$S" show ":$1" 2>/dev/null) ;;
    *) c=$(git -C "$S" show "$2:$1" 2>/dev/null) ;;
  esac
  case "$1" in
    *package.json) printf '%s\n' "$c" | sed -n 's/^[[:blank:]]*"version": *"\([^"]*\)".*/\1/p' | head -1 ;;
    *Cargo.toml | *pyproject.toml) printf '%s\n' "$c" | awk '/^\[/ {s = ($0 ~ /^\[(package|workspace\.package|project|tool\.poetry)\]/)} s && /^version *= *"/ {sub(/^version *= *"/, ""); sub(/".*/, ""); print; exit}' ;;
    *pubspec.yaml) printf '%s\n' "$c" | sed -n 's/^version: *\([^ #]*\).*/\1/p' | head -1 ;;
  esac
}

# Version à livrer après le dernier tag. $1 : patch|minor|major|vX.Y.Z (sinon Bump à livrer:, sinon les commits).
# Base = le plus grand du dernier tag et des manifestes au commit de ce tag : jamais de retour en arrière,
# même pour un produit dont les manifestes ont pris de l'avance sur les tags. Pose CIBLE et RAISON.
version_cible() {
  t=$(dernier_tag)
  if [ -z "$t" ]; then CIBLE=v0.1.0 RAISON="première version"; return; fi
  m=$(for f in $(manifestes); do version_de "$f" "$t"; done)
  b=$(max_version "$t" $m)
  case "${1:-}" in
    v*) CIBLE=$1 RAISON="demandée"; return ;;
    patch | minor | major) k=$1 src=demandé ;;
    *) k=$(sed -n 's/^Bump à livrer: *\([a-z]*\).*/\1/p' "$PLAN" | head -1) src="Bump à livrer"
       if [ -z "$k" ]; then git -C "$S" log --format=%s "$t"..HEAD | grep -qE '^[a-z]+(\([^)]*\))?!:|BREAKING CHANGE' && k=major ||
         { git -C "$S" log --format=%s "$t"..HEAD | grep -qE '^feat(\(|:)' && k=minor || k=patch; }; src="déduit des commits (pas de Bump à livrer)"; fi ;;
  esac
  CIBLE=$(semver "$b" "$k")
  RAISON="$t + $k ($src)"
  [ "$b" = "${t#v}" ] || RAISON="$RAISON ; base $b : version des manifestes au tag $t, en avance sur lui"
}
