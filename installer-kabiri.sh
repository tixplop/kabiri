#!/bin/sh
# Installe la dernière version publiée de Kabiri, construite par GitHub, sous Linux ou WSL :
#   curl -fsSL https://github.com/tixplop/kabiri/releases/latest/download/installer-kabiri.sh | sh
# Inclus dans le programme : `kabiri --update` le lance, avec le dossier du programme.
# Réglages : KABIRI_VERSION (une version fixe : v0.2.0, par exemple), KABIRI_DOSSIER (~/.local/bin par défaut).
set -eu

erreur() {
  echo "ERREUR: $1" >&2
  exit 1
}

# Tout est dans une fonction, appelée à la dernière ligne : un script reçu à moitié ne fait rien.
installer() {
  depot=https://github.com/tixplop/kabiri/releases
  archive=kabiri-linux-x86_64.tar.gz
  dossier=${KABIRI_DOSSIER:-$HOME/.local/bin}
  version=${KABIRI_VERSION:-}

  case "$(uname -s) $(uname -m)" in
    "Linux x86_64" | "Linux amd64") ;;
    *) erreur "pas de version prête pour $(uname -s) $(uname -m) : il faut Linux ou WSL sur un processeur x86_64. Compile Kabiri depuis son dépôt (voir le README)." ;;
  esac
  for outil in curl tar gzip sha256sum; do
    command -v "$outil" >/dev/null || erreur "« $outil » est absent : installe-le, puis relance."
  done

  if [ -n "$version" ]; then
    adresse=$depot/download/v${version#v}
  else
    adresse=$depot/latest/download
  fi
  # Pour les tests : les fichiers d'une version, ailleurs que sur GitHub.
  adresse=${KABIRI_ADRESSE:-$adresse}

  mkdir -p "$dossier" 2>/dev/null ||
    erreur "impossible de créer le dossier $dossier. Rien n'a été changé."
  # Dans le dossier d'arrivée : le programme y est ensuite remplacé d'un coup.
  temporaire=$(mktemp -d "$dossier/.kabiri.XXXXXX" 2>/dev/null) ||
    erreur "impossible d'écrire dans le dossier $dossier (protégé en écriture ou disque plein). Rien n'a été changé."
  trap 'rm -rf "$temporaire"' EXIT
  trap 'exit 1' HUP INT TERM

  echo "Téléchargement de Kabiri…"
  for fichier in "$archive" "$archive.sha256"; do
    curl -fsSL --retry 3 -o "$temporaire/$fichier" "$adresse/$fichier" ||
      erreur "téléchargement impossible : $adresse/$fichier. Rien n'a été changé."
  done
  (cd "$temporaire" && sha256sum -c "$archive.sha256" >/dev/null 2>&1) ||
    erreur "l'archive reçue ne correspond pas à son empreinte. Rien n'a été changé."
  tar -xzf "$temporaire/$archive" -C "$temporaire" kabiri
  installee=$("$temporaire/kabiri" --version) ||
    erreur "le programme reçu ne se lance pas sur ce poste. Rien n'a été changé."
  mv -f "$temporaire/kabiri" "$dossier/kabiri"
  echo "Installé : $installee, dans $dossier/kabiri"

  for outil in claude git; do
    command -v "$outil" >/dev/null || echo "À installer aussi : « $outil », dont Kabiri a besoin."
  done
  trouve=$(command -v kabiri || true)
  if [ -z "$trouve" ]; then
    echo "$dossier n'est pas dans ton PATH. Ajoute cette ligne à ton ~/.bashrc (ou ~/.zshrc), puis rouvre le terminal :"
    echo "  export PATH=\"$dossier:\$PATH\""
  elif [ "$trouve" != "$dossier/kabiri" ]; then
    echo "Attention : la commande « kabiri » lance encore $trouve. Retire-le, ou place $dossier avant dans ton PATH."
  else
    echo "Lance « kabiri » dans le dossier d'un projet."
  fi
}

installer
