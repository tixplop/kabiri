#!/usr/bin/env bash
# Livraison : vérifie, tague la nouvelle version et pousse la branche et le tag. Ne modifie pas le code.
# Usage : release.sh [patch|minor|major|vX.Y.Z] [local]   livre
#         release.sh --simuler [patch|minor|major|vX.Y.Z] affiche la version qui serait livrée, sans rien faire
#         release.sh --branche                            pousse seulement la branche (rien à taguer)
# Codes : 0 livré · 2 erreur d'usage · 3 rien à livrer ou arrêt (le message dit pourquoi)
#         4 suite pas verte sur HEAD (lance suite.sh, puis relance) · 5 push refusé (le tag reste local)
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
arret() { echo "$*"; suivi message alerte "$*"; exit 3; }
simuler=non local=non branche=non demande=""
for a in "$@"; do
  case "$a" in
    --simuler) simuler=oui ;; --branche) branche=oui ;; local) local=oui ;;
    patch | minor | major | v[0-9]*.[0-9]*.[0-9]*) demande=$a ;;
    *) erreur "argument inconnu : $a" ;;
  esac
done
git -C "$S" rev-parse -q --verify HEAD >/dev/null || arret "ARRÊT: le dépôt n'a aucun commit : la première version se livre avec « Construire », sur la page"
tag=$(dernier_tag); [ -n "$tag" ] || arret "ARRÊT: aucun tag vX.Y.Z dans le dépôt : la première version se livre avec « Construire », sur la page"

br=$(git -C "$S" rev-parse --abbrev-ref HEAD)
distant=$(git -C "$S" config "branch.$br.remote" 2>/dev/null)
[ -n "$distant" ] || { git -C "$S" remote | grep -qx origin && distant=origin || distant=$(git -C "$S" remote | head -1); }
pousser() { # réf…
  for r in "$@"; do
    if ! out=$(git -C "$S" push "$distant" "$r" 2>&1); then
      echo "PUSH REFUSÉ ($r vers $distant) :"; printf '%s\n' "$out" | tail -5
      suivi message erreur "push refusé ($r vers $distant) : $(printf '%s\n' "$out" | tail -1)"; return 5
    fi
  done
}

# Version : dernier tag (ou manifestes au tag, s'ils sont en avance) + bump
version_cible "$demande"; v=$CIBLE
[ "$(max_version "$v" "$(tag_max)")" = "${v#v}" ] && [ "${v#v}" != "$(max_version "$(tag_max)")" ] || erreur "$v n'est pas plus grand que le plus grand tag du dépôt ($(tag_max))"
ecart=$(for f in $(manifestes); do x=$(version_de "$f"); [ -z "$x" ] || [ "${x%%+*}" = "${v#v}" ] || echo "$f=$x"; done | tr '\n' ' ')

if [ $simuler = oui ]; then echo "VERSION: $v ($RAISON)"; [ -n "${ecart// /}" ] && echo "MANIFESTES À ALIGNER: $ecart"; exit 0; fi

if [ -n "$(git -C "$S" status --porcelain)" ]; then
  echo "ARRÊT: des modifications ne sont pas commitées (une évolution semble en cours : « Terminer », sur la page, la reprend) :"
  git -C "$S" status --porcelain | head -20; exit 3
fi

if [ "$(git -C "$S" rev-list -n1 "$tag")" = "$(git -C "$S" rev-parse HEAD)" ]; then
  if [ -n "$distant" ] && [ "$(git -C "$S" rev-parse -q --verify "refs/remotes/$distant/$br")" != "$(git -C "$S" rev-parse HEAD)" ]; then
    if [ $branche = oui ]; then pousser HEAD || exit 5; echo "POUSSÉ: $br vers $distant (sans nouveau tag)"; exit 0; fi
    arret "RIEN À LIVRER: $tag est déjà sur HEAD. BRANCHE NON POUSSÉE vers $distant/$br : release.sh --branche la pousse."
  fi
  arret "RIEN À LIVRER: $tag est déjà sur HEAD."
fi

if [ -n "${ecart// /}" ]; then
  bash "$D/version.sh" ecrire "$v" || exit 2
  suivi message info "manifestes alignés sur $v (étaient : $ecart) : suite à relancer"
  echo "SUITE: à relancer : les manifestes viennent d'être alignés sur $v (étaient : $ecart). Lance suite.sh, puis relance release.sh"
  exit 4
fi
h=$(git -C "$S" rev-parse --short HEAD)
head -1 $F/full-test.log 2>/dev/null | grep -q "^commit: $h exit: 0 " || { echo "SUITE: pas verte sur HEAD ($h) : lance suite.sh, puis relance release.sh"; suivi message info "suite pas verte sur HEAD ($h) : à lancer"; exit 4; }

af=$(taches | awk -F'\t' '$2 == "à-faire" {print $1}' | tr '\n' ' ')
git -C "$S" tag "$v"
suivi message info "tag $v posé (précédent : $tag)"
awk '!/^Bump à livrer:/' "$PLAN" >"$PLAN.tmp" && mv "$PLAN.tmp" "$PLAN"
nc=$(git -C "$S" rev-list --count "$tag".."$v")
echo "VERSION: $v (précédente : $tag ; $RAISON)"
echo "COMMITS: $nc"; [ "$nc" -le 10 ] && git -C "$S" log --format='  - %s' "$tag".."$v"
echo "TESTS: $(head -1 $F/full-test.log)"
[ -n "${af// /}" ] && echo "NON LIVRÉES: tâches à-faire $af"
if [ $local = oui ]; then echo "RESTÉ LOCAL: demandé (local)"
elif [ -z "$distant" ]; then echo "RESTÉ LOCAL: aucun distant ; pour en ajouter un : git remote add origin <url>"
else pousser HEAD "$v" || exit 5; echo "POUSSÉ: $br et $v vers $distant"; suivi message info "$br et $v poussés vers $distant"; fi
