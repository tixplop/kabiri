#!/usr/bin/env bash
# Met de côté une tâche toujours en échec : son travail part dans project/factory/bloquees/T-nnn.patch
# (lisible par l'architecte en mode déblocage) et dans un stash nommé, l'arbre revient à HEAD,
# et la tâche passe Statut: bloquée avec sa cause.
# Usage : bloquer-tache.sh T-nnn "<cause en une ligne>"
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
T=${1:-}; cause=${2:-}
[ -n "$T" ] && [ -n "$cause" ] || erreur "usage : bloquer-tache.sh T-nnn \"<cause>\""
[ -n "$(bloc_tache "$T")" ] || erreur "tâche $T absente de $PLAN"
P=$F/bloquees/$T.patch garde=
git -C "$S" add -A
if [ -n "$(git -C "$S" diff --cached "$(base)" --name-only)" ]; then
  mkdir -p "$F/bloquees"
  git -C "$S" diff --cached "$(base)" --binary >"$P"
  [ -s "$P" ] || erreur "impossible d'écrire $P : rien n'a été annulé"
  if git -C "$S" rev-parse -q --verify HEAD >/dev/null; then
    git -C "$S" stash push -q -m "$T bloquée : $cause" || erreur "stash impossible : rien n'a été annulé (patch dans $P)"
  else
    git -C "$S" rm -rq --cached . && git -C "$S" clean -fdq # premier commit pas encore fait : le patch suffit
  fi
  garde=oui
  echo "MIS DE CÔTÉ: $P ($(grep -c '^diff --git' "$P") fichiers)"
else
  echo "MIS DE CÔTÉ: rien (arbre déjà propre)"
fi
poser_champ "$T" Statut bloquée
poser_champ "$T" Cause "$cause"
[ -z "$garde" ] || poser_champ "$T" Travail "$P"
echo "STATUT: $T bloquée"
suivi message alerte "$T bloquée : $cause${garde:+ (travail gardé dans $P)}"
