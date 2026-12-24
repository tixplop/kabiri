# shellcheck shell=bash
# Reprise de l'historique : à la première commande d'un projet sans suivis/historique.js, retrouve ses commandes passées
# dans les transcriptions de Claude Code encore sur ce poste (30 jours par défaut) et écrit l'historique. Une seule fois :
# le fichier existe ensuite, même vide. À sourcer par suivi.sh (AWK, EXTRAIRE, COMMUN, ligne_archive, chemins).
# Une commande passée = /factory:<commande> tapée par l'humain, le skill lancé par l'agent, ou « suivi.sh début » dans une
# session déjà ouverte. Ses étapes, phases, versions et sa fin sont lues dans les appels à suivi.sh de la session ; ses
# tâches, dans les commits du produit. Chacune devient un petit suivi que range le même code qu'une commande normale.

# Ligne par ligne, « chemin:transcription » : les appels API sur la sortie, les événements dans EVF
# (date, rang, session, type, valeurs).
EVENEMENTS='
function chaine(s,   j, k, r, n) { # s commence après le guillemet ouvrant : le texte jusqu au guillemet fermant, encore échappé
  r = s; n = 0
  while ((j = index(r, "\"")) > 0) { for (k = j - 1; k > 0 && substr(r, k, 1) == "\\"; k--); if ((j - 1 - k) % 2 == 0) return substr(s, 1, n + j - 1); n += j; r = substr(r, j + 1) }
  return s
}
function propre(s,   j, c, d, o) { # garde \" \\ et \uXXXX ; retours à la ligne et tabulations en espaces
  o = ""
  for (j = 1; j <= length(s); j++) { c = substr(s, j, 1); if (c != "\\") { o = o c; continue }
    d = substr(s, ++j, 1); if (d ~ /[nrtbf]/) { if (o !~ / $/) o = o " " } else o = o (d == "/" ? "" : "\\") d }
  sub(/^ +/, "", o); sub(/ +$/, "", o); return o
}
function ev(type, a, b) { printf "%s\t%d\t%s\t%s\t%s\t%s\n", ts, ++rang, sid, type, a, b > EVF }
function commande_bash(c,   r, m, w, v) {
  if (match(c, /simple-factory\/factory\/[0-9.]+\//)) { v = substr(c, RSTART + 23, RLENGTH - 24); ev("version", v) }
  r = c
  while (match(r, /suivi\.sh[\\"]* +(début|debut|fin|étape|etape|tâche|tache) +[^ ;&|\\"]+( +[^ ;&|\\"]+)?/)) {
    m = substr(r, RSTART, RLENGTH); r = substr(r, RSTART + RLENGTH); sub(/^suivi\.sh[\\"]* +/, "", m); split(m, w, / +/)
    if (w[1] ~ /^d/) ev("debut", w[2])
    else if (w[1] == "fin") { if (w[2] ~ /^(terminé|échec|arrêté)$/) ev("fin", w[2]) }
    else if (w[1] ~ /tape$/) { if (w[2] ~ /^[a-z]+$/ && w[3] ~ /^(en-cours|fait|ignorée|bloquée|échec)$/) ev("etape", w[2], w[3]) }
    else if (w[2] ~ /^T-[0-9]+$/ && w[3] ~ /^(développement|contrôles|relecture|correction)$/) ev("phase", w[2], w[3])
  }
  r = c; while (match(r, /T-[0-9]+/)) { ev("cite", substr(r, RSTART, RLENGTH)); r = substr(r, RSTART + RLENGTH) }
}
{ i = index($0, ".jsonl:"); f = substr($0, length(RACINE) + 1, i - length(RACINE) - 1); $0 = substr($0, i + 7) # RACINE/<projet>/<session>[/subagents/<agent>]
  sub(/^\/*[^\/]*\//, "", f); sid = f; sub(/\/.*/, "", sid); sous = f != sid; ag = "orchestrateur"
  if (sous) { sub(/.*\//, "", f); ag = (sid "/" f) in ROLE ? ROLE[sid "/" f] : "sous-agent" }
  ag = ag "\t" sid }
!sous && index($0, "\"timestamp\":\"") {
  r = $0; ts = ""; while ((i = index(r, "\"timestamp\":\"")) > 0) { r = substr(r, i + 13); ts = substr(r, 1, 19) "Z" }
  if ((i = index($0, "\"role\":\"user\",\"content\":\"<command-")) > 0) {
    c = chaine(substr($0, i + 25))
    if (match(c, /<command-name>\/?factory:[a-z]+<\/command-name>/)) {
      n = substr(c, RSTART, RLENGTH); gsub(/<[^>]*>|\/|factory:/, "", n); a = ""
      if ((i = index(c, "<command-args>")) > 0) { a = substr(c, i + 14); sub(/<\/command-args>.*/, "", a) }
      ev("commande", n, propre(a)) }
  }
  r = $0
  while ((i = index(r, "\"type\":\"tool_use\"")) > 0) {
    r = substr(r, i + 17); j = index(r, "\"type\":\"tool_use\""); u = j ? substr(r, 1, j - 1) : r
    if (index(u, "\"name\":\"Bash\"") && (i = index(u, "\"command\":\"")) > 0) commande_bash(chaine(substr(u, i + 11)))
    else if (index(u, "\"name\":\"Skill\"") && (i = index(u, "\"skill\":\"factory:")) > 0) {
      n = chaine(substr(u, i + 17)); a = (i = index(u, "\"args\":\"")) > 0 ? propre(chaine(substr(u, i + 8))) : ""; ev("commande", n, a) }
  }
}'

# Événements et appels triés par date → pour chaque commande n : DOS/n.json (suivi), n.usage, n.phases, n.commits, n.livree.
PLANIFIER='
function nouvelle(sid, t, cmd, args,   c) { c = ++nc; CS[c] = sid; T0[c] = t; CMD[c] = cmd; ARG[c] = args; T1[c] = 9e12; if (sid in DER) T1[DER[sid]] = t; DER[sid] = c }
function borne(t,   a, b, m) { a = 1; b = nu + 1; while (a < b) { m = int((a + b) / 2); if (UT[m] < t) a = m + 1; else b = m }; return a }
function rang_version(v,   p) { split(substr(v, 2), p, "."); return p[1] * 1e10 + p[2] * 1e5 + p[3] }
BEGIN { FS = "\t" }
FILENAME == META {
  if ($1 == "tag") { if ($3 ~ /^v[0-9]+\.[0-9]+\.[0-9]+$/) { TT[++ntag] = epoque($2); TN[ntag] = $3 } }
  else if ($1 == "commit") { if (match($4, /^[a-z]+\(T-[0-9]+\): /)) { x = substr($4, 1, RLENGTH); sub(/^[a-z]+\(/, "", x); sub(/\).*/, "", x)
    if (!(x in CT)) { TID[++ntid] = x; CT[x] = epoque($3); CH[x] = $2; CI[x] = substr($4, RLENGTH + 1) } } } # git log : le plus récent d abord
  else if ($1 == "Corrections") CORR[$2] = $3; else if ($1 == "Relances") REL[$2] = $3
  else if ($1 == "suivi" && $4 != "") { AC[++na] = $2; AS[na] = $3; AF[na] = epoque($4) }
  next
}
FILENAME == EVF {
  t = epoque($1); sid = $3; c = (sid in DER) ? DER[sid] : 0
  if ($4 == "commande") {
    if ($5 !~ /^(build|improve|release|review|security|ideate)$/) next
    if (c && CMD[c] == $5 && (ARG[c] == $6 || $6 == "") && t - T0[c] < 600) next # la commande tapée, puis son skill
    nouvelle(sid, t, $5, $6)
  } else if ($4 == "debut") { if (c && CMD[c] != $5 && $5 ~ /^(build|improve|release|review|security|ideate)$/) nouvelle(sid, t, $5, "") ; else if (c) SUIVI[c] = 1 }
  else if (!c) next
  else if ($4 == "version") { if (!((c, $5) in VV)) { VV[c, $5] = 1; VT[c, ++NV[c]] = t; VN[c, NV[c]] = $5 } }
  else if ($4 == "cite") CITE[c, $5] = 1
  else { SUIVI[c] = 1
    if ($4 == "fin") { FIN[c] = t + 1; FS_[c] = $5 }
    else if ($4 == "etape") { k = ++NE[c]; EI[c, k] = $5; ES[c, k] = $6; ET[c, k] = t }
    else if ($4 == "phase") { k = ++NP[c]; PI_[c, k] = $5; PP[c, k] = $6; PT[c, k] = t } }
  next
}
{ sid = $11; UT[++nu] = epoque($1); US[nu] = sid; sub(/\t[^\t]*$/, ""); U[nu] = $0 }
END {
  # ordre chronologique
  for (c = 1; c <= nc; c++) { for (i = c; i > 1 && T0[O[i - 1]] > T0[c]; i--) O[i] = O[i - 1]; O[i] = c }
  premier = nc ? T0[O[1]] : 0
  for (q = 1; q <= nc; q++) {
    c = O[q]; der = 0
    for (i = borne(T0[c]); i <= nu && UT[i] < T1[c] && (!(c in FIN) || UT[i] <= FIN[c]); i++) if (US[i] == CS[c]) der = UT[i]
    if (!der) continue
    if (c in FIN) st = FS_[c]
    else {
      if (CS[c] == COURANTE && DER[CS[c]] == c || MAINTENANT - der < 900) continue # celle qui démarre, ou une autre encore active
      split(VN[c, 1], p, "."); FIN[c] = der + 1
      st = !(c in SUIVI) && (NV[c] ? p[1] == 0 && p[2] < 19 : CMD[c] == "release") ? "terminé" : "arrêté" # avant la 0.19 : pas de suivi
    }
    for (i = 1; i <= na; i++) if (AC[i] == CMD[c] && T0[c] <= AF[i] && AF[i] - FIN[c] < 900 && FIN[c] - AF[i] < 900) { FIN[c] = AF[i]; st = AS[i]; AC[i] = "" }
    f = FIN[c]; B = DOS "/" (++n)
    seul = 1; for (i = borne(T0[c]); i <= nu && UT[i] <= f; i++) if (US[i] == CS[c]) print U[i] > (B ".usage"); else seul = 0
    # étapes, comme suivi.sh les aurait tenues
    ne = 0; split("", ID); split("", ED); split("", EF)
    for (k = 1; k <= NE[c]; k++) { if (ET[c, k] > f) continue
      x = EI[c, k]; if (!(x in ID)) { ID[x] = ++ne; EN[ne] = x; ED[ne] = "" }
      i = ID[x]; if (ED[i] == "") ED[i] = ET[c, k]
      if (ES[c, k] == "en-cours") EF[i] = ""; else if (ES[c, k] != "ignorée") EF[i] = ET[c, k]; else if (EF[i] == "") ED[i] = "" }
    J = B ".json"; l = ""
    for (k = 1; k <= NV[c]; k++) if (VT[c, k] <= f) l = l (l != "" ? ", " : "") "\"" VN[c, k] "\""
    print "{\n  \"commande\": \"" CMD[c] "\",\n  \"arguments\": \"" ARG[c] "\",\n  \"factory\": [" l "],\n  \"statut\": \"" st "\",\n  \"debut\": \"" iso(T0[c]) "\",\n  \"mise_a_jour\": \"" iso(f) "\",\n  \"fin\": \"" iso(f) "\",\n  \"etapes\": [" > J
    boucle = ""
    for (i = 1; i <= ne; i++) { if (ED[i] == "") continue
      x = EF[i]; if (x == "") { x = f; for (k = 1; k <= ne; k++) if (ED[k] != "" && ED[k] > ED[i] && ED[k] < x) x = ED[k] }
      if (EN[i] == "boucle") boucle = ED[i]
      print "    {\"id\": \"" EN[i] "\", \"titre\": \"\", \"statut\": \"fait\", \"debut\": \"" iso(ED[i]) "\", \"fin\": \"" iso(x) "\"}" > J }
    print "  ],\n  \"taches\": [" > J
    # tâches : commits de la fenêtre ; si une autre session tournait en même temps, seulement celles que celle-ci cite
    nt = 0; for (k = 1; k <= ntid; k++) { x = TID[k]; if (CT[x] < T0[c] || CT[x] > f + 60 || !(seul || (c, x) in CITE)) continue
      for (i = ++nt; i > 1 && CT[TO[i - 1]] > CT[x]; i--) TO[i] = TO[i - 1]; TO[i] = x }
    prec = 0
    for (i = 1; i <= nt; i++) { x = TO[i]; a = 0
      for (k = 1; k <= NP[c]; k++) if (PI_[c, k] == x && PT[c, k] < CT[x]) { if (!a) { a = PT[c, k]; if (a < prec) a = prec } 
        print iso(PT[c, k] < a ? a : PT[c, k]) "\t" x "\t" PP[c, k] > (B ".phases") }
      if (!a) a = prec ? prec : boucle != "" && boucle < CT[x] ? boucle : T0[c]
      print "    {\"id\": \"" x "\", \"titre\": \"" esc(CI[x]) "\", \"statut\": \"fait\", \"corrections\": " CORR[x] + 0 ", \"relances\": " REL[x] + 0 ", \"debut\": \"" iso(a) "\", \"fin\": \"" iso(CT[x]) "\"}" > J
      print CH[x] " " x > (B ".commits"); prec = CT[x] }
    print "  ]\n}" > J
    if (CMD[c] ~ /^(build|release)$/ && st == "terminé") { v = ""
      for (k = 1; k <= ntag; k++) if (TT[k] >= premier && TT[k] <= f && (v == "" || rang_version(TN[k]) > rang_version(v))) v = TN[k]
      if (v != "" && !(v in VU)) { VU[v] = 1; print v > (B ".livree") } }
    close(J); close(B ".usage"); close(B ".phases"); close(B ".commits"); close(B ".livree")
  }
  print n + 0
}'

importer_historique() {
  local i n=0 dos doss=() d s racine
  dos=$(mktemp -d) || return 0
  S=$(produit); racine=$CC/projects
  # Claude Code range les sessions d'un dossier sous son chemin, tout caractère hors lettres et chiffres remplacé par « - ».
  for d in "$PWD" "$(pwd -P)" "$PWD/${S:-.}"; do
    s=$racine/$(printf '%s' "$d" | LC_ALL=C sed 's/[^A-Za-z0-9]/-/g')
    [ -d "$s" ] || continue
    case " ${doss[*]:-} " in *" $s "*) ;; *) doss+=("$s") ;; esac
  done
  if [ ${#doss[@]} -gt 0 ]; then
    find "${doss[@]}" -path '*/subagents/*.meta.json' -exec grep -H '"agentType"' {} + 2>/dev/null |
      sed -n 's|^.*/\([^/]*\)/subagents/\([^/]*\)\.meta\.json:.*"agentType": *"\([^"]*\)".*|\1/\2	\3|p' | sed 's/	factory:/	/' >"$dos/roles"
    : >"$dos/ev"
    find "${doss[@]}" -name '*.jsonl' -exec grep -HF -e '"usage":{"input_tokens":' -e '"content":"<command-' {} + 2>/dev/null |
      LC_ALL=C awk -v EVF="$dos/ev" -v RACINE="$racine" -v ROLES="$dos/roles" \
        "BEGIN { while ((getline l < ROLES) > 0) { split(l, r9, \"\\t\"); ROLE[r9[1]] = r9[2] } } $EVENEMENTS $EXTRAIRE" >"$dos/us.brut"
    # Un message est écrit plusieurs fois : son dernier état compte.
    awk -F'\t' '{ k = $2 != "" ? $2 : "l" NR; if (!(k in V)) O[++n] = k; V[k] = $0 } END { for (i = 1; i <= n; i++) print V[O[i]] }' "$dos/us.brut" | LC_ALL=C sort >"$dos/us"
    LC_ALL=C sort -t'	' -k1,1 -k2,2n "$dos/ev" >"$dos/ev.tri"
    { if [ -n "$S" ] && [ -d "$S" ]; then
        TZ=UTC git -C "$S" for-each-ref --format='tag%09%(creatordate:format-local:%Y-%m-%dT%H:%M:%SZ)%09%(refname:short)' refs/tags
        TZ=UTC git -C "$S" log --date=format-local:%Y-%m-%dT%H:%M:%SZ --format='commit%x09%h%x09%ad%x09%s'
      fi
      cat "$F/plan-archive.md" "$PLAN" 2>/dev/null | awk '/^### T-[0-9]+/ { id = $2; next } /^##/ { id = "" } id && /^(Corrections|Relances): / { sub(/:/, "", $1); print $1 "\t" id "\t" $2 + 0 }'
      for i in "$J" "$G/suivi-precedent.json"; do
        [ -f "$i" ] && printf 'suivi\t%s\t%s\t%s\n' "$(J=$i champ commande)" "$(J=$i champ statut)" "$(J=$i champ fin)"
      done; } 2>/dev/null >"$dos/meta"
    n=$(LC_ALL=C awk -v META="$dos/meta" -v EVF="$dos/ev.tri" -v DOS="$dos" -v COURANTE="${CLAUDE_CODE_SESSION_ID:-}" \
      -v MAINTENANT="$(date -u +%s)" "$COMMUN $PLANIFIER" "$dos/meta" "$dos/ev.tri" "$dos/us")
    i=1; while [ "$i" -le "${n:-0}" ]; do
      touch "$dos/$i.usage" "$dos/$i.phases" "$dos/$i.commits" "$dos/$i.livree"
      ligne_archive "$dos/$i.json" "$dos/$i.usage" "$dos/$i.phases" "$(cat "$dos/$i.commits")" "$(cat "$dos/$i.livree")"
      i=$((i + 1))
    done >"$dos/lignes"
  else : >"$dos/lignes"; fi
  { entete_historique; grep '^demande(' "$dos/lignes"; } >"$HISTO.tmp"; mv "$HISTO.tmp" "$HISTO"
  n=$(grep -c '^demande(' "$HISTO"); rm -rf "$dos"
  [ "$n" -gt 0 ] && echo "HISTORIQUE: $n commandes passées reprises des transcriptions de ce poste"
  return 0
}
