#!/usr/bin/env bash
# Surveille un agent de la factory. Lancé avec Bash en arrière-plan, il ne réveille l'orchestrateur qu'en
# s'arrêtant : à chaque alerte, qu'il écrit d'abord, ou sans rien écrire quand l'agent a fini. Le relevé ACTIF,
# toutes les 5 min, ne va que dans suivis/suivi.json (page de suivi) : réveiller l'orchestrateur pour lui coûterait
# un tour sur tout son contexte. SURVEILLANCE_RELEVES=sortie l'écrit aussi sur la sortie (tests).
# Usage, depuis la racine du projet : surveillance.sh [output_file de l'agent] [--format-connu]
#   --format-connu : FORMAT DU JOURNAL INCONNU a déjà été signalé pour cet agent, ne plus s'arrêter pour lui.
# Sans journal lisible, seuls les fichiers modifiés servent de signal d'activité.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
J=${1:-}
inconnu=non; [ "${2:-}" != --format-connu ] || inconnu=oui
SILENCE=${SURVEILLANCE_SILENCE:-15} # min : une commande Bash dure jusqu'à 10 min sans rien écrire au journal
REPET=6                             # appels identiques de suite : 4 au plus sur 2268 journaux de construction réels
PAS=${SURVEILLANCE_PAS:-30}         # s entre deux contrôles des données ; un relevé tous les 10 pas (tests : pas plus court)

l=$(limite_go)
debut=$(date +%s)
RS=$(pwd -P)

# Fichiers modifiés depuis $1 min, hors .git et hors suivi (écrit par ce script même : ce n'est pas l'agent)
# Un seul parcours de la racine : le code, .kabiri/ et les dossiers de construction y sont comptés une fois.
modifies() { find . -path '*/.git' -prune -o -path "./$F/suivis" -prune -o -type f -mmin "-$1" -print 2>/dev/null; }

# signaler <ligne> [alerte] : la ligne pour l'orchestrateur, puis dans suivis/suivi.json s'il existe (alerte, ou relevé d'activité).
signaler() {
  [ -n "${2:-}" ] || [ "${SURVEILLANCE_RELEVES:-}" = sortie ] && echo "$1"
  [ -f $F/suivis/suivi.json ] || return 0
  if [ -n "${2:-}" ]; then a=(message alerte "surveillance : $1"); else a=(activité "$1"); fi
  SUIVI_SOURCE=surveillance bash "$D/suivi.sh" "${a[@]}" >/dev/null 2>&1
  return 0
}

# Appels d'outils de l'agent, un par ligne (nom, puis les 300 premiers caractères de l'entrée), sans leur
# identifiant. Lit le journal sans jamais l'afficher. Ne dépend pas des champs qui suivent l'entrée.
appels() {
  grep -v '^{"type":"api-request' "$J" 2>/dev/null | grep '"role":"assistant"' |
    grep -o '"type":"tool_use","id":"[^"]*","name":"[^"]*","input":.\{0,300\}' | sed 's/^.*"name":"\([^"]*\)","input":/\1 /'
}

