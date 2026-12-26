#!/usr/bin/env bash
# Début d'une évolution : déplace les tâches fait et bloquée de plan.md vers la fin de plan-archive.md.
# plan.md garde son en-tête, ses commandes, ses règles et les tâches à-faire ; les lignes
# de l'ancien budget de la suite (Allègement de la suite:, Palier de la suite:, Budget suite:) sont retirées.
# Projet pris en charge (« Origine: code existant ») : le journal d'une suite rouge (full-test.log, sans
# « AUCUN TEST ») est copié dans suite-avant.log, pour reconnaître ensuite les échecs anciens ; sinon
# suite-avant.log est effacé.
# Usage : archiver-plan.sh
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
A=$F/plan-archive.md
awk -v arch="$A.tmp" '
  function vider() { if (bloc != "") { if (st == "fait" || st == "bloquée") { printf "%s", bloc > arch; n++ } else printf "%s", bloc }; bloc = ""; st = "" }
  /^### T-[0-9]+ / { vider(); bloc = $0 "\n"; dans = 1; next }
  /^##/ { vider(); dans = 0 }
  dans { bloc = bloc $0 "\n"; if ($0 ~ /^Statut: /) st = $2; next }
  /^(Allègement de la suite|Palier de la suite|- Budget suite):/ { next }
  { print }
  END { vider(); print n + 0 > "/dev/stderr" }' "$PLAN" >"$PLAN.tmp" 2>"$PLAN.n" || erreur "archivage impossible"
n=$(cat "$PLAN.n"); rm -f "$PLAN.n"
if [ "$n" -gt 0 ]; then
  [ -f "$A" ] || printf '# Archive du plan\nTâches faites ou bloquées des constructions et évolutions précédentes. Les agents ne lisent pas ce fichier.\n' >"$A"
  { printf '\n## Archivé le %s\n' "$(date +%F)"; cat "$A.tmp"; } >>"$A"
fi
rm -f "$A.tmp"; mv "$PLAN.tmp" "$PLAN"
echo "ARCHIVÉES: $n tâches → $A"

L=$F/full-test.log AVANT=$F/suite-avant.log
if code_existant && [ -f "$L" ] && ! head -1 "$L" | grep -q ' exit: 0 ' && ! grep -q 'AUCUN TEST' "$L"; then
  cp "$L" "$AVANT" || erreur "copie impossible : $AVANT"
else
  rm -f "$AVANT"
fi
