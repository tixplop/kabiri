#!/usr/bin/env bash
# Contrôles mécaniques d'une tâche, avant la relecture : ce qu'un grep suffit à prouver.
# Usage : verifier-tache.sh T-nnn [--auto]
#   --auto : auto-contrôle du developer avant son test de tâche : tout sauf le test tracé, sans toucher au suivi.
# - le test de tâche tracé (last-test.log) est vert et porte l'empreinte du diff actuel ;
# - chaque AC de la tâche (ligne Tests:, sinon les AC de ses REQ) a un test dont le nom contient REQnnn_ACk ;
# - CARTE.md existe, fait 300 lignes au plus, sans ligne ajoutée ou modifiée de plus de 400 caractères, cite chaque fichier de code ajouté ou renommé (ou son dossier),
#   ne cite plus un fichier supprimé, et cite chaque REQ de la tâche ;
# - les données de test restent sous la limite.
# Sortie : une ligne "DÉFAUT: …" par défaut, puis "VERDICT: OK" (code 0) ou "VERDICT: n défauts" (code 1).
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
set -f
T=${1:-}; [ -n "$T" ] || erreur "usage : verifier-tache.sh T-nnn [--auto]"
AUTO=; [ "${2:-}" = --auto ] && AUTO=1
[ -n "$(bloc_tache "$T")" ] || erreur "tâche $T absente de $PLAN"
[ -n "$AUTO" ] || suivi tâche "$T" contrôles
n=0
defaut() { echo "DÉFAUT: $*"; n=$((n + 1)); }

# Test de tâche
L=$F/last-test.log
e=$(empreinte)
if [ -n "$AUTO" ]; then :
elif [ ! -f "$L" ]; then defaut "aucun test de tâche tracé ($L absent) : lance test-tache.sh"
else
  h=$(head -1 "$L")
  [ "$(echo "$h" | cut -d' ' -f2)" = "$e" ] || defaut "le test de tâche tracé ne couvre pas le diff actuel (empreinte $(echo "$h" | cut -d' ' -f2) tracée, $e actuelle) : du code a changé depuis, relance test-tache.sh"
  x=$(echo "$h" | sed -n 's/.* exit: *\([0-9]*\).*/\1/p')
  [ "$x" = 0 ] || defaut "test de tâche rouge (exit $x$([ "$x" = 124 ] && echo ' : limite de temps atteinte'))"
  m=$(echo "$h" | sed -n 's/.* données: *\([0-9]*\) Mo.*/\1/p')
  [ "${m:-0}" -le $(($(limite_go) * 1024)) ] || defaut "données de test : $m Mo, au-delà de la limite de $(limite_go) Go"
fi

# AC → tests nommés
reqs=$(champ_tache "$T" REQ | grep -oE 'REQ-[0-9]+')
acs=$(champ_tache "$T" Tests | grep -oE 'AC-[0-9]+-[0-9]+' | sort -u)
if [ -z "$acs" ]; then
  for r in $reqs; do
    acs="$acs $(awk -v t="### $r " 'index($0, t) == 1 {e = 1; next} e && /^##/ {exit} e' "$SPEC" | grep -oE '^- AC-[0-9]+-[0-9]+' | cut -c3-)"
  done
fi
for a in $acs; do
  q=$(echo "$a" | cut -d- -f2); k=$(echo "$a" | cut -d- -f3)
  git -C "$S" grep --cached -qiE "REQ${q}(_AC[0-9]+)*_AC${k}([^0-9]|\$)" ||
    defaut "$a sans test nommé REQ${q}_AC${k} (seul ou groupé : REQ${q}_AC1_AC${k})"
done

# Carte du code
est_code() {
  case "$1" in
    CARTE.md | *.md | *.txt | *.rst | *.lock | *.json | *.toml | *.yaml | *.yml | *.ini | *.cfg | *.sum | *.mod) return 1 ;;
    *.png | *.jpg | *.jpeg | *.gif | *.svg | *.ico | *.webp | *.woff | *.woff2 | *.ttf) return 1 ;;
    test/* | tests/* | */test/* | */tests/* | __tests__/* | */__tests__/* | e2e/* | */e2e/* | spec/* | */spec/*) return 1 ;;
    *_test.* | *.test.* | *.spec.* | */test_*.py | test_*.py | *_spec.*) return 1 ;;
  esac
  case "${1##*/}" in .*) return 1 ;; esac
  return 0
}
if ! git -C "$S" cat-file -e :CARTE.md 2>/dev/null; then defaut "CARTE.md absente de la racine du projet"
else
  carte=$(git -C "$S" show :CARTE.md)
  nl=$(printf '%s\n' "$carte" | wc -l | tr -d ' ')
  [ "$nl" -le 300 ] || defaut "CARTE.md fait $nl lignes (300 au plus)"
  while IFS= read -r x; do # seulement les lignes du diff : les anciennes lignes trop longues se découpent quand on y touche
    [ ${#x} -le 401 ] || defaut "CARTE.md : ligne de $((${#x} - 1)) caractères (400 au plus), découpe-la par sous-partie : $(printf '%s' "$x" | cut -c2-70)…"
  done < <(git -C "$S" diff --cached -U0 "$(base)" -- CARTE.md | sed '1,/^@@/d' | grep '^+')
  jetons=$(printf '%s\n' "$carte" | tr ' `,;()|' '\n' | sed 's|^\./||; s|/$||' | grep . | sort -u)
  cite() { printf '%s\n' "$jetons" | grep -qxF -- "$1"; }
  cite_ou_dossier() {
    p=$1; cite "$p" && return 0
    while [ "${p%/*}" != "$p" ]; do p=${p%/*}; cite "$p" && return 0; done
    return 1
  }
  while IFS="$(printf '\t')" read -r st a b; do
    case "$st" in
      A*) est_code "$a" && ! cite_ou_dossier "$a" && defaut "CARTE.md ne cite ni $a (ajouté) ni son dossier" ;;
      R*) est_code "$b" && ! cite_ou_dossier "$b" && defaut "CARTE.md ne cite ni $b (renommé depuis $a) ni son dossier"
          est_code "$a" && cite "$a" && defaut "CARTE.md cite encore $a, renommé en $b" ;;
      D*) est_code "$a" && cite "$a" && defaut "CARTE.md cite encore $a, supprimé" ;;
    esac
  done < <(git -C "$S" diff --cached "$(base)" --name-status -M)
  for r in $reqs; do cite "$r" || defaut "CARTE.md, section Fonctionnalités : pas de ligne pour $r (chaque REQ citée par son numéro)"; done
fi

# Version : jamais écrite par une tâche (version.sh l'écrit à la fin de build et d'improve, et à la release)
if git -C "$S" rev-parse -q --verify HEAD >/dev/null; then
  for f in $(manifestes); do
    a=$(version_de "$f" HEAD); x=$(version_de "$f" index)
    [ "$a" = "$x" ] || defaut "$f : la tâche change la version ($a → $x) : remets-la, la factory l'écrit elle-même"
  done
fi

if [ $n = 0 ]; then echo "VERDICT: OK"; else echo "VERDICT: $n défauts"; exit 1; fi
