#!/usr/bin/env bash
# Version du produit dans ses manifestes : la seule façon de l'écrire. Source : le tag (version_cible).
# Usage : version.sh lire                       version de chaque manifeste, et la version à livrer
#         version.sh ecrire vX.Y.Z              écrit la version (et les fichiers de verrouillage), commite chore(version)
#         version.sh aligner [patch|minor|major|vX.Y.Z]
#                                               écrit la version à livrer si un manifeste en diffère (fin de build et d'improve) ;
#                                               sa ligne « VERSION ALIGNÉE: vX.Y.Z » la donne dans tous les cas, avec
#                                               « (déjà taguée) » s'il n'y a rien à livrer
#         version.sh reunir                     pendant une fusion : la version du projet aux trois états de chaque
#                                               manifeste ou verrou en conflit, puis réunit leurs autres changements
# pubspec.yaml : le numéro de build (+N) augmente de 1 à chaque écriture. Code 1 : rien d'écrit (déjà aligné).
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
exiger_produit
git -C "$S" rev-parse -q --verify HEAD >/dev/null || erreur "le dépôt n'a aucun commit"

remplacer() { # fichier, programme awk qui lit la version dans v : réécrit le fichier en place
  awk -v v="$2" "$3" "$S/$1" >"$S/$1.tmp" && mv "$S/$1.tmp" "$S/$1"
}

# Fichier de verrouillage voisin : entrée [[package]] du paquet lui-même (Cargo.lock, uv.lock, poetry.lock).
verrou_toml() { # dossier, nom du paquet, version
  for l in Cargo.lock uv.lock poetry.lock; do
    vf=$1$l; [ -f "$S/$vf" ] || continue
    awk -v n="$2" -v v="$3" '/^\[\[package\]\]/ {p = 0} $0 == "name = \"" n "\"" {p = 1}
      p && /^version = "/ {print "version = \"" v "\""; p = 0; next} {print}' "$S/$vf" >"$S/$vf.tmp" && mv "$S/$vf.tmp" "$S/$vf"
    ECRITS="$ECRITS $vf"
  done
}

# Écrit la version, telle quelle, dans un manifeste et ses fichiers de verrouillage ; ECRITS reçoit les fichiers.
poser() { # manifeste, version
  pf=$1 pv=$2
  dir=$(dirname "$pf")/; [ "$dir" = ./ ] && dir=
  case "$pf" in
    *package.json)
      remplacer "$pf" "$pv" '!f && /^[[:blank:]]*"version": *"/ {sub(/"version": *"[^"]*"/, "\"version\": \"" v "\""); f = 1} {print}'
      nom=$(sed -n 's/^[[:blank:]]*"name": *"\([^"]*\)".*/\1/p' "$S/$pf" | head -1)
      if [ -f "$S/${dir}package-lock.json" ]; then
        awk -v n="$nom" -v v="$pv" 'k && /"version": *"/ {sub(/"version": *"[^"]*"/, "\"version\": \"" v "\""); k = 0; c++} {k = (c < 2 && $0 ~ "^[[:blank:]]*\"name\": *\"" n "\""); print}' \
          "$S/${dir}package-lock.json" >"$S/${dir}package-lock.json.tmp" && mv "$S/${dir}package-lock.json.tmp" "$S/${dir}package-lock.json"
        ECRITS="$ECRITS ${dir}package-lock.json"
      fi ;;
    *Cargo.toml | *pyproject.toml)
      remplacer "$pf" "$pv" '/^\[/ {s = ($0 ~ /^\[(package|workspace\.package|project|tool\.poetry)\]/)} s && !f && /^version *= *"/ {print "version = \"" v "\""; f = 1; next} {print}'
      nom=$(awk '/^\[/ {s = ($0 ~ /^\[(package|project|tool\.poetry)\]/)} s && /^name *= *"/ {sub(/^name *= *"/, ""); sub(/".*/, ""); print; exit}' "$S/$pf")
      [ -n "$nom" ] && verrou_toml "$dir" "$nom" "$pv" ;;
    *pubspec.yaml) remplacer "$pf" "$pv" '!f && /^version: / {print "version: " v; f = 1; next} {print}' ;;
  esac
  ECRITS="$ECRITS $pf"
}

