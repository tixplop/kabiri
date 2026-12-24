#!/usr/bin/env bash
# État de la factory, en lignes courtes "CLÉ: valeur", pour décider où reprendre sans lire les fichiers.
# Usage : etat.sh [chemin des specs, défaut .kabiri/specs]
# PHASE (vue de factory:build) : specs-absentes | atelier-en-cours | spécifier | stack-à-valider |
#   design-à-valider | planifier | boucle | suite | livré
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
SP=${1:-.kabiri/specs}

nspecs=0; [ -d "$SP" ] && nspecs=$(find "$SP" -maxdepth 1 -type f -name '*.md' -size +0 | wc -l | tr -d ' ')
[ -f "$SP" ] && nspecs=1
atelier=$(grep -l '^Atelier: en cours' "$SP"/*.md "$SP" 2>/dev/null | head -3 | tr '\n' ' ')
stack=$(awk '/^### DEC-/ {d = $2} /^Validation humaine: à faire/ && d {print d}' $F/decisions.md 2>/dev/null | tr '\n' ' ')
design=non; grep -q '^Validation humaine: à faire' $F/design-proposal.md 2>/dev/null && design=oui

echo "SPECS: $nspecs fichier(s) dans $SP${atelier:+ · atelier en cours : $atelier}"
[ -f "$SPEC" ] && echo "SPEC: oui · $(head -1 "$SPEC") · $(grep -c '^### REQ-' "$SPEC") REQ dont $(grep -c '^Statut: active' "$SPEC") actives" || echo "SPEC: non"
echo "DESIGN: $([ -f $F/design.md ] && echo oui || echo non) · design system : $([ -f $F/design-system.md ] && echo oui || echo non) · proposition à valider : $design"
[ -n "$stack" ] && echo "STACK À VALIDER: $stack"

tag="" ; surhead=non
if [ -f "$PLAN" ]; then
  echo "PRODUIT: $(produit)"
  if git -C "$S" rev-parse -q --verify HEAD >/dev/null 2>&1; then
    tag=$(dernier_tag)
    [ -n "$tag" ] && [ "$(git -C "$S" rev-list -n1 "$tag")" = "$(git -C "$S" rev-parse HEAD)" ] && surhead=oui
    np=$(git -C "$S" status --porcelain | wc -l | tr -d ' ')
    echo "DÉPÔT: $(git -C "$S" rev-list --count HEAD) commits · HEAD $(git -C "$S" rev-parse --short HEAD) · arbre $([ "$np" = 0 ] && echo propre || echo "modifié ($np fichiers)")"
    echo "DERNIER TAG: ${tag:-aucun}$([ -n "$tag" ] && echo " · sur HEAD : $surhead · $(git -C "$S" rev-list --count "$tag"..HEAD) commits depuis")"
    b=$(sed -n 's/^Bump à livrer: *//p' "$PLAN" | head -1); [ -n "$b" ] && echo "BUMP À LIVRER: $b"
    mv_=$(for f in $(manifestes); do x=$(version_de "$f"); [ -n "$x" ] && printf '%s ' "$f=$x"; done)
    if [ -n "$tag" ] && [ "$surhead" = non ]; then version_cible; echo "VERSION À LIVRER: $CIBLE ($RAISON)${mv_:+ · manifestes : $mv_}"
    else echo "VERSION: ${tag:-aucune livrée}${mv_:+ · manifestes : $mv_}"; fi
    h=$(head -1 $F/full-test.log 2>/dev/null)
    if echo "$h" | grep -q "^commit: $(git -C "$S" rev-parse --short HEAD) exit: 0 " && [ "$np" = 0 ]; then echo "SUITE: verte sur HEAD · $h"
    else echo "SUITE: à lancer${h:+ · dernière : $h}"; fi
  else
    echo "DÉPÔT: $([ -d "$S/.git" ] && echo 'sans commit' || echo absent)"
  fi
fi

if [ -f "$PLAN" ]; then
  t=$(taches)
  echo "TÂCHES: $(printf '%s\n' "$t" | grep -c . ) · à-faire $(printf '%s\n' "$t" | awk -F'\t' '$2 == "à-faire"' | grep -c .) · fait $(printf '%s\n' "$t" | awk -F'\t' '$2 == "fait"' | grep -c .) · bloquée $(printf '%s\n' "$t" | awk -F'\t' '$2 == "bloquée"' | grep -c .)"
  printf '%s\n' "$t" | awk -F'\t' '$2 != "fait" && $1 {print $1 " " $2 " — " $3}' | while read -r id rest; do
    c=$(champ_tache "$id" Corrections); r=$(champ_tache "$id" Relances); k=$(champ_tache "$id" Cause)
    echo "$id $rest${c:+ · corrections $c}${r:+ · relances $r}${k:+ · cause : $k}"
  done
  p=$(printf '%s\n' "$t" | awk -F'\t' '$2 == "à-faire" {print $1; exit}')
  echo "PROCHAINE: ${p:-aucune}"
fi

[ -f $F/suivis/suivi.json ] && bash "$D/suivi.sh" | head -1

# Une construction lancée par Kabiri et pas finie (suivis/construction, les versions d'avant sur sa première
# ligne) : seule une version apparue depuis dit le produit livré.
livree=$tag
if [ -n "$tag" ] && [ -f $F/suivis/construction ]; then
  livree=$(git -C "$S" tag --merged HEAD --list 'v[0-9]*' | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | grep -vxF -f <(head -1 $F/suivis/construction | tr ' ' '\n'))
fi

# Phase, du point de vue de factory:build
if [ "$nspecs" = 0 ] && [ ! -f "$SPEC" ]; then ph=specs-absentes
elif [ -n "$atelier" ] && [ ! -f "$SPEC" ]; then ph=atelier-en-cours
elif [ -f "$PLAN" ] && [ -n "$livree" ]; then ph=livré
elif [ -f "$PLAN" ] && [ -n "$p" ]; then ph=boucle
elif [ -f "$PLAN" ]; then ph=suite
elif [ -n "$stack" ]; then ph=stack-à-valider
elif [ "$design" = oui ]; then ph=design-à-valider
elif [ -f "$SPEC" ]; then ph=planifier
else ph=spécifier; fi
echo "PHASE: $ph"
