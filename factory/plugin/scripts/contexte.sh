#!/usr/bin/env bash
# Contexte d'une tâche ou de REQ, en une seule sortie : ce qu'un agent irait chercher à coups de Grep et de
# lectures ciblées dans project/factory/ et CARTE.md, tiré des identifiants que la factory écrit elle-même
# (T-, REQ-, DEC-, V-, C-, tokens, maquettes). Exact, sans LLM, jamais périmé.
# Usage : contexte.sh T-nnn          la tâche (bloc de plan.md), Produit: et commandes, ses REQ, les DEC citées,
#                                    les vues et composants de sa ligne Design:, les règles d'usage du design
#                                    system, les tokens cités, les maquettes citées, les lignes de CARTE.md
#                                    qui la concernent (ses REQ, ses Fichiers: ou leur dossier)
#         contexte.sh REQ-nnn […]    ces REQ, les DEC citées, les vues de design.md dont la ligne REQ: les cite,
#                                    les composants de ces vues, règles d'usage, tokens, maquettes, CARTE.md ;
#                                    un composant qui ne cite aucune de ces REQ n'est donné qu'en résumé
#                                    (titre et 3 premières lignes)
#         contexte.sh --bref REQ-nnn […]  pour planifier : les REQ, les DEC citées, l'en-tête des vues qui les
#                                    citent (But/REQ, Composants, Maquette), le titre de leurs composants, CARTE.md
# Une section de plus de 80 lignes ou 12 000 caractères ne garde que son début et les passages qui citent les REQ
# visées (avec la ligne d'introduction qui les précède et la suite du passage) ; chaque coupure donne le numéro
# de ligne où reprendre la lecture. Maquettes : seules celles qui existent, et la dernière version de chaque vue.
# Mode tâche : au-delà de 29 000 caractères en tout (Bash en affiche 30 000 ; plus long, l'agent doit relire un fichier),
# les lignes de la carte sont coupées à 400 caractères, puis les vues ne gardent que les passages qui citent les REQ,
# puis les composants de même (ou leur résumé s'ils n'en citent aucune). La tâche, les commandes et les REQ ne sont
# jamais réduites : elles seules peuvent dépasser le budget.
# Mode REQ : au-delà de 25 000 caractères en tout, les vues, puis les composants qui citent les REQ, ne gardent que
# les lignes qui les citent (coupées à 600 caractères), et les lignes de la carte sont coupées à 400 (« réduit au
# budget » sur la ligne FIN:). Le texte des REQ n'est jamais réduit.
# N'écrit rien. Codes : 0 · 2 erreur d'usage.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
set -f
MAX=80 MAXC=12000 # au-delà de 80 lignes ou de 12 000 caractères, une section est réduite
MAXT=${CONTEXTE_MAXT:-} # budget de toute la sortie, en caractères : 29 000 pour une tâche, 25 000 pour des REQ
BREF=0; [ "${1:-}" = --bref ] && { BREF=1; shift; }
SMODE= # mode de section() : vide (règle ci-dessus), resume, titre, entete, cites
DES=$F/design.md DS=$F/design-system.md DEC=$F/decisions.md
[ -n "${1:-}" ] || erreur "usage : contexte.sh [--bref] T-nnn | REQ-nnn [REQ-nnn…]"
SORTIE=

