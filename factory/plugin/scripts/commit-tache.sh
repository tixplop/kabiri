#!/usr/bin/env bash
# Commite une tâche relue OK, puis passe son Statut à fait dans plan.md.
# Usage : commit-tache.sh T-nnn [feat|fix|perf|test|docs|chore]   (titre tiré de plan.md ; défaut feat, fix si le titre commence par « corriger »)
#         commit-tache.sh - <type> "<sujet>"                       (correction hors tâche : régression, suite rouge)
# Refuse (code 1) si le test de tâche tracé n'est pas vert sur le diff actuel.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
T=${1:-}; [ -n "$T" ] || erreur "usage : commit-tache.sh T-nnn [type] | - <type> \"<sujet>\""
L=$F/last-test.log
e=$(empreinte)
[ -n "$(git -C "$S" diff --cached "$(base)" --name-only)" ] || erreur "rien à commiter dans $S"
h=$(head -1 "$L" 2>/dev/null)
if [ "$(echo "$h" | cut -d' ' -f2)" != "$e" ] || ! echo "$h" | grep -q ' exit: 0 '; then
  suivi message alerte "commit ${T} refusé : test de tâche pas vert sur ce diff"
  echo "REFUSÉ: le test de tâche tracé n'est pas vert sur ce diff (tracé : ${h:-aucun} ; empreinte actuelle : $e). Une passe de correction : « Corrections: relance test-tache.sh »."
  exit 1
fi
if [ "$T" = - ]; then
  ty=${2:-fix}; sujet=${3:-}; [ -n "$sujet" ] || erreur "sujet manquant"
  git -C "$S" commit -qm "$ty: $sujet" || exit 1
else
  titre=$(bloc_tache "$T" | head -1 | sed 's/^### T-[0-9]* *[—-]* *//')
  [ -n "$titre" ] || erreur "tâche $T absente de $PLAN"
  ty=${2:-}
  [ -n "$ty" ] || case "$titre" in [Cc]orriger* | [Cc]orrection*) ty=fix ;; *) ty=feat ;; esac
  git -C "$S" commit -qm "$ty($T): $titre" || exit 1
  poser_champ "$T" Statut fait
fi
echo "COMMIT: $(git -C "$S" log -1 --format='%h %s')"
suivi message info "commit $(git -C "$S" log -1 --format='%h %s')"
