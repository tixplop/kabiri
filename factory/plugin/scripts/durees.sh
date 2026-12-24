#!/usr/bin/env bash
# Durées des tests, lues dans les rapports JUnit que les commandes de test écrivent dans .test-data/junit/*.xml.
# Une information pour l'humain et l'architecte : rien ici ne fait échouer une suite ni ne crée de tâche.
# Usage : durees.sh suite <commit> <durée s>   après une suite verte : met à jour l'historique et la page de suivi
#         durees.sh tâche <dossier>            tests ajoutés ou modifiés par le diff et trop lents (TEST LENT: …) ;
#                                              zone-*.xml : seuil de 2 s ; e2e-*.xml : 8 s
#         durees.sh                            rapport de la dernière suite verte
# Machine : sa vitesse varie d'un jour à l'autre, mais ralentit tous les tests à la fois. Le facteur machine est la
# médiane des rapports durée / durée habituelle de tous les tests ; chaque durée est divisée par lui. Un test « en
# hausse » a donc ralenti plus que les autres. Durée habituelle : médiane des 10 dernières suites vertes au plus.
# Historique (.kabiri/factory/durees/) : suites.tsv (date, commit, durée s, durée corrigée s, tests, facteur) ;
# tests.tsv (test, durées corrigées en ms). Page de suivi : suivis/tests.js.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
export LC_ALL=C
H=$F/durees G=$F/suivis
T=$(mktemp -d) || exit 2; trap 'rm -rf "$T"' EXIT

