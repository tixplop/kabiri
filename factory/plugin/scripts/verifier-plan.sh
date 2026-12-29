#!/usr/bin/env bash
# Contrôles mécaniques de plan.md et spec.md après un passage de l'architecte (ou de l'ux-designer).
# Usage : verifier-plan.sh
# Sortie : "DÉFAUT: …" (bloquant), "AVERTISSEMENT: …", puis "VERDICT: OK" (code 0) ou "VERDICT: n défauts" (code 1).
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
[ -f "$PLAN" ] || erreur "pas de $PLAN"
[ -f "$SPEC" ] || erreur "pas de $SPEC"
A=$F/plan-archive.md
n=0
defaut() { echo "DÉFAUT: $*"; n=$((n + 1)); }
avert() { echo "AVERTISSEMENT: $*"; }

# En-tête
nom=$(produit)
echo "$nom" | grep -qE '^[a-z0-9]+(-[a-z0-9]+)*$' || defaut "Produit: « $nom » n'est pas un slug (minuscules ASCII, chiffres, tirets)"

# Commandes
for c in install lint; do [ -n "$(commande "$c")" ] || defaut "commande $c absente"; done
# Toute la suite : la commande test, ou à sa place au moins deux « test lot » et test rapide.
lots=$(lignes_commandes | grep -c '^test lot ')
if [ "$lots" = 0 ]; then
  [ -n "$(commande test)" ] || defaut "ni commande test ni lots de test"
  [ -n "$(commande "test rapide")" ] || avert "pas de commande test rapide : le test de tâche lancera toute la suite"
else
  [ "$lots" -ge 2 ] || defaut "un seul lot de test : il en faut au moins deux, sinon la commande test"
  [ -n "$(commande "test rapide")" ] || defaut "lots de test sans commande test rapide"
  [ -z "$(commande test)" ] || defaut "la commande test et les lots de test sont là ensemble : les lots remplacent test"
fi
while IFS="$(printf '\t')" read -r nom c; do
  case "$nom" in
    test* | lint | install | préparer)
      case "$c" in *timeout\ -k*) ;; *) defaut "$nom : pas de limite de temps (timeout -k 10 <s>)" ;; esac
      case "$c" in *--watch* | *" watch"*) defaut "$nom : mode watch interdit" ;; esac ;;
  esac
  case "$nom" in test*) case "$c" in *.test-data*) ;; *) defaut "$nom : n'écrit pas dans .test-data (rm -rf .test-data && mkdir .test-data && TMPDIR=\$PWD/.test-data …)" ;; esac ;; esac
  # Un lot qui vide .test-data/ (et non un sous-dossier à lui) efface les données de l'autre.
  case "$nom" in "test lot "*) ! printf '%s\n' "$c" | grep -qE '(^|[^[:alnum:]_-])rm( +[^&;|]*)?[ /"'"'"']\.test-data(/\*?)?($|[ "'"'"';&|)])' || defaut "$nom : efface .test-data/" ;; esac
  case "$nom" in "test zone "*) [ -n "$(echo "$nom" | awk '{print $4}')" ] || defaut "$nom : aucun chemin pour déclencher la zone" ;; esac
done < <(lignes_commandes)
grep -q '^- Limite données de test: *[0-9]* Go' "$PLAN" || defaut "ligne « - Limite données de test: <n> Go » absente des commandes"

