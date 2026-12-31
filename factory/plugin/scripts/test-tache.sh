#!/usr/bin/env bash
# Test de tâche du developer, tracé dans .kabiri/factory/last-test.log. À lancer depuis la racine du projet,
# en arrière-plan (Bash run_in_background).
# Usage : test-tache.sh [--limite <s> [--accord]] [--integ <fichiers de test d'intégration…>] [--e2e <fichiers de test e2e…>]
#   --limite : porte à <s> la limite de chaque commande, sans en baisser une.
#   --accord : l'accord de l'humain, pour une relance de plus après deux coupures.
#   --integ : pour une zone dont la commande finit par <fichiers> : les tests d'intégration que la tâche crée
#             ou modifie, plus ceux qui exercent le code modifié. Chacun doit être dans une zone.
#   --e2e   : les tests e2e que la tâche crée ou modifie, ou qui couvrent l'interface qu'elle touche.
# Le script choisit lui-même les zones d'après les chemins du diff (lignes "test zone" de plan.md) :
# sans zone, ou si un fichier n'est dans aucune zone, c'est "test rapide" (ou "test" s'il n'existe pas).
# Vert : signale les tests ajoutés ou modifiés trop lents (TEST LENT: …, durees.sh), sans échouer.
# Chemins : relatifs à la racine du projet, ou absolus. Une seule commande de test à la fois (code 75) ; avec deux
# copies (KABIRI_TESTS), attend que les tests de l'autre finissent.
# Refuse (code 3) de relancer un test rouge sur un diff inchangé ; diff inchangé et déjà vert : rien n'est relancé.
# Coupé par sa limite (code 124) sans échec constaté : une seule relance, avec --limite plus longue que celle
# atteinte ; ensuite --accord à chaque fois. La limite d'une partie suit la durée de son dernier vert (×3).
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
set -f # les chemins de zone peuvent être des motifs : pas d'expansion sur le disque
L=$F/last-test.log

# Chemin relatif à la racine du projet, même donné en « ./ » ou en absolu.
dans_depot() { x=${1#"$PWD"/}; printf '%s\n' "${x#./}"; }
integ=() e2e=() mode= LIM= accord=
while [ $# -gt 0 ]; do
  a=$1; shift
  case "$a" in
    --integ) mode=i ;; --e2e) mode=e ;; --accord) accord=1 ;;
    --limite)
      case "${1:-}" in '' | *[!0-9]*) erreur "--limite attend un nombre de secondes" ;; esac
      LIM=$((10#$1)); shift ;;
    T-[0-9]*) [ -z "$mode" ] || erreur "argument inattendu : $a" ;; # tâche en premier : inutile, ignorée
    *) a=$(dans_depot "$a"); case $mode in i) integ+=("$a") ;; e) e2e+=("$a") ;; *) erreur "argument inattendu : $a (--integ ou --e2e d'abord)" ;; esac ;;
  esac
done
[ -z "$accord" ] || [ -n "$LIM" ] || erreur "--accord ne va qu'avec --limite <s>"

