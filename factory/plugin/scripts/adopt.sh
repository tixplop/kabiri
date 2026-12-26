#!/usr/bin/env bash
# Prise en charge d'un projet existant : ce qui est mécanique. Se lance depuis la racine du dépôt.
# Usage : adopt.sh etat    contrôle le départ, puis « ÉTAPE: reperage|tests|exigences|version|cloture » ;
#                          des exigences en défaut redonnent leur étape, avec les lignes « DÉFAUT: »
#         adopt.sh tests   installation puis suite complète, une seule fois (en arrière-plan) : « INSTALLATION: »,
#                          « SUITE: » et la fin du journal, « EXCLU: » et « MODIFIÉ: » par fichier. Ne restaure rien.
#         adopt.sh version       « TAG: … : rien à poser » ou « VERSION PROPOSÉE: vX.Y.Z (d'où elle vient) »
#         adopt.sh tag <version> pose vX.Y.Z sur HEAD, en local
#         adopt.sh verifier      verifier-plan.sh puis les contrôles de la prise en charge : « DÉFAUT: », « VERDICT: »
#         adopt.sh clore         sans défaut, avec un tag et un arbre propre : note la prise en charge finie
# Avancement noté dans .kabiri/factory/prise-en-charge.tsv. Codes : 0 ok (même suite rouge) · 2 erreur d'usage ·
# 3 « ARRÊT: … » (départ, tag ou clôture refusés) · 75 tests déjà en cours. « verifier » : 1 s'il y a des défauts.
D=$(cd "$(dirname "$0")" && pwd)
# lib.sh n'est sourcé qu'après les contrôles du départ : il écrit dans .kabiri/.
E=.kabiri/factory/prise-en-charge.tsv

case "$#:${1:-}" in
  1:etat | 1:tests | 1:version | 1:verifier | 1:clore | 2:tag) ;;
  *) echo "ERREUR: usage : adopt.sh etat|tests|version|verifier|clore | tag <version>" >&2; exit 2 ;;
esac

arret() {
  echo "ARRÊT: $*"
  if [ -f "${racine:-.}/.kabiri/factory/suivis/suivi.json" ]; then
    (cd "${racine:-.}" && . "$D/lib.sh" && suivi message alerte "$*")
  fi
  exit 3
}
note() { grep -qxF -- "$1" "$E" 2>/dev/null; }
# ajouter <ligne> <fichier> : sans doublon, sur sa propre ligne.
ajouter() {
  grep -qxF -- "$1" "$2" 2>/dev/null && return 0
  if [ -s "$2" ] && [ -n "$(tail -c1 "$2")" ]; then echo >>"$2"; fi
  printf '%s\n' "$1" >>"$2"
}

# Fichiers non suivis (dossier entier s'il n'a rien de suivi), séparés par des octets nuls ; .kabiri/ à part.
non_suivis() {
  git ls-files --others --exclude-standard --directory --no-empty-directory -z |
    while IFS= read -r -d '' p; do [ "$p" = .kabiri/ ] || printf '%s\0' "$p"; done
}
# Fichiers suivis qui diffèrent de HEAD (dossier de travail ou index), un par ligne.
modifies() {
  { git diff --name-only --no-renames -z HEAD -- . ':(exclude).kabiri'
    git diff --cached --name-only --no-renames -z HEAD -- . ':(exclude).kabiri'; } | tr '\n\0' '?\n' | sort -u
}
en_liste() { awk 'NR > 1 {printf ", "} {printf "%s", $0}'; }