ecrire() { # vX.Y.Z
  v=${1#v}
  echo "$v" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$' || erreur "version invalide : $1"
  n=0
  for f in $(manifestes); do
    a=$(version_de "$f"); [ -n "$a" ] || continue
    nv=$v
    case "$f" in
      *pubspec.yaml)
        # Numéro de build : jamais évalué (un calcul bash exécute « x[$(…)] »), donc des chiffres seuls, en base 10.
        case "$a" in *+*)
          b=${a##*+}; case "$b" in *[!0-9]*) b= ;; esac
          nv="$v+$((10#${b:-0} + 1))" ;;
        esac ;;
    esac
    ECRITS=
    poser "$f" "$nv"
    git -C "$S" add $ECRITS; n=$((n + 1))
    echo "ÉCRIT: $f $a → $(version_de "$f")"
  done
  [ $n -gt 0 ] || { echo "AUCUN MANIFESTE avec une version : rien à écrire"; return 1; }
  if git -C "$S" diff --cached --quiet; then echo "DÉJÀ ALIGNÉ: v$v"; return 1; fi
  git -C "$S" commit -qm "chore(version): v$v" && echo "COMMIT: $(git -C "$S" log -1 --format='%h %s')"
  # Une version écrite en dur ailleurs que dans les manifestes ne suivra pas : à signaler.
  for x in $(for f in $(manifestes); do version_de "$f" HEAD~1; done | sed 's/+.*//' | sort -u); do
    git -C "$S" grep -nF -- "$x" -- . ':!*.lock' ':!*package-lock.json' ':!CHANGELOG*' $(for f in $(manifestes); do echo ":!$f"; done) 2>/dev/null |
      head -5 | sed "s/^/EN DUR (ancienne version $x) : /"
  done
}

# Fusion en cours : deux numéros de version différents ne font pas un conflit. Les trois états (1 : commun,
# 2 : ticket, 3 : projet) reçoivent celui du projet, puis le reste se réunit ligne par ligne.
reunir() {
  T=$(mktemp -d) || erreur "pas de dossier temporaire"
  trap 'rm -rf "$T"' EXIT
  for f in $(manifestes | sort -u); do
    dir=$(dirname "$f")/; [ "$dir" = ./ ] && dir=
    en_conflit=
    for vf in "$f" "${dir}package-lock.json" "${dir}Cargo.lock" "${dir}uv.lock" "${dir}poetry.lock"; do
      [ "$(git -C "$S" ls-files -u -- "$vf" | wc -l)" -eq 3 ] && en_conflit="$en_conflit $vf"
    done
    [ -n "$en_conflit" ] || continue
    for e in 1 2 3; do
      mkdir -p "$T/$e/$dir" && cp "$S/$f" "$T/$e/$f"
      for vf in $en_conflit; do git -C "$S" show ":$e:$vf" >"$T/$e/$vf"; done
    done
    v=$(S=$T/3; version_de "$f")
    [ -n "$v" ] || continue
    for e in 1 2 3; do ECRITS=; S=$T/$e poser "$f" "$v"; done
    for vf in $en_conflit; do
      # Un autre changement en conflit reste, avec ses marques.
      if git merge-file -q -p -L ticket -L départ -L projet "$T/2/$vf" "$T/1/$vf" "$T/3/$vf" >"$S/$vf"; then git -C "$S" add "$vf"; fi
    done
  done
}

case "${1:-}" in
  lire)
    for f in $(manifestes); do echo "MANIFESTE: $f $(version_de "$f" || true)"; done | grep -v ' $' || echo "MANIFESTE: aucun avec une version"
    version_cible "${2:-}"; echo "À LIVRER: $CIBLE ($RAISON)" ;;
  reunir) reunir ;;
  ecrire) [ -n "${2:-}" ] || erreur "usage : version.sh ecrire vX.Y.Z"; ecrire "$2" ;;
  aligner)
    t=$(dernier_tag)
    [ -z "$t" ] || [ -n "$(git -C "$S" log --format=%h "$t"..HEAD | head -1)" ] || { echo "RIEN À LIVRER: aucun commit depuis $t"; echo "VERSION ALIGNÉE: $t (déjà taguée)"; exit 0; }
    version_cible "${2:-}"
    echo "VERSION ALIGNÉE: $CIBLE"
    ecart=$(for f in $(manifestes); do x=$(version_de "$f"); [ -z "$x" ] || [ "${x%%+*}" = "${CIBLE#v}" ] || echo "$f"; done)
    if [ -z "$ecart" ]; then echo "DÉJÀ ALIGNÉ: $CIBLE ($RAISON)"; exit 0; fi
    echo "À LIVRER: $CIBLE ($RAISON)"; ecrire "$CIBLE" || exit 0 ;;
  *) erreur "usage : version.sh lire | ecrire vX.Y.Z | aligner [patch|minor|major|vX.Y.Z] | reunir" ;;
esac