# emettre <texte> : ajoute à la sortie (gardée pour y relever les DEC, composants, tokens et maquettes cités).
emettre() { SORTIE="$SORTIE$1
"; printf '%s\n' "$1"; }
uniques() { grep -oE -- "$1" | awk '!v[$0]++'; }
# ids <préfixe> : identifiants <préfixe>-nnn de l'entrée, pas ceux d'un mot plus long (C-177 n'est pas pris dans AC-177-1).
ids() { grep -oE -- "(^|[^A-Za-z0-9])$1-[0-9]+" | sed "s/^.*\($1-\)/\1/" | awk '!v[$0]++'; }

# section <fichier> <id> : la section « ### <id> … » (ou « ## <id> »), jusqu'au titre de même niveau ou plus haut.
# Longue : début et passages qui citent $RQ. Vide si absente. $SMODE : resume (titre et 3 premières lignes, si
# la section ne cite aucune REQ visée), titre (titre seul), entete (titre et lignes But:/REQ:, Composants:,
# Maquette:), cites (passages qui citent les REQ, sans le début, dès 3 000 caractères, lignes coupées à 600
# caractères), resume-cites (resume, mais cites pour une section qui cite une REQ visée).
section() {
  [ -f "$1" ] || return 0
  awk -v t="$2" -v rq="$RQ" -v max=$MAX -v maxc=$MAXC -v fic="$1" -v mode="$SMODE" '
    function niv(l) { return match(l, /^#+ /) ? RLENGTH - 1 : 0 }
    function court(l) { return length(l) > 300 ? substr(l, 1, 300) " …" : l }
    !e && (index($0, "### " t " ") == 1 || $0 == "### " t || index($0, "## " t " ") == 1 || $0 == "## " t) { e = 1; nv = niv($0); a = NR; n = 0 }
    e && NR > a && niv($0) && niv($0) <= nv { exit }
    e { L[++n] = $0; nc += length($0) }
    END {
      if (!e) exit
      b = a + n - 1
      cite = "(" rq ")([^0-9]|$)"; rqs = rq; gsub(/\|/, ", ", rqs)
      cites = 0; if (rq != "") for (i = 2; i <= n; i++) if (L[i] ~ cite) cites++
      if (mode == "resume-cites") mode = cites ? "cites" : "resume"
      if (mode == "titre") { x = L[1]; sub(/^#+ /, "", x); print "=== " fic " · " x " · l. " a "-" b " (titre seul)"; exit }
      if (mode == "entete" || (mode == "resume" && !cites)) {
        print "=== " fic " · " t " · l. " a "-" b " (" (mode == "entete" ? "en-tête seulement" : "résumé : ne cite pas " rqs) " ; le reste se lit aux lignes indiquées)"
        print L[1]; k = 0
        for (i = 2; i <= n; i++) {
          if (mode == "entete" && (L[i] ~ /^(But|Composants|Maquettes?)[ \t]*:/ || (i <= 5 && index(L[i], "REQ:")))) print court(L[i])
          else if (mode == "resume" && L[i] != "" && k < 3) { print court(L[i]); k++ }
        }
        if (n > 1) print "… (suite : l. " a + 1 "-" b ")"
        exit
      }
      if (mode == "cites") maxc = 3000
      if (n <= max && nc <= maxc) { print "=== " fic " · " t " · l. " a "-" b; for (i = 1; i <= n; i++) print L[i]; exit }
      for (i = 1; i <= (mode == "cites" ? 1 : 4) && i <= n; i++) G[i] = 1
      if (mode == "cites" && n >= 2 && L[2] ~ /^But/) G[2] = 1
      m = 0
      if (rq != "") for (i = 5; i <= n; i++) if (L[i] ~ cite) {
        G[i] = 1; m++
        for (j = i - 1; j > 4; j--) if (L[j] != "") { if (L[j] ~ /:[ \t]*$/ && length(L[j]) < 160) G[j] = 1; break }
        # ligne qui annonce une liste (« … : », ou paragraphe suivi de puces) : toute la liste ;
        # sinon 5 lignes au plus, sans autre REQ
        # (cites : 2 lignes au plus)
        if (L[i] ~ /:[ \t]*$/ || (L[i] !~ /^[ \t]*[-*] / && L[i + 1] ~ /^[ \t]*[-*] /)) { for (j = i + 1; j <= n && j <= i + (mode == "cites" ? 2 : 40) && L[j] != "" && niv(L[j]) == 0; j++) G[j] = 1 }
        else for (j = i + 1; j <= n && j <= i + (mode == "cites" ? 2 : 5) && L[j] != "" && L[j] !~ /REQ-[0-9]/ && niv(L[j]) == 0; j++) G[j] = 1
      }
      if (!m && mode != "cites") { c = 0; for (i = 1; i <= n && (i <= 4 || (i <= max && c + length(L[i]) <= maxc * 0.6)); i++) { G[i] = 1; c += length(L[i]) } }
      print "=== " fic " · " t " · l. " a "-" b " (" n " lignes : " (m ? "début et passages qui citent " rqs : "début seulement") " ; le reste se lit aux lignes indiquées)"
      p = 0
      for (i = 1; i <= n; i++) if (G[i]) {
        if (p && i > p + 1) print "… (l. " a + i - 1 ")"
        print (mode == "cites" && length(L[i]) > 600 ? substr(L[i], 1, 600) " … (ligne coupée : l. " a + i - 1 ")" : L[i]); p = i }
      if (p < n) print "… (suite : l. " a + p "-" b ")"
    }' "$1"
}

# bloc <fichier> <id> [<autre fichier>] : émet la section, ou ABSENT.
bloc() {
  s=$(section "$1" "$2"); [ -z "$s" ] && [ -n "${3:-}" ] && s=$(section "$3" "$2")
  if [ -n "$s" ]; then emettre "$s"; else emettre "ABSENT: $2 (${1##*/}${3:+ ou ${3##*/}})"; fi
}

# Lignes de CARTE.md qui citent les REQ visées, ou dont le chemin est l'un de $FICHIERS ou leur dossier.
carte() {
  C=$S/CARTE.md
  [ -n "$S" ] && [ -f "$C" ] || { emettre "=== CARTE.md : absente"; return; }
  l=$(awk -v rq="$RQ" -v fs="$FICHIERS" -v coupe="${CARTE_COUPE:-0}" '
    BEGIN { nf = split(fs, P, " ") }
    function couvre(c,   i, d) {
      sub(/^\.\//, "", c); d = c; sub(/\/$/, "", d)
      for (i = 1; i <= nf; i++) if (P[i] == d || index(P[i], d "/") == 1) return 1
      return 0
    }
    { c = $0; if (c !~ /^- /) next; c = substr(c, 3); sub(/ — .*/, "", c); gsub(/`/, "", c)
      if ((rq != "" && $0 ~ ("(" rq ")([^0-9]|$)")) || (c != "" && couvre(c))) print NR ": " (coupe && length($0) > coupe ? substr($0, 1, coupe) " …" : $0) }' "$C")
  emettre "=== CARTE.md · lignes qui concernent $CIBLE ($(wc -l <"$C" | tr -d ' ') lignes en tout : $C)"
  [ -n "$l" ] && emettre "$l" || emettre "(aucune ligne : la tâche crée la fonctionnalité, ajoute-la)"
}

# Règles d'usage, tokens cités et maquettes citées, d'après ce qui a déjà été émis.
design_commun() {
  [ -f "$DS" ] && bloc "$DS" "Règles d'usage"
  sys=$DS; [ -f "$sys" ] || sys=$DES
  tk=$(printf '%s' "$SORTIE" | uniques '--[a-z][a-z0-9-]*[a-z0-9]' | paste -sd' ' -)
  if [ -n "$tk" ] && [ -f "$sys" ]; then
    r=$(awk -v tk=" $tk " '/^\|[ \t]*Token[ \t]*\|/ { ok = 1; next } !/^\|/ { ok = 0 } ok { c = $0; sub(/^\|[ \t]*/, "", c); sub(/[ \t]*\|.*/, "", c); gsub(/`/, "", c)
          if (c != "" && index(tk, " " c " ")) print NR ": " $0 }' "$sys")
    [ -n "$r" ] && { emettre "=== ${sys##*/} · tokens cités"; emettre "$r"; }
  fi
  # Existantes seulement : celles des vues visées ($VUES), dans leur plus haute version citée (V-006-v6*, pas
  # V-006-v5*), et les pages du design system propres aux REQ visées (design-system-REQ-171-172.png).
  mq=$(printf '%s' "$SORTIE" | uniques 'maquettes/[A-Za-z0-9._-]+\.png' | while read -r m; do [ -f "$F/$m" ] && echo "$m"; done |
    awk -v vues=" $VUES " -v rq="$RQ" '
         BEGIN { nr = split(rq, R, "|"); for (i = 1; i <= nr; i++) { sub(/^REQ-0*/, "", R[i]) } }
         function req(f,   i, j, x, n, A) { if (f !~ /^design-system-REQ-/) return 0; x = substr(f, 19); sub(/\.png$/, "", x)
           n = split(x, A, "-"); for (i = 1; i <= n; i++) for (j = 1; j <= nr; j++) if (A[i] ~ /^[0-9]+$/ && A[i] + 0 == R[j] + 0) return 1; return 0 }
         { f = $0; sub(/^maquettes\//, "", f); v = ""; k = 1
           if (match(f, /^V-[0-9]+/)) { v = substr(f, 1, RLENGTH); r = substr(f, RLENGTH + 1); if (match(r, /^-v[0-9]+/)) k = substr(r, 3, RLENGTH - 2) + 0 }
           else if (!req(f)) next
           if (v != "" && !index(vues, " " v " ")) next
           M[++n] = $0; W[n] = v; K[n] = k; if (v != "" && k > H[v]) H[v] = k }
         END { for (i = 1; i <= n; i++) if (W[i] == "" || K[i] == H[W[i]]) print M[i] }')
  if [ -n "$mq" ]; then
    emettre "=== Maquettes citées, dernière version de chaque vue (à lire avec Read)"
    for m in $mq; do emettre "$F/$m"; done
  fi
}

decs() { for d in $(printf '%s' "$SORTIE" | ids DEC); do bloc "$DEC" "$d"; done; }

# Mode REQ : toute la sortie, vues en $VMODE et composants en $CMODE (appelé dans un sous-shell, une fois par passe).
contexte_req() {
  SORTIE=
  for r in $reqs; do bloc "$SPEC" "$r"; done
  decs
  if [ -f "$DES" ]; then
    # vues dont la ligne REQ: (5 premières lignes) cite une REQ visée, intervalles compris (« REQ-011 à REQ-021 »)
    vues=$(awk -v rq="$RQ" '
      BEGIN { nr = split(rq, R, "|"); for (i = 1; i <= nr; i++) R[i] = substr(R[i], 5) + 0 }
      function vise(l,   x, a, b, i) {
        while (match(l, /REQ-[0-9]+( à REQ-[0-9]+)?/)) {
          x = substr(l, RSTART, RLENGTH); l = substr(l, RSTART + RLENGTH)
          a = substr(x, 5) + 0; b = a; if (index(x, " à ")) b = substr(x, index(x, " à ") + length(" à REQ-")) + 0
          for (i = 1; i <= nr; i++) if (R[i] >= a && R[i] <= b) return 1
        }
        return 0 }
      /^### V-[0-9]+/ { v = $2; k = 0; next } /^#/ { v = "" }
      v && ++k <= 5 && /REQ:/ && vise(substr($0, index($0, "REQ:"))) { print v; v = "" }' "$DES")
    VUES=$(echo $vues)
    SMODE=$VMODE; for v in $VUES; do bloc "$DES" "$v"; done
    SMODE=$CMODE; for c in $(printf '%s' "$SORTIE" | ids C); do bloc "$DS" "$c" "$DES"; done
    SMODE=; [ $BREF = 1 ] || design_commun
  fi
  carte
}

# Mode tâche : toute la sortie, vues en $VMODE et composants en $CMODE (dans un sous-shell, une fois par passe).
contexte_tache() {
  SORTIE=
  emettre "=== plan.md · $T"; emettre "$b"
  emettre "=== plan.md · produit et commandes"; emettre "Produit: $S"
  emettre "$(awk '/^## /{e = ($0 ~ /^## Commandes/)} e' "$PLAN")"
  for r in $reqs; do bloc "$SPEC" "$r"; done
  decs
  ds=$(champ_tache "$T" Design)
  if [ -n "$ds" ]; then
    VUES=$(echo "$ds" | ids V | paste -sd' ' -)
    SMODE=$VMODE; for v in $VUES; do bloc "$DES" "$v"; done
    SMODE=$CMODE; for c in $(echo "$ds" | ids C); do bloc "$DS" "$c" "$DES"; done
    SMODE=
    case "$ds" in *"esign system"*) [ -f "$DS" ] && {
      emettre "=== design-system.md · sommaire (tâche du design system : lis les sections qu'elle réalise)"
      emettre "$(grep -n '^##' "$DS")"; } ;; esac
    design_commun
  fi
  carte
}

# passes <fonction> <vues:composants:coupe de la carte>… : de plus en plus bref, jusqu'à tenir dans le budget
# (la dernière passe est gardée telle quelle). « - » : sections entières.
passes() {
  fn=$1 reduit=; shift
  for p in "$@"; do
    IFS=: read -r VMODE CMODE CARTE_COUPE <<<"$p"
    [ "$VMODE" = - ] && VMODE=; [ "$CMODE" = - ] && CMODE=
    out=$($fn)
    [ ${#out} -le "$MAXT" ] && break
    reduit=" · réduit au budget ($MAXT caractères)"
  done
  printf '%s\n' "$out"
  echo "FIN: $(printf '%s\n' "$out" | wc -l | tr -d ' ') lignes$reduit · ne relis pas ces sections dans leurs fichiers"
}

case "$1" in
  T-[0-9]*)
    exiger_produit; T=$1; CIBLE=$T
    b=$(bloc_tache "$T"); [ -n "$b" ] || erreur "tâche $T absente de $PLAN"
    reqs=$(champ_tache "$T" REQ | ids REQ)
    RQ=$(printf '%s\n' $reqs | paste -sd'|' -)
    FICHIERS=$(champ_tache "$T" Fichiers | tr ',;' '  ' | tr -s ' ' | sed 's/`//g')
    MAXT=${MAXT:-29000}
    passes contexte_tache -:-:0 -:-:400 cites:-:400 cites:resume-cites:400 ;;
  REQ-[0-9]*)
    S=$(produit); reqs=$(printf '%s\n' "$@" | ids REQ); CIBLE=$(echo $reqs | sed 's/ /, /g')
    RQ=$(printf '%s\n' $reqs | paste -sd'|' -); FICHIERS=
    MAXT=${MAXT:-25000}
    # --bref : une seule passe
    if [ $BREF = 1 ]; then passes contexte_req entete:titre:400
    else passes contexte_req -:resume:0 cites:resume:400 cites:resume-cites:400; fi ;;
  *) erreur "usage : contexte.sh [--bref] T-nnn | REQ-nnn [REQ-nnn…]" ;;
esac