# Fichiers JUnit → test<TAB>ms (classe › nom ; le plus long si un nom revient).
junit() {
  for f in "$@"; do [ -f "$f" ] && { tr '\n\t' '  ' <"$f"; echo; }; done | awk '
    function attr(s, n) { if (!match(s, " " n "=\"[^\"]*\"")) return ""; s = substr(s, RSTART + length(n) + 3, RLENGTH - length(n) - 4)
      gsub(/&lt;/, "<", s); gsub(/&gt;/, ">", s); gsub(/&quot;/, "\"", s); gsub(/&apos;|&#39;/, "\047", s); gsub(/&#(10|xA|9|x9);/, " ", s); gsub(/&amp;/, "\\&", s); return s }
    { n = split($0, a, /<testcase /)
      for (i = 2; i <= n; i++) { s = " " a[i]; nom = attr(s, "name"); c = attr(s, "classname"); t = attr(s, "time") * 1000
        if (nom == "") continue
        if (c != "" && index(nom, c) != 1) nom = c " › " nom
        if (!(nom in m) || t > m[nom]) m[nom] = t } }
    END { for (k in m) printf "%s\t%d\n", k, m[k] }' | sort
}
# tests.tsv → test<TAB>durée habituelle (ms)<TAB>nombre de mesures
habituelles() {
  [ -f $H/tests.tsv ] || return 0
  awk -F'\t' '{ n = split($2, v, " "); for (i = 2; i <= n; i++) { x = v[i] + 0; for (j = i - 1; j > 0 && v[j] + 0 > x; j--) v[j + 1] = v[j]; v[j + 1] = x }
    printf "%s\t%d\t%d\n", $1, (n % 2 ? v[(n + 1) / 2] : (v[n / 2] + v[n / 2 + 1]) / 2), n }' $H/tests.tsv
}
# Facteur machine : $T/hab et $T/maintenant ; 1 s'il y a moins de 5 tests connus d'au moins 20 ms.
facteur() {
  awk -F'\t' 'FILENAME == ARGV[1] { h[$1] = $2; next } ($1 in h) && h[$1] >= 20 { print $2 / h[$1] }' "$T/hab" "$T/maintenant" | sort -n |
    awk '{ v[NR] = $1 } END { f = NR < 5 ? 1 : NR % 2 ? v[(NR + 1) / 2] : (v[NR / 2] + v[NR / 2 + 1]) / 2; if (f <= 0) f = 1; printf "%.3f\n", f }'
}
secondes() { awk -v m="$1" 'BEGIN { printf "%.1f", m / 1000 }'; }

rapport() {
  [ -s $H/suites.tsv ] || { echo "DURÉES: aucune suite verte mesurée"; return; }
  tail -10 $H/suites.tsv | awk -F'\t' 'NR == 1 { d = $1; a = $4; na = $5 } { c = $2; s = $3; k = $4; n = $5; f = $6 }
    END { printf "DURÉES: %s · %d s", c, s
      if (n) printf " · %d tests", n
      if (f >= 1.1) printf " · machine %.1f fois plus lente que d\047habitude (%d s à vitesse habituelle)", f, k
      if (NR > 1 && a > 0) { printf " · %+d %% depuis le %s", (k - a) * 100 / a, substr(d, 1, 10); if (n && na) printf " (%+d tests)", n - na }
      print "" }'
  if [ -s $H/hausses.tsv ]; then
    head -5 $H/hausses.tsv | awk -F'\t' '{ printf "EN HAUSSE: %s : %.1f → %.1f s (+%d %%)\n", $1, $2 / 1000, $3 / 1000, $4 }'
    n=$(grep -c . $H/hausses.tsv); [ "$n" -le 5 ] || echo "EN HAUSSE: … $((n - 5)) autres sur la page de suivi"
  fi
  [ ! -s $H/lents.tsv ] || head -5 $H/lents.tsv | awk -F'\t' '{ printf "PLUS LENT: %s : %.1f s\n", $1, $2 / 1000 }'
  [ -s $H/tests.tsv ] || echo "DURÉES PAR TEST: non mesurées (aucun rapport JUnit dans .test-data/junit/)"
}

page() { # $H/*.tsv → suivis/tests.js
  mkdir -p $G
  { printf 'testsRecus({"suites": ['
    tail -20 $H/suites.tsv | awk -F'\t' '{ printf "%s{\"date\": \"%s\", \"commit\": \"%s\", \"duree\": %d, \"corrigee\": %d, \"tests\": %d, \"facteur\": %s}", (NR > 1 ? ", " : ""), $1, $2, $3, $4, $5, $6 }'
    J='function j(s) { gsub(/\\/, "\\\\", s); gsub(/"/, "\\\"", s); gsub(/[\001-\037]/, " ", s); return "\"" s "\"" }'
    printf '], "hausses": ['
    head -50 $H/hausses.tsv | awk -F'\t' "$J"'{ printf "%s{\"nom\": %s, \"avant\": %d, \"apres\": %d, \"pct\": %d, \"mesures\": %d}", (NR > 1 ? ", " : ""), j($1), $2, $3, $4, $5 }'
    printf '], "lents": ['
    head -10 $H/lents.tsv | awk -F'\t' "$J"'{ printf "%s{\"nom\": %s, \"duree\": %d}", (NR > 1 ? ", " : ""), j($1), $2 }'
    printf ']});\n'
  } >$G/tests.js.tmp && mv $G/tests.js.tmp $G/tests.js
}

case "${1:-}" in
  "") rapport ;;
  suite)
    [ $# = 3 ] || erreur "usage : durees.sh suite <commit> <durée s>"
    mkdir -p $H
    junit "$S"/.test-data/junit/*.xml >"$T/maintenant"; habituelles >"$T/hab"
    f=$(facteur); n=$(grep -c . "$T/maintenant")
    : >"$T/hausses"; : >"$T/lents"
    if [ "$n" -gt 0 ]; then
      # En hausse : 30 % et 0,3 s au moins de plus que d'habitude, à vitesse de machine égale ; les plus gros surcoûts d'abord.
      awk -F'\t' -v f="$f" 'FILENAME == ARGV[1] { h[$1] = $2; m[$1] = $3; next }
        ($1 in h) { v = $2 / f; e = v - h[$1]; if (e >= 300 && v >= h[$1] * 1.3) printf "%d\t%s\t%d\t%d\t%d\t%d\n", e, $1, h[$1], v, e * 100 / (h[$1] > 0 ? h[$1] : 1), m[$1] }' "$T/hab" "$T/maintenant" |
        sort -rn | cut -f2- >"$T/hausses"
      awk -F'\t' -v f="$f" '{ printf "%d\t%s\n", $2 / f, $1 }' "$T/maintenant" | sort -rn | head -10 | awk -F'\t' '{ print $2 "\t" $1 }' >"$T/lents"
      touch $H/tests.tsv
      # Seuls les tests de cette suite restent : un test supprimé disparaît de l'historique.
      awk -F'\t' -v f="$f" 'FILENAME == ARGV[1] { h[$1] = $2; next }
        { n = split(h[$1], v, " "); s = ""; for (i = (n > 9 ? n - 8 : 1); i <= n; i++) s = s v[i] " "; printf "%s\t%s%d\n", $1, s, $2 / f }' $H/tests.tsv "$T/maintenant" >"$T/tests" && mv "$T/tests" $H/tests.tsv
    fi
    mv "$T/hausses" $H/hausses.tsv; mv "$T/lents" $H/lents.tsv
    printf '%s\t%s\t%d\t%d\t%d\t%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$2" "$3" "$(awk -v d="$3" -v f="$f" 'BEGIN { printf "%d", d / f + .5 }')" "$n" "$f" >>$H/suites.tsv
    page; rapport ;;
  tâche | tache)
    R=${2:-}; [ -d "$R" ] || erreur "usage : durees.sh tâche <dossier des rapports JUnit>"
    junit "$R"/*.xml >"$T/maintenant"; [ -s "$T/maintenant" ] || exit 0
    habituelles >"$T/hab"; f=$(facteur)
    git -C "$S" diff --cached -W "$(base)" >"$T/diff"
    lents() { # seuil en s, rapports : les tests au-delà du seuil dont le nom court figure dans le diff
      seuil=$1; shift
      junit "$@" | awk -F'\t' -v f="$f" -v s="$seuil" '$2 / f > s * 1000 { printf "%s\t%d\n", $1, $2 / f }' |
        while IFS="$(printf '\t')" read -r nom ms; do
          court=${nom##*::}; court=${court##* › }; court=${court##* > } # module::test, describe › test, suite > test
          grep -qF -- "$court" "$T/diff" && echo "TEST LENT: $nom : $(secondes "$ms") s (seuil $seuil s)"
        done
    }
    lents 2 "$R"/zone-*.xml; lents 8 "$R"/e2e-*.xml
    exit 0 ;;
  *) erreur "usage : durees.sh [suite <commit> <durée s> | tâche <dossier>]" ;;
esac
