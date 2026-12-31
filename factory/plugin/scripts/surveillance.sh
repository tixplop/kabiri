#!/usr/bin/env bash
# Surveille un agent de la factory. Chaque ligne écrite réveille l'orchestrateur (outil Monitor) : il n'en
# reçoit que les alertes, dès qu'il y a un problème, puis le script s'arrête. Le relevé ACTIF, toutes les 5 min,
# ne va que dans suivis/suivi.json (page de suivi) : réveiller l'orchestrateur pour lui coûterait un tour
# sur tout son contexte. SURVEILLANCE_RELEVES=sortie l'écrit aussi sur la sortie (tests).
# Usage, depuis la racine du projet : surveillance.sh [output_file de l'agent]
# Sans journal lisible, seuls les fichiers modifiés servent de signal d'activité.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
J=${1:-}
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

avant=0
tours=0
inconnu=non
while :; do
  sleep "$PAS"

  m=$(donnees_mo)
  [ "$m" -lt $((l * 1024)) ] || { signaler "DONNÉES DE TEST: $m Mo (limite $l Go)" alerte; exit; }

  tours=$((tours + 1))
  [ $((tours % 10)) -eq 0 ] || continue

  encours=non
  en_cours && encours=oui

  if [ -f "$J" ]; then
    muet=$((($(date +%s) - $(stat -Lc %Y "$J" 2>/dev/null || stat -Lf %m "$J")) / 60))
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
  format=""
  if [ "$total" = 0 ] && grep -q '"type":"tool_use"' "$J" 2>/dev/null; then
    format=" ; FORMAT DU JOURNAL INCONNU : appels illisibles, TOURNE EN ROND ne peut plus être détecté"
    [ "$inconnu" = oui ] || [ "${SURVEILLANCE_RELEVES:-}" = sortie ] || echo "FORMAT DU JOURNAL INCONNU : appels illisibles, TOURNE EN ROND ne peut plus être détecté"
    inconnu=oui
  fi
  signaler "ACTIF : +$((total > avant ? total - avant : 0)) appels d'outils (dernier : ${dernier:-aucun}), journal muet depuis $muet min, $(modifies 5 | wc -l | tr -d ' ') fichiers modifiés en 5 min, commande limitée en cours : $encours$format"
  avant=$total
done