depart() {
  racine=$(git rev-parse --show-toplevel 2>/dev/null) || { racine=; arret "ce dossier n'est pas la racine d'un dépôt git"; }
  [ "$racine" -ef . ] || arret "ce dossier n'est pas la racine du dépôt git : lance la commande depuis $racine"
  git rev-parse -q --verify HEAD >/dev/null || arret "le dépôt n'a aucun commit"
  ! note fini || arret "projet déjà pris en charge"
  if [ -f .kabiri/factory/plan.md ]; then
    grep -q '^Origine: code existant' .kabiri/factory/plan.md || arret "Kabiri gère déjà ce projet (.kabiri/factory/plan.md)"
  elif [ -f .kabiri/factory/spec.md ] || [ -n "$(find .kabiri/specs -name '*.md' ! -empty 2>/dev/null)" ]; then
    arret "Kabiri gère déjà ce projet (une spécification est dans .kabiri/)"
  fi
  local m n
  m=$(modifies | en_liste)
  if [ -n "$m" ]; then
    ! note lancé || arret "fichiers suivis modifiés depuis le début de la prise en charge : $m. Restaure-les ou commite-les, puis relance."
    arret "fichiers non commités : $m"
  fi
  # Entre « lancé » et « testé », les fichiers non suivis viennent de l'installation ou des tests.
  if note lancé && ! note testé; then return; fi
  n=$(non_suivis | tr '\n\0' '?\n' | en_liste)
  [ -z "$n" ] || arret "fichiers non commités : $n"
}

case $1 in
  etat | tests)
    depart
    mkdir -p .kabiri/factory
    [ -f .kabiri/.gitignore ] || echo '*' >.kabiri/.gitignore
    . "$D/lib.sh" ;;
  *) . "$D/lib.sh"; exiger_produit ;;
esac

etape() {
  local d
  if [ ! -f $F/decisions.md ] || [ ! -f "$PLAN" ]; then echo reperage
  elif ! note testé; then echo tests
  elif [ ! -f "$SPEC" ] || [ ! -f $F/plan-archive.md ] || [ ! -f $F/preparation.md ]; then echo exigences
  elif ! d=$(verifier); then echo exigences; grep '^DÉFAUT:' <<<"$d"
  elif [ -z "$(dernier_tag)" ] || grep -qs '^[[:blank:]-]*Hypothèse à confirmer:' "$SPEC" $F/decisions.md; then echo version
  else echo cloture; fi
}

# exclure : chaque fichier non suivi va dans l'exclusion locale de git, son nom pris à la lettre.
exclure() {
  local p m fin
  while IFS= read -r -d '' p; do
    m=$(printf '%s' "$p" | sed 's/[\\*?[]/\\&/g')
    fin=
    while [ "${m% }" != "$m" ]; do m=${m% } fin="\\ $fin"; done
    m=$m$fin
    ajouter "/${m//$'\n'/?}" "$EXCLUSION"
    ajouter "exclu	${p//$'\n'/?}" "$E"
  done < <(non_suivis)
}
bilan() { awk -F'\t' '$1 == "exclu" {print "EXCLU: " $2} $1 == "modifié" {print "MODIFIÉ: " $2}' "$E"; }
# Après l'installation puis la suite : exclure leurs fichiers, s'arrêter si un fichier suivi a changé.
apres() {
  local m f
  exclure
  m=$(modifies)
  [ -n "$m" ] || return 0
  while IFS= read -r f; do ajouter "modifié	$f" "$E"; done <<<"$m"
  bilan
  arret "$1 a modifié des fichiers suivis : $(printf '%s\n' "$m" | en_liste). Restaure-les ou commite-les, puis relance."
}

tests() {
  [ -f "$PLAN" ] || erreur "pas de $PLAN : le repérage n'est pas fait"
  local c code
  EXCLUSION=$(git rev-parse --git-path info/exclude)
  mkdir -p "$(dirname "$EXCLUSION")"
  ajouter .test-data/ "$EXCLUSION"
  ajouter lancé "$E"

  code=$(awk -F'\t' '$1 == "installé" {print $2}' "$E")
  if [ -z "$code" ]; then
    c=$(commande install); [ -n "$c" ] || erreur "pas de commande install dans $PLAN"
    lancer "$(limiter "$c" 300)" </dev/null >$F/install.log
    code=$?
    ajouter "installé	$code" "$E"
  fi
  if [ "$code" = 0 ]; then echo "INSTALLATION: réussie"; else echo "INSTALLATION: en échec (code $code), voir $F/install.log"; fi
  apres "l'installation"

  if note testé || [ -f $F/full-test.log ]; then
    echo "SUITE: déjà lancée, non relancée"
    head -1 $F/full-test.log; tail -n +2 $F/full-test.log | tail -30
  else
    bash "$D/suite.sh" --limite 1800 </dev/null
    code=$?
    # Sans journal, la suite n'a pas tourné (autre test en cours, plan sans commande test).
    [ -f $F/full-test.log ] || exit $code
  fi
  exclure # avant « testé » : coupée ici, la reprise doit encore les exclure
  ajouter testé "$E"
  apres "la suite de tests"
  bilan
}

