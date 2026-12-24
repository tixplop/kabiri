#!/usr/bin/env bash
# Résout le périmètre, la version et le slug d'une revue de projet (factory:review).
# Usage : perimetre-review.sh [dépôt entier | <tag> | <tag>..<ref>] [slug]
# Sortie : PÉRIMÈTRE, VERSION, SLUG, et ARBRE si des modifications ne sont pas commitées.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
git -C "$S" rev-parse -q --verify HEAD >/dev/null || { echo "ARRÊT: dépôt absent ou sans commit"; exit 3; }
p="" slug=""
if [ "${1:-}" = dépôt ] && [ "${2:-}" = entier ]; then p="dépôt entier"; shift 2
elif [ "${1:-}" = "dépôt entier" ]; then p="dépôt entier"; shift
elif [ -n "${1:-}" ]; then
  case "$1" in
    *..*) a=${1%%..*} b=${1#*..} ;;
    *) a=$1 b=HEAD ;;
  esac
  if git -C "$S" rev-parse -q --verify "$a^{commit}" >/dev/null && git -C "$S" rev-parse -q --verify "${b:-HEAD}^{commit}" >/dev/null; then
    p="$a..${b:-HEAD}"; shift
  elif [ $# -ge 2 ] || echo "$1" | grep -qE '^v?[0-9]|\.\.'; then
    echo "ARRÊT: « $1 » n'existe pas dans le dépôt. Tags : $(git -C "$S" tag --sort=-v:refname | head -10 | tr '\n' ' ')"; exit 3
  fi
fi
slug=${1:-}
if [ -z "$p" ]; then
  t=$(dernier_tag)
  if [ -z "$t" ] || [ "$(git -C "$S" rev-list -n1 "$t")" = "$(git -C "$S" rev-parse HEAD)" ]; then p="dépôt entier"; else p="$t..HEAD"; fi
fi
if [ -n "$slug" ]; then slug=$(echo "$slug" | iconv -f utf-8 -t ascii//TRANSLIT 2>/dev/null || echo "$slug")
  slug=$(echo "$slug" | tr 'A-Z' 'a-z' | sed 's/[^a-z0-9]\{1,\}/-/g; s/^-//; s/-$//')
elif [ "$p" = "dépôt entier" ]; then slug=audit-complet
else slug="depuis-$(echo "${p%%..*}" | tr . -)"; fi
echo "PÉRIMÈTRE: $p"
echo "VERSION: $(git -C "$S" describe --tags --always --match 'v[0-9]*')"
echo "SLUG: $slug"
n=$(git -C "$S" status --porcelain | wc -l | tr -d ' ')
[ "$n" = 0 ] || echo "ARBRE: $n fichiers modifiés non commités : ils ne seront pas relus"
