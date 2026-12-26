#!/usr/bin/env bash
# Prise en charge d'un projet existant : ce qui est mécanique. Se lance depuis la racine du dépôt.
# Usage : adopt.sh etat    contrôle le départ, puis « ÉTAPE: reperage|tests|exigences|version|cloture »
#         adopt.sh tests   installation puis suite complète, une seule fois (en arrière-plan) : « INSTALLATION: »,
#                          « SUITE: » et la fin du journal, « EXCLU: » et « MODIFIÉ: » par fichier. Ne restaure rien.
# Avancement noté dans .kabiri/factory/prise-en-charge.tsv. Codes : 0 ok (même suite rouge) · 2 erreur d'usage ·
# 3 « ARRÊT: … » · 75 tests déjà en cours.
D=$(cd "$(dirname "$0")" && pwd)
# lib.sh n'est sourcé qu'après les contrôles du départ : il écrit dans .kabiri/.
E=.kabiri/factory/prise-en-charge.tsv

case "$#:${1:-}" in 1:etat | 1:tests) ;; *) echo "ERREUR: usage : adopt.sh etat|tests" >&2; exit 2 ;; esac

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

depart
mkdir -p .kabiri/factory
[ -f .kabiri/.gitignore ] || echo '*' >.kabiri/.gitignore
. "$D/lib.sh"

etape() {
  if [ ! -f $F/decisions.md ] || [ ! -f "$PLAN" ]; then echo reperage
  elif ! note testé; then echo tests
  elif [ ! -f "$SPEC" ] || [ ! -f $F/plan-archive.md ] || [ ! -f $F/preparation.md ]; then echo exigences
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

case $1 in
  etat) echo "ÉTAPE: $(etape)" ;;
  tests) tests ;;
esac