# Une commande limitée (timeout -k) en cours dans ce projet : elle finira forcément. Les commandes
# d'autres projets ou d'autres sessions ne comptent pas. Celle qui attend son tour entre les deux copies (marque
# .tests.attente, processus vivant) finira par partir : elle compte aussi.
en_cours() {
  p=$(cat "$F/.tests.attente" 2>/dev/null)
  [ -z "$p" ] || ! kill -0 "$p" 2>/dev/null || return 0
  for p in $(pgrep -f '^g?timeout -k' 2>/dev/null); do
    c=$(readlink "/proc/$p/cwd" 2>/dev/null || lsof -a -p "$p" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p')
    case "$c/" in "$RS"/*) return 0 ;; esac
  done
  return 1
}

# modifie_le <fichier> : date de sa dernière écriture, en secondes (GNU, sinon BSD).
modifie_le() { stat -Lc %Y "$1" 2>/dev/null || stat -Lf %m "$1"; }

# fin_agent : l'empreinte de la ligne qui termine l'agent, ou rien s'il travaille ou si le signe est douteux.
# « finished » (note que Claude Code tient à côté du journal) ne suffit pas : il est vrai aussi quand l'agent a fini
# son tour et attend sa propre commande de fond. Son dernier message est alors un texte ; à la fin, c'est un appel
# d'outil (SubagentHandback, ou n'importe lequel si ses tours sont épuisés) ou une erreur d'API. Un journal qui
# grandit après la note : agent reparti. Un agent arrêté (TaskStop) n'a pas « finished » : son journal finit par
# une ligne d'interruption.
fin_agent() {
  [ -f "$J" ] || return 0
  ligne=$(tail -n 1 "$J" | grep '"type":"user"' | grep '"text":"\[Request interrupted by user')
  if [ -z "$ligne" ]; then
    vrai=$(readlink "$J" || echo "$J") # output_file est un lien
    note=${vrai%.jsonl}.meta.json
    grep -q '"finished": *true' "$note" 2>/dev/null && [ $(($(modifie_le "$J") - $(modifie_le "$note"))) -le 5 ] || return 0
    ligne=$(grep -v '^{"type":"api-request' "$J" | grep '"type":"assistant"' | tail -n 1 |
      grep '"type":"tool_use","id":"\|"isApiErrorMessage":true')
  fi
  [ -z "$ligne" ] || printf '%s\n' "$ligne" | cksum
}

avant=0
tours=0
ancienne=$(fin_agent) # agent repris : la fin d'avant ne compte pas
vue=
while :; do
  sleep "$PAS"

  m=$(donnees_mo)
  [ "$m" -lt $((l * 1024)) ] || { signaler "DONNÉES DE TEST: $m Mo (limite $l Go)" alerte; exit; }

  # Deux contrôles de suite : l'orchestrateur, prévenu de la fin, a le temps d'arrêter lui-même la surveillance.
  finie=$(fin_agent)
  [ "$finie" != "$ancienne" ] || finie=
  [ -z "$finie" ] || [ "$finie" != "$vue" ] || exit 0
  vue=$finie

  tours=$((tours + 1))
  [ $((tours % 10)) -eq 0 ] || continue

  encours=non
  en_cours && encours=oui

  if [ -f "$J" ]; then
    muet=$((($(date +%s) - $(modifie_le "$J")) / 60))
  else
    muet=$((($(date +%s) - debut) / 60)) # pas encore de journal : silence compté depuis le lancement
  fi
  if [ "$muet" -ge "$SILENCE" ] && [ "$encours" = non ] && [ -z "$(modifies "$SILENCE" | head -1)" ]; then
    signaler "SANS ACTIVITÉ depuis $muet min : journal muet, aucun fichier modifié, aucune commande en cours" alerte
    exit
  fi

  liste=$(appels)
  fin=$(printf '%s\n' "$liste" | tail -n "$REPET")
  if [ "$(printf '%s\n' "$fin" | grep -c .)" -ge "$REPET" ] && [ "$(printf '%s\n' "$fin" | sort -u | wc -l)" -eq 1 ]; then
    signaler "TOURNE EN ROND : $REPET fois de suite : $(printf '%s\n' "$fin" | tail -1 | cut -c1-100)" alerte
    exit
  fi

  total=$(printf '%s\n' "$liste" | grep -c .)
  dernier=$(printf '%s\n' "$liste" | tail -1 | cut -d' ' -f1)
  format="" arret=non
  if [ "$total" = 0 ] && grep -q '"type":"tool_use"' "$J" 2>/dev/null; then
    format=" ; FORMAT DU JOURNAL INCONNU : appels illisibles, TOURNE EN ROND ne peut plus être détecté"
    [ "$inconnu" = oui ] || arret=oui
  fi
  signaler "ACTIF : +$((total > avant ? total - avant : 0)) appels d'outils (dernier : ${dernier:-aucun}), journal muet depuis $muet min, $(modifies 5 | wc -l | tr -d ' ') fichiers modifiés en 5 min, commande limitée en cours : $encours$format"
  if [ $arret = oui ]; then
    [ "${SURVEILLANCE_RELEVES:-}" = sortie ] || echo "${format# ; }"
    exit
  fi
  avant=$total
done