# Tâches
ids=$(taches | cut -f1)
d=$(printf '%s\n' "$ids" | sort | uniq -d | tr '\n' ' '); [ -z "${d// /}" ] || defaut "tâches en double : $d"
[ -f "$A" ] && { d=$(printf '%s\n%s\n' "$ids" "$(taches "$A" | cut -f1)" | grep . | sort | uniq -d | tr '\n' ' '); [ -z "${d// /}" ] || defaut "numéros déjà pris dans plan-archive.md : $d"; }
actives=$(awk '/^### REQ-[0-9]+ / {r = $2} /^Statut: / && r {if ($2 != "retirée") print r; r = ""}' "$SPEC")
while IFS="$(printf '\t')" read -r id st ti; do
  [ -n "$id" ] || continue
  case "$st" in à-faire | fait | bloquée) ;; *) defaut "$id : Statut « $st » (à-faire, fait ou bloquée)" ;; esac
  r=$(champ_tache "$id" REQ)
  [ -n "$r" ] || defaut "$id : ligne REQ: absente (REQ-nnn, ou aucune)"
  [ "$st" = à-faire ] || continue
  # Mots du bloc Détail: (titre non compté), jusqu'à la fin de la tâche ou à une autre ligne de champ.
  m=$(bloc_tache "$id" | LC_ALL=C awk '/^(Statut|REQ|Fichiers|Design|Tests|Contrat|Cause|Travail|Allègement):/ {e = 0}
    /^Détail:/ {e = 1; sub(/^Détail:/, "")} e {m += NF} END {print m + 0}')
  [ "$m" -le 250 ] || avert "$id : Détail: de $m mots (250 au plus)"
  for q in $(echo "$r" | grep -oE 'REQ-[0-9]+'); do printf '%s\n' "$actives" | grep -qx "$q" || defaut "$id : $q absente de spec.md ou retirée"; done
  tl=$(champ_tache "$id" Tests)
  if [ -n "$(echo "$r" | grep -oE 'REQ-[0-9]+')" ] && [ -z "$tl" ]; then defaut "$id : ligne Tests: absente (niveau de test de chaque AC)"; fi
  for a in $(echo "$tl" | grep -oE 'AC-[0-9]+-[0-9]+'); do
    grep -q "^- ${a}[: ]" "$SPEC" || defaut "$id : $a cité dans Tests: mais absent de spec.md"
    echo "$r" | grep -q "REQ-$(echo "$a" | cut -d- -f2)" || defaut "$id : $a appartient à une REQ que la tâche ne cite pas"
  done
done < <(taches)

# Spec et couverture
head -1 "$SPEC" | grep -qE '^Interface: (web|mobile|desktop|tui|cli|aucune)' || defaut "spec.md : première ligne Interface: <web|mobile|desktop|tui|cli|aucune> absente"
for r in $(awk '/^### REQ-[0-9]+ / {if (r && !s) print r; r = $2; s = 0} /^Statut: / {s = 1} END {if (r && !s) print r}' "$SPEC"); do
  defaut "$r sans ligne Statut:"
done
while read -r a r; do
  [ -n "$a" ] && defaut "$a sous $r : le numéro de l'AC doit reprendre celui de sa REQ"
done < <(awk '/^### REQ-[0-9]+ / {r = $2} /^- AC-[0-9]+-[0-9]+/ {split($2, a, "-"); sub(/:$/, "", a[3]); if ("REQ-" a[2] != r) print "AC-" a[2] "-" a[3], r}' "$SPEC")
d=$(grep -oE '^- AC-[0-9]+-[0-9]+' "$SPEC" | sort | uniq -d | tr '\n' ' '); [ -z "${d// /}" ] || defaut "AC en double dans spec.md : $d"
tous_req=$(cat "$PLAN" "$A" 2>/dev/null | grep '^REQ: ' | grep -oE 'REQ-[0-9]+' | sort -u)
tous_tests=$(cat "$PLAN" "$A" 2>/dev/null | grep '^Tests: ' | grep -oE 'AC-[0-9]+-[0-9]+' | sort -u)
# REQ d'au moins une tâche non bloquée
menees=$(cat "$PLAN" "$A" 2>/dev/null | awk '/^##/ {st = ""} /^Statut: / {st = $2} /^REQ: / && st != "bloquée"' | grep -oE 'REQ-[0-9]+' | sort -u)
planifiees=$(taches | awk -F'\t' '$2 == "à-faire" {print $1}' | while read -r t; do champ_tache "$t" REQ; done | grep -oE 'REQ-[0-9]+' | sort -u)
for r in $actives; do
  printf '%s\n' "$tous_req" | grep -qx "$r" || { defaut "$r active mais couverte par aucune tâche (plan.md ou plan-archive.md)"; continue; }
  printf '%s\n' "$menees" | grep -qx "$r" || avert "$r active, mais toutes ses tâches sont bloquées : elle n'est pas réalisée"
  for a in $(awk -v t="### $r " 'index($0, t) == 1 {e = 1; next} e && /^##/ {exit} e' "$SPEC" | grep -oE '^- AC-[0-9]+-[0-9]+' | cut -c3-); do
    printf '%s\n' "$tous_tests" | grep -qx "$a" && continue
    if printf '%s\n' "$planifiees" | grep -qx "$r"; then defaut "$a : aucune ligne Tests: ne le prévoit, alors que $r est planifiée"
    else avert "$a : absent de toute ligne Tests: (tâche ancienne sans ligne Tests: ?)"; fi
  done
done

if [ $n = 0 ]; then echo "VERDICT: OK"; else echo "VERDICT: $n défauts"; exit 1; fi
