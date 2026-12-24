#!/usr/bin/env bash
# Test de tâche du developer, tracé dans project/factory/last-test.log. À lancer depuis la racine du projet,
# en arrière-plan (Bash run_in_background).
# Usage : test-tache.sh [--integ <fichiers de test d'intégration…>] [--e2e <fichiers de test e2e…>]
#   --integ : pour une zone dont la commande finit par <fichiers> : les tests d'intégration que la tâche crée
#             ou modifie, plus ceux qui exercent le code modifié. Chacun doit être dans une zone.
#   --e2e   : les tests e2e que la tâche crée ou modifie, ou qui couvrent l'interface qu'elle touche.
# Le script choisit lui-même les zones d'après les chemins du diff (lignes "test zone" de plan.md) :
# sans zone, ou si un fichier n'est dans aucune zone, c'est "test rapide" (ou "test" s'il n'existe pas).
# Vert : signale les tests ajoutés ou modifiés trop lents (TEST LENT: …, durees.sh), sans échouer.
# Chemins : relatifs au dépôt produit, ou à la racine du projet. Une seule commande de test à la fois (code 75).
# Refuse (code 3) de relancer un test rouge sur un diff inchangé ; diff inchangé et déjà vert : rien n'est relancé.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
set -f # les chemins de zone peuvent être des motifs : pas d'expansion sur le disque
L=$F/last-test.log

# Chemin relatif au dépôt produit, même donné depuis la racine du projet (<slug>/tests/x) ou en absolu.
dans_depot() {
  x=${1#"$PWD"/}; y=${x#"$S"/}
  if [ ! -e "$S/$x" ] && [ -e "$S/$y" ]; then printf '%s\n' "$y"; else printf '%s\n' "$x"; fi
}
integ=() e2e=() mode=
for a in "$@"; do
  case "$a" in
    --integ) mode=i ;; --e2e) mode=e ;;
    T-[0-9]*) [ -z "$mode" ] || erreur "argument inattendu : $a" ;; # tâche en premier : inutile, ignorée
    *) a=$(dans_depot "$a"); case $mode in i) integ+=("$a") ;; e) e2e+=("$a") ;; *) erreur "argument inattendu : $a (--integ ou --e2e d'abord)" ;; esac ;;
  esac
done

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
# Chaque commande vide .test-data/ : ses rapports JUnit sont mis de côté avant la suivante.
JU=$(mktemp -d) || exit 2; trap 'rm -rf "$JU"' EXIT
execution=
for i in "${!pieces[@]}"; do
  k=zone; [ "${etiquettes[$i]}" = e2e ] && k=e2e
  execution="$execution${execution:+ && }{ $(limiter "${pieces[$i]}" 300)
} && { for x in .test-data/junit/*.xml; do [ ! -f \"\$x\" ] || cp \"\$x\" \"$JU/$k-$i-\${x##*/}\"; done; }"
done

verrou_tests
trap 'rm -rf "$JU"; liberer_tests' EXIT
avant=$(empreinte)
if head -1 "$L" 2>/dev/null | grep -q "^empreinte: $avant exit: " && [ "$(sed -n 2p "$L")" = "commande: $cmd" ]; then
  ex=$(head -1 "$L" | sed -n 's/.* exit: *\([0-9]*\).*/\1/p')
  if [ "$ex" = 0 ]; then echo "DÉJÀ VERT: même diff et même commande que le dernier test de tâche (empreinte $avant) : rien relancé"; head -1 "$L"; grep "^TEST LENT: " "$L"; exit 0; fi
  echo "RELANCE REFUSÉE: le diff n'a pas changé depuis l'échec (empreinte $avant, exit $ex). Corrige, fais passer les seuls tests en échec avec test ciblé, puis relance."
  exit 3
fi


lancer "$execution" 40 >"$L.tmp"; c=$?
[ $c = 0 ] && bash "$D/durees.sh" tâche "$JU" >>"$L.tmp"
{ echo "empreinte: $(empreinte) exit: $c données: $(donnees_mo) Mo zones: $zl"; echo "commande: $cmd"; cat "$L.tmp"; } >"$L"; rm -f "$L.tmp"
[ "$(head -1 "$L" | cut -d' ' -f2)" = "$avant" ] || echo "ATTENTION: les tests ont modifié des fichiers suivis (empreinte $avant avant, $(head -1 "$L" | cut -d' ' -f2) après)"
[ $c = 124 ] && echo "LIMITE DE TEMPS ATTEINTE: un test bloque (serveur non fermé, attente d'une entrée, boucle…)"
cat "$L"
exit $c