# --- Contrôles --------------------------------------------------------------------------------

# longueur <texte> : comme dans le champ d'un ticket (unités UTF-16, sans les blancs du bord), quelle que soit la
# langue du système : un par caractère UTF-8, deux au-delà de U+FFFF.
longueur() {
  local LC_ALL=C t=$1
  t=${t#"${t%%[![:space:]]*}"}
  t=${t%"${t##*[![:space:]]}"}
  echo $(($(printf '%s' "$t" | tr -d '\200-\277' | wc -c) + $(printf '%s' "$t" | tr -cd '\360-\364' | wc -c)))
}

verifier() {
  local sortie code n id tl a testes=0 f v l versions='' t
  local P=$F/preparation.md A=$F/plan-archive.md
  sortie=$(bash "$D/verifier-plan.sh")
  code=$?
  [ $code -le 1 ] || exit $code
  grep -v '^VERDICT:' <<<"$sortie"
  n=$(grep -c '^DÉFAUT:' <<<"$sortie")
  defaut() { echo "DÉFAUT: $*"; n=$((n + 1)); }

  grep -q '^Origine: code existant' "$PLAN" || defaut "plan.md : ligne « Origine: code existant » absente"
  t=$(taches | cut -f1 | tr '\n' ' ')
  [ -z "$t" ] || defaut "plan.md : aucune tâche attendue, trouvé $t"
  for a in $(awk '/^##/ {if (r && !s) print r; r = ""} /^### REQ-[0-9]+ / {r = $2; s = 0} /^Source: *[^ \t]/ {s = 1}
      END {if (r && !s) print r}' "$SPEC"); do
    defaut "$a : ligne « Source: » absente de spec.md"
  done

  id=$(taches "$A" | awk -F'\t' '$2 == "fait" && $3 ~ /^Existant pris en charge *$/ {print $1; exit}')
  if [ -z "$id" ]; then
    defaut "plan-archive.md : tâche faite « Existant pris en charge » absente"
  else
    tl=$(bloc_tache "$id" "$A" | grep '^Tests: ' | head -1)
    for a in $(grep -oE '^- AC-[0-9]+-[0-9]+' "$SPEC" | cut -c3-); do
      if grep -qE "(^| )$a testé( |·|\(|$)" <<<"$tl"; then testes=1
      elif ! grep -qE "(^| )$a sans test( |·|$)" <<<"$tl"; then
        defaut "$a : la tâche « Existant pris en charge » ne dit ni « testé » ni « sans test »"
      fi
    done
    if [ $testes = 0 ] && head -1 $F/full-test.log 2>/dev/null | grep -q ' exit: 0 '; then
      defaut "suite verte alors que tous les critères sont « sans test » : la commande test doit échouer et écrire « AUCUN TEST »"
    fi
  fi

  l=
  for f in $(manifestes); do
    v=$(version_de "$f")
    [ -n "$v" ] || continue
    l="$l${l:+, }$f $v"
    versions="$versions${v%%+*}"$'\n'
  done
  [ "$(printf '%s' "$versions" | sort -u | grep -c .)" -le 1 ] ||
    defaut "versions différentes : $l. La ligne « Fichiers de version: » de plan.md doit se limiter au manifeste du produit"

  t=$(cat "$P" 2>/dev/null)
  v=$(longueur "$t")
  if [ "$v" = 0 ]; then
    defaut "preparation.md absent ou vide"
  else
    [ "$v" -le 4000 ] || defaut "preparation.md : $v caractères, 4 000 au plus"
    l=$(tr '\n' ' ' <<<"$t")
    for a in CARTE.md .test-data/ .gitignore 'limite de temps' JUnit duplication; do
      grep -qiF -- "$a" <<<"$l" || defaut "preparation.md ne parle pas de « $a »"
    done
    while IFS=$'\t' read -r a f; do
      case $a in
        exclu | modifié) grep -qF -- "$f" "$P" || defaut "preparation.md ne cite pas le fichier « $f » ($a)" ;;
      esac
    done < <(cat "$E" 2>/dev/null)
  fi

  if [ $n = 0 ]; then echo "VERDICT: OK"; else echo "VERDICT: $n défauts"; return 1; fi
}

# --- Version de départ et clôture -------------------------------------------------------------

deja() { echo "TAG: $1 (atteignable) : rien à poser"; }
# prise <x.y.z> : le tag « v » existe, ou le tag sans « v » désigne un autre commit que HEAD.
prise() {
  local c
  git rev-parse -q --verify "refs/tags/v$1" >/dev/null && return 0
  c=$(git rev-parse -q --verify "refs/tags/$1^{commit}") && [ "$c" != "$(git rev-parse HEAD)" ]
}

# Plus grande version des manifestes et des tags, ou v0.1.0 ; corrective suivante tant qu'elle est prise.
version() {
  local t f v max candidats sources='' prises=''
  t=$(dernier_tag)
  if [ -n "$t" ]; then deja "$t"; return; fi
  # candidats : version<TAB>source
  candidats=$(
    for f in $(manifestes); do v=$(version_de "$f"); printf '%s\t%s\n' "${v%%[-+]*}" "$f"; done
    git tag --list | grep -E '^v?[0-9]+\.[0-9]+\.[0-9]+$' | while IFS= read -r v; do printf '%s\ttag %s\n' "${v#v}" "$v"; done
  )
  candidats=$(awk -F'\t' '$1 != "0.0.0"' <<<"$candidats")
  max=$(max_version $(cut -f1 <<<"$candidats"))
  if [ -z "$max" ]; then
    max=0.1.0 sources="aucune version trouvée"
  else
    sources=$(awk -F'\t' -v m="$max" '$1 == m {print $2}' <<<"$candidats" | en_liste)
  fi
  v=$max
  while prise "$v"; do
    prises=" ; $v déjà prise"
    v=$(semver "$v" patch); v=${v#v}
  done
  echo "VERSION PROPOSÉE: v$v ($sources$prises)"
}

propre() {
  local m
  m=$(git status --porcelain)
  [ -z "$m" ] || arret "fichiers non commités : $(cut -c4- <<<"$m" | en_liste)"
}

poser() {
  local v t max
  [[ $1 =~ ^v?(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]] || arret "version mal écrite : « $1 » (attendu : X.Y.Z ou vX.Y.Z)"
  v=${1#v}
  t=$(dernier_tag)
  if [ -n "$t" ]; then deja "$t"; return; fi
  ! prise "$v" || arret "la version v$v est déjà prise"
  max=$(tag_max)
  [ -z "$max" ] || [ "$(max_version "$v" "$max")" = "$v" ] || arret "v$v n'est pas plus grande que le plus grand tag du dépôt ($max)"
  propre
  git tag "v$v" || erreur "le tag v$v n'a pas pu être posé"
  echo "TAG: v$v posé sur HEAD (local, non poussé)"
  suivi message info "tag v$v posé"
}

clore() {
  local d
  if ! d=$(verifier); then
    printf '%s\n' "$d"
    arret "clôture refusée : adopt.sh verifier trouve des défauts"
  fi
  [ -n "$(dernier_tag)" ] || arret "clôture refusée : aucun tag vX.Y.Z atteignable depuis HEAD"
  propre
  ajouter fini "$E"
  echo "PRISE EN CHARGE: finie"
}

case $1 in
  etat) echo "ÉTAPE: $(etape)" ;;
  tests) tests ;;
  version) version ;;
  tag) poser "$2" ;;
  verifier) verifier ;;
  clore) clore ;;
esac