dans() { # fichier, chemins de zone : vrai si le fichier est sous l'un d'eux (motifs glob permis)
  f=$1; shift
  for p in "$@"; do p=${p%/}; case "$f" in $p | $p/*) return 0 ;; esac; done
  return 1
}
est_e2e() { for x in "${e2e[@]+"${e2e[@]}"}"; do [ "$1" = "$x" ] && return 0; done; return 1; }

rapide=$(commande "test rapide"); [ -n "$rapide" ] || rapide=$(commande test)
[ -n "$rapide" ] || erreur "ni test rapide ni test dans $PLAN"
Z=$(zones)

pieces=() etiquettes=()
if [ -z "$Z" ]; then
  pieces=("$rapide"); etiquettes=(rapide)
else
  tout=non choisies=" "
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    est_e2e "$f" && continue
    case "$f" in *.md | *.txt | *.rst | docs/* | doc/* | LICENSE*) continue ;; esac
    trouve=non
    while IFS="$(printf '\t')" read -r n ch c; do
      # shellcheck disable=SC2086
      if dans "$f" $ch; then trouve=oui; case "$choisies" in *" $n "*) ;; *) choisies="$choisies$n " ;; esac; fi
    done <<<"$Z"
    [ $trouve = oui ] || tout=oui
  done < <(fichiers_diff)
  for x in "${integ[@]+"${integ[@]}"}"; do
    ok=non
    while IFS="$(printf '\t')" read -r n ch c; do
      # shellcheck disable=SC2086
      if dans "$x" $ch; then ok=oui; case "$choisies" in *" $n "*) ;; *) choisies="$choisies$n " ;; esac; fi
    done <<<"$Z"
    [ $ok = oui ] || erreur "test d'intégration hors de toute zone : $x"
  done
  if [ $tout = oui ] || { [ "$choisies" = " " ] && [ ${#e2e[@]} = 0 ]; }; then
    pieces=("$rapide"); etiquettes=(rapide)
  else
    while IFS="$(printf '\t')" read -r n ch c; do
      case "$choisies" in *" $n "*) ;; *) continue ;; esac
      e=$n
      case "$c" in *"<fichiers>"*)
        liste="" noms=""
        for x in "${integ[@]+"${integ[@]}"}"; do
          # shellcheck disable=SC2086
          dans "$x" $ch || continue
          liste="$liste $(printf '%q' "$x")"; b=${x##*/}; noms="$noms${noms:+,}${b%.*}"
        done
        c=${c//"<fichiers>"/${liste# }}; e="$n($noms)" ;;
      esac
      pieces+=("$c"); etiquettes+=("$e")
    done <<<"$Z"
  fi
fi

if [ ${#e2e[@]} -gt 0 ]; then
  c=$(commande "test e2e"); [ -n "$c" ] || erreur "--e2e donné, mais pas de commande test e2e dans $PLAN"
  liste=""; for x in "${e2e[@]}"; do liste="$liste $(printf '%q' "$x")"; done
  case "$c" in *"<fichiers>"*) c=${c//"<fichiers>"/${liste# }} ;; *) c="$c$liste" ;; esac
  pieces+=("$c"); etiquettes+=("e2e")
fi

cmd="" ; for p in "${pieces[@]}"; do cmd="$cmd${cmd:+ && }$(limiter "$p" 300)"; done
zl=$(IFS=' '; echo "${etiquettes[*]}")
# limite_de <commande> : la plus longue limite de temps qu'elle porte.
limite_de() { printf '%s\n' "$1" | grep -oE 'timeout -k [0-9]+ [0-9]+' | awk '$4 + 0 > m {m = $4 + 0} END {print m + 0}'; }
# relance <s> : la ligne qui donne la commande de relance, avec les mêmes fichiers.
relance() {
  local x r
  r="bash $(printf '%q' "$D/test-tache.sh") --limite $1"
  [ ${#integ[@]} = 0 ] || { r="$r --integ"; for x in "${integ[@]}"; do r="$r $(printf '%q' "$x")"; done; }
  [ ${#e2e[@]} = 0 ] || { r="$r --e2e"; for x in "${e2e[@]}"; do r="$r $(printf '%q' "$x")"; done; }
  echo "RELANCE POSSIBLE: $r"
}
# Limite conseillée après une coupure à <s> : 1800 s, ou le double si c'est plus.
conseillee() { echo $(($1 * 2 > 1800 ? $1 * 2 : 1800)); }
# echecs_sortie <fichier> : les lignes de la sortie qui montrent un test en échec. La sortie d'un test que nextest
# a arrêté par SIGTERM (la coupure elle-même) ne compte pas.
echecs_sortie() {
  awk '{ gsub(/\033\[[0-9;]*m/, "") }
    /^ *SIGTERM +\[/ { arrete = 1; next }
    arrete && !/^ *(PASS|FAIL|SLOW|TIMEOUT|LEAK) +\[/ { if (/^$/ || /^  (stdout|stderr) / || /^    /) next; arrete = 0 }
    { arrete = 0 }
    /(^|[^A-Za-z0-9_])(FAIL|FAILED)([^A-Za-z0-9_]|$)/ || /TIMEOUT \[/ || /(^|[^A-Za-z])not ok([^A-Za-z]|$)/ || /✘/ ||
      (/^(\.|·|°|±|×|F|T|x|X)+$/ && /[FTxX]/) { print "ÉCHEC VU: " $0 }' "$1"
}
# lire_junit <rapports…> : « ÉCHEC VU: classe › test » par test en échec, puis « finis <n> », le nombre de classes
# (fichiers de tests) sans test interrompu par la coupure.
lire_junit() {
  for f in "$@"; do [ -f "$f" ] && { tr '\n\t' '  ' <"$f"; echo; }; done | awk "$AWK_ATTR"'
    { n = split($0, a, /<testcase /)
      for (i = 2; i <= n; i++) { s = " " a[i]; c = attr(s, "classname"); vu[c] = 1
        if (gsub(/<(failure|error) [^>]*signal 15 \(SIGTERM\)[^>]*>/, "", s)) coupe[c] = 1
        if (s ~ /<(failure|error)[ >\/]/) print "ÉCHEC VU: " c " › " attr(s, "name") } }
    END { for (c in vu) if (!(c in coupe)) k++; print "finis " k + 0 }'
}

verrou_tests
T=$(mktemp -d) || exit 2; trap 'rm -rf "$T"; liberer_tests' EXIT
avant=$(empreinte)
coupures=
if head -1 "$L" 2>/dev/null | grep -q "^empreinte: $avant exit: " && [ "$(sed -n 2p "$L")" = "commande: $cmd" ]; then
  ex=$(head -1 "$L" | sed -n 's/.* exit: *\([0-9]*\).*/\1/p')
  if [ "$ex" = 0 ]; then echo "DÉJÀ VERT: même diff et même commande que le dernier test de tâche (empreinte $avant) : rien relancé"; head -1 "$L"; grep "^TEST LENT: " "$L"; exit 0; fi
  entete=$(awk 'NR < 3 {next} /^(coupure|échec): / {print; next} {exit}' "$L")
  coupures=$(printf '%s\n' "$entete" | grep '^coupure: ')
  if [ "$ex" != 124 ] || [ -z "$coupures" ] || printf '%s\n' "$entete" | grep -q '^échec: '; then
    echo "RELANCE REFUSÉE: le diff n'a pas changé depuis l'échec (empreinte $avant, exit $ex). Corrige, fais passer les seuls tests en échec avec test ciblé, puis relance."
    exit 3
  fi
  n=$(printf '%s\n' "$coupures" | grep -c .)
  atteinte=$(printf '%s\n' "$coupures" | tail -1 | sed 's/^coupure: limite \([0-9]*\) s.*/\1/')
  if [ "$n" -ge 2 ] && [ -z "$accord" ]; then
    echo "RELANCE REFUSÉE: $n coupures sur ce diff (empreinte $avant) : il faut l'accord de l'humain (--accord), avec une limite de plus de $atteinte s."
    exit 3
  fi
  if [ "${LIM:-0}" -le "$atteinte" ]; then
    echo "RELANCE REFUSÉE: le diff n'a pas changé depuis la coupure à $atteinte s (empreinte $avant) : il faut --limite avec plus de $atteinte s."
    [ "$n" -ge 2 ] || relance "$(conseillee "$atteinte")"
    exit 3
  fi
fi

set +f
# Une partie après l'autre, chacune avec sa limite et sa durée ; arrêt à la première qui échoue. Chaque commande
# vide .test-data/ : ses rapports JUnit sont mis de côté avant la suivante.
DUREES=$F/durees/taches.tsv
mkdir "$T/junit"; : >"$T/sortie"
c=0
for i in "${!pieces[@]}"; do
  k=zone; [ "${etiquettes[$i]}" = e2e ] && k=e2e
  nom=${etiquettes[$i]%%(*}
  v=$(awk -F'\t' -v n="$nom" '$1 == n && $2 ~ /^[0-9]+$/ {v = $2} END {print v + 0}' "$DUREES" 2>/dev/null)
  l=$((${v:-0} * 3)); [ "${LIM:-0}" -le $l ] || l=$LIM
  p=$(relever_limites "$(limiter "${pieces[$i]}" 300)" $l)
  lim=$(limite_de "$p")
  rm -f "$S"/.test-data/junit/*.xml
  d=$(date +%s)
  lancer "$p" +1 >"$T/partie"; c=$?
  d=$(($(date +%s) - d))
  cat "$T/partie" >>"$T/sortie"; [ -z "$(tail -c1 "$T/partie")" ] || echo >>"$T/sortie"
  for x in "$S"/.test-data/junit/*.xml; do [ ! -f "$x" ] || cp "$x" "$T/junit/$k-$i-${x##*/}"; done
  # SIGKILL après la limite (timeout -k) : une coupure aussi.
  [ $c != 137 ] || [ $d -lt "$lim" ] || c=124
  [ $c = 0 ] || break
  mkdir -p "$F/durees"
  { awk -F'\t' -v n="$nom" '$1 != n' "$DUREES" 2>/dev/null; printf '%s\t%s\t%s\n' "$nom" "$d" "$(date -u +%Y-%m-%dT%H:%M:%SZ)"; } >"$DUREES.tmp" && mv "$DUREES.tmp" "$DUREES"
done

vus=
if [ $c = 124 ]; then
  lire_junit "$T"/junit/*.xml >"$T/lu"
  vus=$( { grep '^ÉCHEC VU: ' "$T/lu"; echecs_sortie "$T/sortie"; } | awk '!v[$0]++' | head -10)
  finis=inconnu
  ! grep -qs '<testcase ' "$T/junit/$k-$i-"* || finis=$(sed -n 's/^finis //p' "$T/lu")
  coupure="limite $lim s, durée $d s, fichiers de tests finis : $finis"
  coupures="$coupures${coupures:+
}coupure: $coupure"
fi

tail -n 40 "$T/sortie" >"$L.tmp"
[ $c = 0 ] && bash "$D/durees.sh" tâche "$T/junit" >>"$L.tmp"
{
  echo "empreinte: $(empreinte) exit: $c données: $(donnees_mo) Mo zones: $zl"; echo "commande: $cmd"
  if [ $c = 124 ]; then printf '%s\n' "$coupures"; [ -z "$vus" ] || echo "échec: oui"; fi
  cat "$L.tmp"
} >"$L"; rm -f "$L.tmp"
[ "$(head -1 "$L" | cut -d' ' -f2)" = "$avant" ] || echo "ATTENTION: les tests ont modifié des fichiers suivis (empreinte $avant avant, $(head -1 "$L" | cut -d' ' -f2) après)"
cat "$L"
if [ $c = 124 ]; then
  if [ -n "$vus" ]; then
    echo "LIMITE DE TEMPS ATTEINTE: $coupure ; un test est en échec : pas de relance, corrige-le."
    printf '%s\n' "$vus"
  else
    echo "LIMITE DE TEMPS ATTEINTE: $coupure ; aucun test en échec n'a été vu."
    if [ "$(printf '%s\n' "$coupures" | grep -c .)" = 1 ]; then relance "$(conseillee "$lim")"
    else
      echo "LIMITE À ARBITRER: $(printf '%s\n' "$coupures" | awk '{ sub(/^coupure: /, ""); printf "%scoupure %d : %s", (NR > 1 ? " ; " : ""), NR, $0 }')"
      echo "Il faut l'accord de l'humain avant toute autre relance (--accord)."
    fi
  fi
fi
exit $c
