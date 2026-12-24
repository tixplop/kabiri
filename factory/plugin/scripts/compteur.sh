#!/usr/bin/env bash
# Compteurs de la boucle, gardés dans plan.md pour survivre à une reprise de session.
# Usage : compteur.sh T-nnn corrections|relances        → affiche la valeur
#         compteur.sh T-nnn corrections|relances +1     → l'incrémente et affiche la nouvelle valeur
#         compteur.sh T-nnn corrections +1 "<motifs>"   → de même, et garde les motifs du retour, « tests 2 · conformité 1 »
#                                                         (un mot et un nombre chacun), dans .kabiri/factory/relectures.tsv
#         compteur.sh --bilan [n]                       → sur les n dernières tâches faites (20 par défaut, archive comprise) :
#                                                         part revenue en correction, et total des motifs
# Limites (code 1 quand elles sont dépassées après incrément) : 2 corrections, 1 relance.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
R=$F/relectures.tsv # date, tâche, numéro de la correction, motifs
if [ "${1:-}" = --bilan ]; then
  N=${2:-20}; case "$N" in '' | *[!0-9]*) erreur "usage : compteur.sh --bilan [n]" ;; esac
  l=$(cat "$F/plan-archive.md" "$PLAN" 2>/dev/null | awk '
    function sortir() { if (id && st == "fait") print id "\t" c + 0 }
    /^### T-[0-9]+ / { sortir(); id = $2; st = ""; c = 0; next } /^##/ { sortir(); id = "" }
    id && /^Statut: / { st = $2 } id && /^Corrections: / { c = $2 } END { sortir() }' | sort -t- -k2 -n | tail -n "$N")
  [ -n "$l" ] || { echo "BILAN: aucune tâche faite"; exit 0; }
  printf '%s\n' "$l" | awk -F'\t' '{ n++; if ($2 > 0) k++; if ($2 > 1) k2++ }
    END { printf "BILAN: %d des %d dernières tâches faites revenues en correction (%d %%), dont %d plus d\047une fois\n", k, n, k * 100 / n, k2 }'
  printf '%s\n' "$l" | awk -F'\t' 'NR == FNR { T[$1] = 1; next } ($2 in T) && $4 != "" { r++; n = split($4, m, / *· */)
      for (i = 1; i <= n; i++) { split(m[i], x, " "); C[x[1]] += x[2] } }
    END { for (k in C) if (C[k]) print C[k] "\t" k; print -1 "\t" r + 0 }' - "$([ -f "$R" ] && echo "$R" || echo /dev/null)" | sort -rn |
    awk -F'\t' '$1 == -1 { print "MOTIFS: " (o == "" ? "aucun enregistré" : o " (sur " $2 " retours enregistrés)"); next } { o = o (o == "" ? "" : " · ") $2 " " $1 }'
  exit 0
fi
case "${1:-}" in
  T-*) ;;
  *) erreur "usage : compteur.sh T-nnn corrections|relances [+1]" ;;
esac
T=$1
[ -n "$(bloc_tache "$T")" ] || erreur "tâche $T absente de $PLAN"
case "${2:-}" in corrections) c=Corrections max=2 ;; relances) c=Relances max=1 ;; *) erreur "compteur inconnu : ${2:-}" ;; esac
v=$(champ_tache "$T" $c); v=${v:-0}
if [ "${3:-}" = +1 ]; then
  v=$((v + 1)); poser_champ "$T" $c $v
  if [ "$2" = corrections ] && [ -n "${4:-}" ]; then
    m=$(printf '%s' "$4" | sed 's/^MOTIFS: *//' | tr '\t\n' '  ')
    if printf '%s' "$m" | awk '{ n = split($0, a, / *· */); for (i = 1; i <= n; i++) if (a[i] !~ /^ *[^ 0-9]+ [0-9]+ *$/) exit 1 }'; then
      printf '%s\t%s\t%s\t%s\n' "$(date +%F)" "$T" "$v" "$m" >>"$R"
    else echo "MOTIFS IGNORÉS: « $m » (attendu : « tests 2 · conformité 1 »)" >&2; fi
  fi
  [ "$2" = corrections ] && suivi tâche "$T" correction "correction $v/$max"
  echo "$v"
  if [ $v -gt $max ]; then echo "LIMITE DÉPASSÉE: $T, $v ${2} (max $max)"; suivi message alerte "$T : limite de $2 dépassée ($v, max $max)"; exit 1; fi
  suivi message info "$T : ${2%s} $v/$max"
else echo "$v"; fi
