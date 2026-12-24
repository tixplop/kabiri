#!/usr/bin/env bash
# Revue de sécurité (factory:security) : inventaire, bases de vulnérabilités, rapport à forme fixe.
# Usage : securite.sh interroger                         lit les fichiers de verrouillage commités (HEAD) du produit,
#                                                        interroge les bases, écrit .kabiri/factory/securite/composants.json
#         securite.sh verifier <composants|code>         contrôle le fichier de constats d'un agent
#         securite.sh rapport <version> <slug> <périmètre>  contrôle les deux, écrit .kabiri/reviews/<date>-<slug>-securite.md
# Bases : OSV (GitHub Advisory, PyPA, RustSec, Go…), CISA KEV (failles exploitées), EPSS (probabilité
# d'exploitation), endoflife.date (fin de support). Aucune clé. Seuls partent des noms et versions de paquets
# publics, des identifiants CVE et des noms de technologies : un paquet local ou d'un registre privé reconnu n'est
# jamais envoyé. Une base muette n'est jamais lue comme « aucune faille » : elle est notée en échec et le rapport
# est dit incomplet. Dépend de curl et de jq (1.6 ou plus), en plus des outils des autres scripts.
# Codes : 0 · 1 constats à corriger · 2 erreur d'usage · 4 bases incomplètes (composants.json écrit quand même).
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
OSV=${SECURITE_OSV:-https://api.osv.dev/v1}
KEV=${SECURITE_KEV:-https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json}
EPSS=${SECURITE_EPSS:-https://api.first.org/data/v1/epss}
EOL=${SECURITE_EOL:-https://endoflife.date/api}
W=$F/securite
INV=$W/composants.json
USAGE="usage : securite.sh interroger | verifier <composants|code> | rapport <version> <slug> <périmètre>"
for o in curl jq; do command -v $o >/dev/null || erreur "$o absent : nécessaire à la revue de sécurité"; done
exiger_produit
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
export T

# --- Inventaire -------------------------------------------------------------------------------
# Chaque lecteur reçoit un verrou sur l'entrée standard et écrit des lignes
# écosystème<TAB>nom<TAB>version<TAB>direct<TAB>développement<TAB>public (1, 0, ou ? si inconnu).

lire() { git -C "$S" show "HEAD:$1"; }
present() { grep -qxF -- "$1" "$T/fichiers"; }
voisin() { case "$1" in */*) echo "${1%/*}/$2" ;; *) echo "$2" ;; esac; }
non_couvert() { echo "$1" >>"$T/non_couvert"; }

lire_package_lock() { jq -r '
  def pub: ((.resolved // "") | tostring) as $r | if $r == "" or ($r | test("registry\\.(npmjs\\.org|yarnpkg\\.com)")) then 1 else 0 end;
  def e($n): select(.version | type == "string") | ["npm", $n, .version, "?", (if .dev == true then 1 else 0 end), pub] | @tsv;
  def desc: to_entries[] | .key as $k | .value | (select((.version // "") | test("^[0-9]")) | e($k)), (.dependencies // {} | desc);
  if .packages then .packages | to_entries[] | select((.key | contains("node_modules/")) and (.value.link | not))
    | .key as $k | .value | e(.name // ($k | split("node_modules/") | last))
  else .dependencies // {} | desc end'; }

lire_yarn() { awk '
  function fin() { if (n != "" && v != "" && !saut) print "npm\t" n "\t" v "\t?\t?\t" pub; n = v = ""; pub = 1; saut = 0 }
  function coupe(s) { gsub(/"/, "", s); p = index(substr(s, 2), "@"); n = substr(s, 1, p); return substr(s, p + 2) }
  /^[^ #]/ { fin(); coupe($0); next }
  /^  version:? / { v = $2; gsub(/"/, "", v) }
  /^  resolved / { if ($2 !~ /registry\.(yarnpkg\.com|npmjs\.org)/) pub = 0 }
  /^  resolution: / { k = coupe($2); sub(/:.*/, "", k); if (k ~ /^(workspace|link|portal)$/) saut = 1; else if (k != "npm") pub = 0 }
  END { fin() }'; }

lire_pnpm() { awk '
  /^[^ ]/ { e = ($0 ~ /^packages:/); next }
  e && /^  [^ ].*:[ \t]*$/ {
    s = $0; gsub(/^  |:[ \t]*$|\047/, "", s); sub(/^\//, "", s); sub(/\(.*/, "", s)
    if (match(s, /[@\/][0-9][^@\/]*$/) && RSTART > 1) { v = substr(s, RSTART + 1); sub(/_.*/, "", v); print "npm\t" substr(s, 1, RSTART - 1) "\t" v "\t?\t?\t1" } }'; }

lire_bun() { awk '
  /^[ \t]+"[^"]+": \["/ { split($0, a, "\""); s = a[4]; p = index(substr(s, 2), "@"); v = substr(s, p + 2)
    if (v ~ /^[0-9]/) print "npm\t" substr(s, 1, p) "\t" v "\t?\t?\t" (a[6] == "" || a[6] ~ /registry\.npmjs\.org/ ? 1 : 0) }'; }

# Blocs [[package]] d'un verrou TOML : $1 = crates.io (Cargo.lock) ou PyPI (poetry.lock, uv.lock).
lire_toml() { awk -v eco="$1" '
  function fin() {
    if (n != "" && v != "") {
      if (eco == "crates.io") { if (src != "") print eco "\t" n "\t" v "\t?\t?\t" (src ~ /crates\.io-index|index\.crates\.io/ ? 1 : 0) }
      else if (src !~ /(editable|virtual|directory|path) *=/) print eco "\t" n "\t" v "\t?\t?\t" ((src == "" || src ~ /pypi\.org/) && !autre ? 1 : 0)
    }
    n = v = src = ""; autre = 0 }
  /^\[\[package\]\]/ { fin(); p = 1; tete = 1; next }
  /^\[package\.source\]/ { autre = 1 }
  /^\[/ { tete = 0 }
  p && tete && /^name = / { split($0, a, "\""); n = a[2] }
  p && tete && /^version = / { split($0, a, "\""); v = a[2] }
  p && tete && /^source = / { src = $0 }
  END { fin() }'; }

lire_requirements() { # $1 : fichier
  lire "$1" >"$T/req"
  if grep -E '^[[:space:]]*(-i|--index-url|--extra-index-url)[ =]' "$T/req" | grep -qv 'pypi\.org'; then
    non_couvert "$1 : index privé, rien n'est envoyé aux bases"; return; fi
  dev='?'; case "${1##*/}" in *dev* | *test*) dev=1 ;; esac
  awk -v dev="$dev" -v l="$T/libres" '
    { sub(/#.*/, ""); gsub(/^[ \t]+|[ \t\r]+$/, "") }
    $0 == "" || /^-/ { next }
    /^[A-Za-z0-9._-]+(\[[^]]*\])?[ \t]*==[ \t]*[^ \t;,*\\]+([ \t;\\]|$)/ {
      n = $0; sub(/[^A-Za-z0-9._-].*/, "", n); v = $0; sub(/^[^=]*==[ \t]*/, "", v); sub(/[ \t;\\].*/, "", v)
      print "PyPI\t" n "\t" v "\t?\t" dev "\t1"; next }
    { k++ }
    END { if (k) print k >l }' "$T/req"
  [ -s "$T/libres" ] && non_couvert "$1 : $(cat "$T/libres") dépendance(s) sans version exacte (==)"
  rm -f "$T/libres"
}

lire_pipfile() { # $1 : fichier
  if lire "$1" | jq -e 'any(._meta.sources[]?; (.url // "") | contains("pypi.org") | not)' >/dev/null; then
    non_couvert "$1 : index privé, rien n'est envoyé aux bases"; return; fi
  lire "$1" | jq -r '({k: "default", d: 0}, {k: "develop", d: 1}) as $z | .[$z.k] // {} | to_entries[]
    | select(.value.version) | ["PyPI", .key, (.value.version | sub("^=+"; "")), "?", $z.d, 1] | @tsv'
}

lire_go() { awk '
  { c = ($0 ~ /\/\/ indirect/); sub(/\/\/.*/, "") }
  /=>/ { r = ($1 == "replace") ? $2 : $1; R[r] = 1; next }
  $1 == "require" && $2 != "(" { $1 = ""; $0 = $0 }
  $1 ~ /\..*\// && $2 ~ /^v[0-9]/ { v = substr($2, 2); sub(/\+incompatible/, "", v); n++; N[n] = $1; V[n] = v; I[n] = c }
  END { for (i = 1; i <= n; i++) print "Go\t" N[i] "\t" V[i] "\t" (I[i] ? 0 : 1) "\t?\t" (N[i] in R ? 0 : 1) }'; }

lire_composer() { jq -r '({k: "packages", d: 0}, {k: "packages-dev", d: 1}) as $z | .[$z.k][]?
  | ["Packagist", .name, (.version | ltrimstr("v")), "?", $z.d, (if (.["notification-url"] // "") | contains("packagist.org") then 1 else 0 end)] | @tsv'; }

lire_gemfile() { awk '
  /^[A-Z]/ { sec = $1; pub = (sec == "GEM"); next }
  /^  remote: / { if ($2 !~ /rubygems\.org/) pub = 0 }
  (sec == "GEM" || sec == "GIT" || sec == "PATH") && /^    [^ ]+ \([0-9]/ { v = $2; gsub(/[()]/, "", v); n++; N[n] = $1; V[n] = v; P[n] = pub }
  sec == "DEPENDENCIES" && /^  [^ ]/ { d = $1; sub(/!$/, "", d); DI[d] = 1 }
  END { for (i = 1; i <= n; i++) print "RubyGems\t" N[i] "\t" V[i] "\t" (N[i] in DI ? 1 : 0) "\t?\t" P[i] }'; }

lire_pubspec() { awk '
  function fin() { if (n != "" && v != "" && src != "" && src != "sdk") print "Pub\t" n "\t" v "\t" (k ~ /direct/ ? 1 : 0) "\t" (k ~ /dev/ ? 1 : "?") "\t" (src == "hosted" && pub ? 1 : 0); n = v = src = k = ""; pub = 0 }
  /^[^ ]/ { fin(); next }
  /^  [^ ]/ { fin(); n = $1; sub(/:$/, "", n) }
  /^    version: / { v = $2; gsub(/"/, "", v) }
  /^    dependency: / { k = $0 }
  /^    source: / { src = $2 }
  /pub\.dev/ { pub = 1 }
  END { fin() }'; }

lire_nuget() { jq -r '.dependencies // {} | .[] | to_entries[] | select(.value.type != "Project" and .value.resolved)
  | ["NuGet", .key, .value.resolved, (if .value.type == "Direct" then 1 else 0 end), "?", 1] | @tsv'; }

lire_gradle() { awk -F: '/^[^#: \t]+:[^: \t]+:[^= \t]+=/ { v = $3; sub(/=.*/, "", v); print "Maven\t" $1 ":" $2 "\t" v "\t?\t?\t1" }'; }

# Chaque enregistrement est « balise>texte ». Les exclusions d'une dépendance ne comptent pas.
lire_pom() { awk -v RS='<' -v sans="$T/sans" '
  com { if (index($0, "-->")) com = 0; next }
  /^!--/ { if (!index($0, "-->")) com = 1; next }
  { i = index($0, ">"); b = substr($0, 1, i - 1); x = substr($0, i + 1); gsub(/^[ \t\r\n]+|[ \t\r\n]+$/, "", x) }
  b == "properties" { pr = 1 } b == "/properties" { pr = 0 }
  pr && b !~ /^\// { P[b] = x }
  b == "exclusions" { ex = 1 } b == "/exclusions" { ex = 0; next }
  b == "dependency" || b == "parent" { e = 1; n++; B[n] = b; next }
  b == "/dependency" || b == "/parent" { e = 0 }
  e && !ex && b == "groupId" { G[n] = x } e && !ex && b == "artifactId" { A[n] = x }
  e && !ex && b == "version" { V[n] = x } e && !ex && b == "scope" { C[n] = x }
  END {
    for (i = 1; i <= n; i++) {
      v = V[i]; if (match(v, /\$\{[^}]+\}/)) { k = substr(v, RSTART + 2, RLENGTH - 3); if (k in P) v = substr(v, 1, RSTART - 1) P[k] substr(v, RSTART + RLENGTH) }
      if (v == "" || index(v, "$")) { s++; continue }
      if (B[i] == "parent" && G[i] !~ /^org\.springframework/) continue
      a = A[i]; sub(/spring-boot-starter-parent/, "spring-boot", a)
      print "Maven\t" G[i] ":" a "\t" v "\t1\t" (C[i] == "test" ? 1 : 0) "\t1" }
    if (s) print s >sans }'; }

# directs_de <verrou> : noms déclarés dans le manifeste voisin, nom<TAB>développement ; code 1 s'il est absent ou illisible.
directs_de() {
  case "${1##*/}" in
    package-lock.json | npm-shrinkwrap.json | yarn.lock | pnpm-lock.yaml | bun.lock) m=$(voisin "$1" package.json); present "$m" || return 1
      lire "$m" | jq -r '(.devDependencies // {} | keys[] | [., 1] | @tsv), ((.dependencies // {}) + (.optionalDependencies // {}) | keys[] | [., 0] | @tsv)' ;;
    composer.lock) m=$(voisin "$1" composer.json); present "$m" || return 1
      lire "$m" | jq -r '(.require // {}) + (.["require-dev"] // {}) | keys[] | [., "?"] | @tsv' ;;
    Cargo.lock | poetry.lock | uv.lock) m=$(voisin "$1" pyproject.toml); [ "${1##*/}" = Cargo.lock ] && m=$(voisin "$1" Cargo.toml)
      present "$m" || return 1
      lire "$m" >"$T/manifeste"; grep -q '^\[workspace' "$T/manifeste" && [ "${m##*/}" = Cargo.toml ] && return 1
      awk '
        function nom(n) { gsub(/["\047 \t]/, "", n); if (n != "") print n "\t?" }
        function chaines(l,   a, k, i) { gsub(/\047/, "\"", l); k = split(l, a, "\""); for (i = 2; i <= k; i += 2) { n = a[i]; sub(/[^A-Za-z0-9._-].*/, "", n); nom(n) } }
        /^[ \t]*#/ { next }
        tab { chaines($0); if ($0 ~ /\][ \t]*(#.*)?$/) tab = 0; next }
        /^\[/ { s = $0; sub(/[ \t]*(#.*)?$/, "", s); gsub(/^\[|\]$/, "", s); dep = (s ~ /(^|\.)(dev-|build-)?dependencies$/)
          if (match(s, /(^|\.)(dev-|build-)?dependencies\./) && s !~ /^project/) nom(substr(s, RSTART + RLENGTH))
          liste = (s == "project.optional-dependencies" || s == "dependency-groups"); next }
        (liste || (s == "project" && /^dependencies[ \t]*=/)) && /=[ \t]*\[/ { l = $0; sub(/^[^=]*=/, "", l); chaines(l); if (l !~ /\][ \t]*(#.*)?$/) tab = 1; next }
        dep && /^[^ \t=]+[ \t]*=/ { n = $0; sub(/[ \t]*=.*/, "", n); sub(/\..*/, "", n)
          if (match($0, /package[ \t]*=[ \t]*"[^"]+"/)) { n = substr($0, RSTART, RLENGTH); sub(/^[^"]*/, "", n) }
          nom(n) }' "$T/manifeste" ;;
    *) return 1 ;;
  esac
}

# Manifeste sans verrou commité, ni dans son dossier ni au-dessus : versions réelles inconnues.
sans_verrou() {
  case "${1##*/}" in
    package.json) vs="package-lock.json npm-shrinkwrap.json yarn.lock pnpm-lock.yaml bun.lock" ;;
    Cargo.toml) vs=Cargo.lock ;; pyproject.toml) vs="poetry.lock uv.lock requirements.txt" ;; Pipfile) vs=Pipfile.lock ;;
    composer.json) vs=composer.lock ;; Gemfile) vs=Gemfile.lock ;; pubspec.yaml) vs=pubspec.lock ;; *) vs=gradle.lockfile ;;
  esac
  d=$1
  while :; do
    case "$d" in */*) d=${d%/*} ;; *) d= ;; esac
    for v in $vs; do present "${d:+$d/}$v" && return; done
    [ -n "$d" ] || break
  done
  non_couvert "$1 : aucun fichier de verrouillage commité, versions réelles inconnues"
}

techno() { printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >>"$T/techs"; } # nom, version, source, produit endoflife.date

images() { # images Docker officielles d'un Dockerfile ou d'un compose
  lire "$1" | sed -nE 's/^[[:space:]]*([Ff][Rr][Oo][Mm][[:space:]]+(--[^[:space:]]+[[:space:]]+)?|image:[[:space:]]*["'\'']?)([A-Za-z0-9_.\/-]+)(:([A-Za-z0-9_.-]+))?.*/\3 \5/p' |
    while read -r i v; do
      i=${i#docker.io/}; i=${i#library/}
      case "$i" in
        node) p=nodejs ;; golang) p=go ;; postgres) p=postgresql ;; mongo) p=mongodb ;;
        python | php | ruby | rust | mysql | mariadb | redis | nginx | alpine | debian | ubuntu) p=$i ;;
        *) continue ;;
      esac
      techno "image $i" "${v:-latest}" "$1" $p
    done
}

# lecture <fichier> <lecteur> [argument] : un verrou illisible n'arrête pas les autres, mais se voit dans le rapport.
lecture() {
  f=$1 l=$2; shift 2
  if ! (set -o pipefail; lire "$f" | "$l" "$@") >"$T/lu" 2>"$T/err"; then
    non_couvert "$f : illisible ($(head -1 "$T/err" | cut -c1-150))"; return; fi
  ranger "$f"
}

ranger() { # range $T/lu dans l'inventaire, avec les dépendances directes connues
  echo "$1" >>"$T/verrous"
  connus=1; directs_de "$1" >"$T/directs" 2>/dev/null || connus=0
  awk -F'\t' -v OFS='\t' -v f="$1" -v connus=$connus -v dir="$T/directs" '
    function norme(n) { n = tolower(n); gsub(/[-_.]+/, "-", n); return n }
    BEGIN { while ((getline l <dir) > 0) { split(l, a, "\t"); D[norme(a[1])] = a[2] } }
    { n = norme($2); if (connus) { $4 = (n in D) ? 1 : 0; if ($5 == "?" && (n in D)) $5 = D[n] } print $0, f }' "$T/lu" >>"$T/comp.tsv"
}

inventorier() {
  git -C "$S" rev-parse -q --verify HEAD >/dev/null || erreur "dépôt absent ou sans commit"
  git -C "$S" -c core.quotepath=off ls-tree -r --name-only HEAD | grep -vE '(^|/)(node_modules|vendor|\.venv)/' >"$T/fichiers"
  for f in comp.tsv verrous non_couvert techs prives; do : >"$T/$f"; done
  while IFS= read -r f; do
    n=${f##*/}
    case "$n" in
      .npmrc) lire "$f" | sed -nE 's/^(@[^:[:space:]]+):registry[[:space:]]*=[[:space:]]*(.*)/\1 \2/p' | grep -v 'registry\.npmjs\.org' | cut -d' ' -f1 >>"$T/prives" ;;
      package-lock.json | npm-shrinkwrap.json) lecture "$f" lire_package_lock ;;
      yarn.lock) lecture "$f" lire_yarn ;;
      pnpm-lock.yaml) lecture "$f" lire_pnpm ;;
      bun.lock) lecture "$f" lire_bun ;;
      bun.lockb) non_couvert "$f : format binaire non lu" ;;
      Cargo.lock) lecture "$f" lire_toml crates.io ;;
      poetry.lock | uv.lock) lecture "$f" lire_toml PyPI ;;
      Pipfile.lock) if lire "$f" | jq -e . >/dev/null 2>&1; then lire_pipfile "$f" >"$T/lu"; ranger "$f"; else non_couvert "$f : illisible"; fi ;;
      go.mod) lecture "$f" lire_go
        v=$(lire "$f" | sed -nE 's/^go ([0-9][^[:space:]]*).*/\1/p' | head -1); [ -n "$v" ] && techno Go "$v" "$f" go ;;
      composer.lock) lecture "$f" lire_composer ;;
      Gemfile.lock) lecture "$f" lire_gemfile ;;
      pubspec.lock) lecture "$f" lire_pubspec ;;
      packages.lock.json) lecture "$f" lire_nuget ;;
      gradle.lockfile) lecture "$f" lire_gradle ;;
      pom.xml) rm -f "$T/sans"; lecture "$f" lire_pom; s=$(cat "$T/sans" 2>/dev/null)
        non_couvert "$f : dépendances transitives non listées${s:+, $s version(s) non résolue(s)}" ;;
      requirements*.txt) lire_requirements "$f" >"$T/lu"; ranger "$f" ;;
      package.json | Cargo.toml | pyproject.toml | Pipfile | composer.json | Gemfile | pubspec.yaml | build.gradle | build.gradle.kts) sans_verrou "$f" ;;
      *.csproj | *.fsproj) present "$(voisin "$f" packages.lock.json)" || non_couvert "$f : aucun packages.lock.json commité" ;;
      Dockerfile* | Containerfile* | *.Dockerfile | compose*.yml | compose*.yaml | docker-compose*.yml | docker-compose*.yaml) images "$f" ;;
      .nvmrc | .node-version) v=$(lire "$f" | grep -oE '[0-9][0-9.]*' | head -1); [ -n "$v" ] && techno Node.js "$v" "$f" nodejs ;;
      .python-version) v=$(lire "$f" | grep -oE '[0-9][0-9.]*' | head -1); [ -n "$v" ] && techno Python "$v" "$f" python ;;
      *.txt) case "/$f" in */requirements/*.txt) lire_requirements "$f" >"$T/lu"; ranger "$f" ;; esac ;;
    esac
  done <"$T/fichiers"

  # Un composant par (écosystème, nom, version), les privés et locaux à part.
  jq -Rn --rawfile prives "$T/prives" '
    def b: if . == "1" then true elif . == "0" then false else null end;
    ($prives | split("\n")) as $p
    | [inputs | split("\t") | {e: .[0], n: .[1], v: .[2], d: (.[3] | b), dev: (.[4] | b), f: .[6],
        pub: (.[5] == "1" and ((.[0] == "npm" and (.[1] | startswith("@")) and ((.[1] | split("/")[0]) as $s | $p | index([$s]) != null)) | not))}
       | select(.n != "" and .v != "")]
    | {exclus: ([.[] | select(.pub | not) | "\(.n) \(.v)"] | unique),
       comps: ([.[] | select(.pub)] | group_by([.e, .n, .v]) | map({ecosysteme: .[0].e, nom: .[0].n, version: .[0].v, fichiers: (map(.f) | unique),
         direct: (map(.d) | if any(. == true) then true elif any(. == false) then false else null end),
         dev: (map(.dev) | if any(. == false) then false elif any(. == true) then true else null end), vulnerabilites: []}))}' "$T/comp.tsv" >"$T/inv.json"

  # Frameworks reconnus : paquet → nom et produit endoflife.date (null : il n'y est pas).
  jq --rawfile t "$T/techs" -f /dev/stdin "$T/inv.json" >"$T/techs.json" <<'JQ'
{"npm": {"react": ["React", "react"], "vue": ["Vue", "vue"], "@angular/core": ["Angular", "angular"], "angular": ["AngularJS", "angularjs"],
   "svelte": ["Svelte", "svelte"], "next": ["Next.js", "nextjs"], "nuxt": ["Nuxt", "nuxt"], "express": ["Express", "express"],
   "@nestjs/core": ["NestJS", "nestjs"], "electron": ["Electron", "electron"], "react-native": ["React Native", "react-native"],
   "jquery": ["jQuery", "jquery"], "bootstrap": ["Bootstrap", "bootstrap"], "fastify": ["Fastify", null], "vite": ["Vite", null], "astro": ["Astro", null]},
 "PyPI": {"django": ["Django", "django"], "flask": ["Flask", null], "fastapi": ["FastAPI", null], "starlette": ["Starlette", null]},
 "Packagist": {"laravel/framework": ["Laravel", "laravel"], "symfony/http-kernel": ["Symfony", "symfony"]},
 "RubyGems": {"rails": ["Rails", "rails"]},
 "Maven": {"org.springframework.boot:spring-boot": ["Spring Boot", "spring-boot"], "org.springframework.boot:spring-boot-starter-web": ["Spring Boot", "spring-boot"],
   "org.springframework:spring-core": ["Spring Framework", "spring-framework"]},
 "crates.io": {"axum": ["Axum", null], "actix-web": ["Actix Web", null], "tauri": ["Tauri", null], "rocket": ["Rocket", null]},
 "Go": {"github.com/gin-gonic/gin": ["Gin", null], "github.com/labstack/echo/v4": ["Echo", null]}} as $fw
| [($t | split("\n")[] | select(. != "") | split("\t") | {nom: .[0], version: .[1], source: .[2], produit: .[3]}),
   (.comps[] | . as $c | $fw[.ecosysteme][.nom | ascii_downcase] // empty | {nom: .[0], version: $c.version, source: $c.fichiers[0], produit: .[1]})]
| reduce .[] as $x ([]; if any(.[]; .nom == $x.nom and .version == $x.version) then . else . + [$x] end)
JQ
}

# --- Bases ------------------------------------------------------------------------------------

# http <adresse> <sortie> [<fichier du corps>] : JSON reçu, ou code 1 avec la cause dans $T/err.
http() {
  set -- "$1" "$2" ${3:+--data-binary "@$3"}
  a=$1 s=$2; shift 2
  curl -sSf --retry 1 --max-time 30 -A security-audit-script/1.0 -H 'Content-Type: application/json' "$@" -o "$s" "$a" 2>"$T/err" &&
    { jq -e . "$s" >/dev/null 2>&1 || { echo "réponse illisible" >"$T/err"; false; }; }
}

# Chaque base : pose DETAIL ; codes 0 ok, 1 échec, 3 partiel. Écrit $T/vulns.json (composants avec leurs failles).
base_osv() {
  jq .comps "$T/inv.json" >"$T/comps.json"; cp "$T/comps.json" "$T/vulns.json"
  nb=$(jq length "$T/comps.json")
  [ "$nb" -gt 0 ] || { DETAIL="aucun composant à interroger"; return 0; }
  jq '[range(length) | {i: ., p: null}]' "$T/comps.json" >"$T/attente"; : >"$T/trouves"
  while [ "$(jq length "$T/attente")" -gt 0 ]; do
    jq '.[:1000]' "$T/attente" >"$T/lot"
    jq --slurpfile c "$T/comps.json" '{queries: [.[] | .p as $p | $c[0][.i] | {package: {name: .nom, ecosystem: .ecosysteme}, version} + (if $p then {page_token: $p} else {} end)]}' "$T/lot" >"$T/corps"
    http "$OSV/querybatch" "$T/rep" "$T/corps" || { DETAIL=$(cat "$T/err"); return 1; }
    [ "$(jq '.results | length' "$T/rep")" = "$(jq length "$T/lot")" ] || { DETAIL="réponse incomplète"; return 1; }
    jq -nr --slurpfile l "$T/lot" --slurpfile r "$T/rep" 'range($l[0] | length) as $k | $r[0].results[$k].vulns[]? | [$l[0][$k].i, .id] | @tsv' >>"$T/trouves"
    jq -n --slurpfile a "$T/attente" --slurpfile l "$T/lot" --slurpfile r "$T/rep" '$a[0][1000:] + [range($l[0] | length) as $k
      | $r[0].results[$k].next_page_token // empty | {i: $l[0][$k].i, p: .}]' >"$T/suite"; mv "$T/suite" "$T/attente"
  done
  mkdir -p "$T/fiches"; export OSV
  cut -f2 "$T/trouves" | grep -E '^[A-Za-z0-9][A-Za-z0-9._:-]*$' | sort -u >"$T/ids"
  # Fiches en parallèle ; une fiche manquante se voit, elle n'annule pas la faille.
  xargs -P 8 -n 1 bash -c 'set -o pipefail
    curl -sSf --retry 1 --max-time 30 -A security-audit-script/1.0 "$OSV/vulns/$0" 2>/dev/null |
      jq -ce --arg i "$0" "{k: \$i, v: (select(.id) | {aliases, withdrawn, summary, details: (.details // \"\" | .[:300]), published, severity, database_specific, affected: [.affected[]? | {package, ranges}]})}" >"$T/fiches/$0" || rm -f "$T/fiches/$0"
    exit 0' <"$T/ids"
  find "$T/fiches" -type f -exec cat {} + | jq -s 'map({key: .k, value: .v}) | from_entries' >"$T/fiches.json"
  jq --slurpfile f "$T/fiches.json" --rawfile t "$T/trouves" -f /dev/stdin "$T/comps.json" >"$T/vulns.json" <<'JQ' || { cp "$T/comps.json" "$T/vulns.json"; DETAIL="réponse illisible"; return 1; }
def norme: ascii_downcase | gsub("[-_.]+"; "-");
# Ordre approché des versions : suffit pour situer un correctif après la version installée.
def cle: sub("[-+].*"; "") | [scan("[0-9]+") | tonumber];
def plein($a; $b): if $a == null or $a == "" or $a == [] then $b else $a end;
def rang: if startswith("CVE-") then 0 elif startswith("GHSA-") then 1 else 2 end;
$f[0] as $f
| (reduce ($t | split("\n")[] | select(. != "") | split("\t")) as [$i, $id] ({}; .[$i] += [$id])) as $t
| to_entries | map((.key | tostring) as $k | .value | . as $c
  | .vulnerabilites = (reduce ($t[$k] // [])[] as $i ([];
      ($f[$i] // {summary: "fiche illisible : à consulter sur https://osv.dev/vulnerability/\($i)"}) as $x
      | if $x.withdrawn then . else
          ([$i] + ($x.aliases // []) | unique) as $ids
          | {ids: $ids, resume: plein($x.summary; $x.details // ""),
             gravite: (if $i | startswith("MAL-") then "CRITICAL" else ($x.database_specific.severity? // "" | tostring | ascii_upcase) end),
             cvss: [$x.severity[]?.score], cwe: ($x.database_specific.cwe_ids? // []), publie: ($x.published // "" | .[:10]),
             corrige_en: ([$x.affected[]? | select((.package.name // "" | norme) == ($c.nom | norme)) | .ranges[]? | select(.type != "GIT") | .events[]?.fixed // empty
               | select(cle > ($c.version | cle))] | unique | sort_by(cle) | .[0])} as $v
          # Une même faille a souvent plusieurs fiches (GHSA, PYSEC, RUSTSEC) : réunies par leurs alias.
          | (map(select(.ids - (.ids - $ids) != []))) as $memes
          | (. - $memes) + [reduce $memes[] as $w ($v; reduce keys[] as $q (.; .[$q] = (if $q == "ids" then .ids + $w.ids | unique else plein(.[$q]; $w[$q]) end)))]
        end)
    | map(.ids |= sort_by([rang, .]) | .ids as $ids | del(.ids) + {id: $ids[0], alias: $ids[1:], exploitee: null, epss: null,
        gravite: plein(.gravite; "INCONNUE"), url: "https://osv.dev/vulnerability/\(first($ids[] | select($f[.])) // $ids[0])"})
    | sort_by(.id)))
JQ
  rates=$(while read -r i; do [ -s "$T/fiches/$i" ] || echo "$i"; done <"$T/ids" | paste -sd' ' - | sed 's/ /, /g')
  [ -z "$rates" ] || { DETAIL="fiches illisibles : $rates"; return 3; }
  DETAIL="$nb composants interrogés"
}

appliquer() { jq "$@" "$T/vulns.json" >"$T/vulns.tmp" && mv "$T/vulns.tmp" "$T/vulns.json"; }

base_kev() {
  http "$KEV" "$T/kev" || { DETAIL=$(cat "$T/err"); return 1; }
  jq -e '.vulnerabilities | length > 0' "$T/kev" >/dev/null 2>&1 || { DETAIL="catalogue illisible"; return 1; }
  jq '[.vulnerabilities[].cveID | {key: ., value: true}] | from_entries' "$T/kev" >"$T/kevs"
  appliquer --slurpfile k "$T/kevs" 'map(.vulnerabilites |= map(.exploitee = any(.id, .alias[]; $k[0][.] == true)))' || { DETAIL="catalogue illisible"; return 1; }
  DETAIL="catalogue du $(jq -r '.dateReleased // "?" | .[:10]' "$T/kev")"
}

base_epss() {
  jq -r '[.[].vulnerabilites[] | .id, .alias[] | select(startswith("CVE-"))] | unique | .[]' "$T/vulns.json" >"$T/cves"
  : >"$T/epss"
  paste -sd, - <"$T/cves" | tr ',' '\n' | awk 'NF { l = l (n++ ? "," : "") $0; if (n == 50) { print l; l = ""; n = 0 } } END { if (n) print l }' >"$T/lots"
  while read -r l; do
    http "$EPSS?cve=$l" "$T/rep" || { DETAIL=$(cat "$T/err"); return 1; }
    jq -c '.data[] | {key: .cve, value: (.epss | tonumber)}' "$T/rep" >>"$T/epss" || { DETAIL="réponse illisible"; return 1; }
  done <"$T/lots"
  jq -s from_entries "$T/epss" >"$T/epss.json"
  appliquer --slurpfile e "$T/epss.json" 'map(.vulnerabilites |= map(.epss = ([.id, .alias[] | $e[0][.] // empty] | max)))' || { DETAIL="réponse illisible"; return 1; }
  DETAIL="$(wc -l <"$T/cves" | tr -d ' ') CVE"
}

base_eol() {
  : >"$T/eol"; rates=
  for p in $(jq -r '[.[].produit // empty] | unique | .[]' "$T/techs.json"); do
    if http "$EOL/$p.json" "$T/rep" && jq -ce --arg p "$p" '{key: $p, value: .}' "$T/rep" >>"$T/eol"; then :; else rates="$rates${rates:+, }$p"; fi
  done
  jq -s from_entries "$T/eol" >"$T/eol.json"
  jq --slurpfile e "$T/eol.json" --arg j "$(date +%F)" 'map(. as $t
    | (.version | capture("^(?<v>[0-9.]+)").v // "" | rtrimstr(".")) as $v
    | ([($e[0][$t.produit // ""] // [])[] | "\(.cycle)." as $cy | select($v != "" and ("\($v)." | startswith($cy)))] | max_by(.cycle | tostring | length)) as $c
    | if $c then . + {fin_de_support: $c.eol, derniere: $c.latest, perimee: ($c.eol | if type == "boolean" then . elif type == "string" then . < $j else false end)} else . end)' \
    "$T/techs.json" >"$T/techs.tmp" && mv "$T/techs.tmp" "$T/techs.json" || { DETAIL="réponse illisible"; return 1; }
  [ -z "$rates" ] || { DETAIL="sans réponse : $rates"; return 3; }
  DETAIL="$(jq length "$T/techs.json") technologies"
}

source_() { # nom, adresse, fonction
  DETAIL=; "$3"
  case $? in 0) st=ok ;; 3) st=partiel ;; *) st=échec ;; esac
  jq -cn --arg n "$1" --arg u "$2" --arg s "$st" --arg d "$DETAIL" '{nom: $n, url: $u, statut: $s, detail: $d}' >>"$T/sources"
}

interroger() {
  inventorier
  : >"$T/sources"
  source_ "OSV (GitHub Advisory, PyPA, RustSec, Go…)" https://osv.dev base_osv
  source_ "CISA KEV (failles exploitées)" https://www.cisa.gov/known-exploited-vulnerabilities-catalog base_kev
  source_ "EPSS (probabilité d'exploitation)" https://www.first.org/epss/ base_epss
  source_ "endoflife.date (fin de support)" https://endoflife.date base_eol
  mkdir -p $W; rm -f $W/constats-composants.json $W/constats-code.json # ceux d'une revue précédente
  jq -n --arg date "$(date +%F)" --arg s "$(produit)" --arg c "$(git -C "$S" rev-parse --short HEAD)" --slurpfile sources "$T/sources" \
    --slurpfile t "$T/techs.json" --slurpfile v "$T/vulns.json" --slurpfile i "$T/inv.json" --rawfile l "$T/verrous" --rawfile n "$T/non_couvert" '
    def lignes: split("\n") | map(select(. != ""));
    {date: $date, produit: $s, commit: $c, sources: $sources, technologies: $t[0], fichiers: ($l | lignes), non_couvert: ($n | lignes),
     non_envoyes: $i[0].exclus, vulnerables: [$v[0][] | select(.vulnerabilites != [])],
     sains: [$v[0][] | select(.vulnerabilites == []) | {ecosysteme, nom, version, direct, dev}]}' >$INV || erreur "écriture de $INV impossible"
  echo "FICHIER: $INV"
  jq -r '([.vulnerables[].vulnerabilites[]]) as $v
    | "COMPOSANTS: \((.vulnerables + .sains) | length) dans \(.fichiers | length) fichier(s), \(.non_envoyes | length) non envoyé(s) (privés ou locaux)",
      "TECHNOLOGIES: \([.technologies[] | "\(.nom) \(.version)\(if .perimee then " (fin de support)" else "" end)"] | join(", ") | if . == "" then "aucune reconnue" else . end)",
      "VULNÉRABILITÉS: \($v | length) dans \(.vulnerables | length) composant(s), \([$v[] | select(.exploitee)] | length) exploitée(s)",
      (.non_couvert[] | "NON COUVERT: " + .),
      (.sources[] | select(.statut != "ok") | "SOURCE EN DÉFAUT: \(.nom) : \(.statut) (\(.detail))")' $INV | tee "$T/resume"
  suivi message info "$(jq -r '"\((.vulnerables + .sains) | length) composants relevés, \([.vulnerables[].vulnerabilites[]] | length) failles connues dans \(.vulnerables | length) d\u0027entre eux, à examiner"' $INV)"
  grep '^SOURCE EN DÉFAUT: ' "$T/resume" >"$T/defauts" || return 0
  while IFS= read -r l; do suivi message alerte "base en défaut : ${l#SOURCE EN DÉFAUT: }"; done <"$T/defauts"
  return 4
}

# --- Constats et rapport ----------------------------------------------------------------------

exiger_inventaire() { jq -e .sources $INV >/dev/null 2>&1 || erreur "pas de $INV lisible : lance d'abord « interroger »"; }

# defauts <composants|code> : les défauts du fichier de constats de cet agent, un par ligne ; rien s'il est bon.
defauts() {
  c=$W/constats-$1.json
  jq -e 'type == "object"' "$c" >/dev/null 2>"$T/err" || { echo "$c illisible : $(head -1 "$T/err" | grep . || echo "objet JSON attendu")"; return; }
  jq -r --arg q "$1" --slurpfile inv $INV -f /dev/stdin "$c" <<'JQ'
def liste($k): .[$k] // [] | if type == "array" then . else [] end;
def objets($k): [liste($k)[] | objects];
def vide: . == null or (tostring | test("^\\s*$"));
def parmi($k; $champ; $v): liste($k) | to_entries[] | select((.value | type) == "object" and (.value[$champ] as $x | $v | index([$x]) == null))
  | "\($k) n°\(.key + 1) : \($champ) parmi \($v | join(", "))";
. as $j
| ({controles: ["element", "methode", "resultat"], sources: ["nom", "url", "statut"], ecartees: ["id", "element", "raison"],
    constats: ["severite", "element", "probleme", "preuve", "risque", "solution", "effort"]} | to_entries[] | .key as $k | .value as $noms
   | $j | (select(.[$k] != null and (.[$k] | type) != "array") | "\($k) : liste attendue"),
     (liste($k) | to_entries[] | .key as $n | .value as $x | [$noms[] | select(($x | type) != "object" or ($x[.] | vide))] | select(. != [])
      | "\($k) n°\($n + 1) : champ(s) vide(s) ou absent(s) : \(join(", "))")),
  (select(liste("controles") == []) | "controles : vide ; chaque élément examiné y figure, même sans constat"),
  parmi("controles"; "resultat"; ["conforme", "problème", "non vérifié"]), parmi("sources"; "statut"; ["ok", "échec"]),
  parmi("constats"; "severite"; ["critique", "majeure", "mineure", "info"]), parmi("constats"; "effort"; ["S", "M", "L"]),
  (liste("constats") | to_entries[] | select((.value | type) == "object" and .value.identifiants != null and (.value.identifiants | type) != "array")
   | "constats n°\(.key + 1) : identifiants : liste attendue"),
  # Rien ne se perd : chaque faille des bases est un constat ou est écartée avec sa raison.
  (select($q == "composants") | [objets("constats")[].identifiants | arrays | .[]] as $vus | objets("ecartees") as $ec
   | $inv[0].vulnerables[] | "\(.nom) \(.version)" as $el | .vulnerabilites[] | [.id, .alias[]] as $ids
   | select(($ids - $vus) == $ids and (any($ec[]; .element == $el and (.id as $i | $ids | index([$i]) != null)) | not))
   | "\(.id) (\($el)) : ni constat, ni écartée (element attendu : « \($el) »)")
JQ
}

verifier() {
  exiger_inventaire
  d=$(defauts "$1")
  [ -z "$d" ] || { printf '%s\n' "$d" | sed 's/^/DÉFAUT: /'; echo "VERDICT: À CORRIGER"; return 1; }
  echo "VERDICT: OK"
  n=0 prets= # un agent a fini : l'étape avance d'une moitié
  for q in composants code; do [ -f $W/constats-$q.json ] && [ -z "$(defauts $q)" ] && n=$((n + 1)) prets="$prets${prets:+, }$q"; done
  suivi avancement analyse $n 2 "analyses finies : $prets"
}

rapport() { # version, slug, périmètre
  exiger_inventaire
  case "$2" in "" | *[!a-z0-9-]*) erreur "slug invalide : $2" ;; esac
  : >"$T/jeux"; : >"$T/defauts"; absents=
  for q in composants code; do
    c=$W/constats-$q.json
    [ -f $c ] || { absents="$absents $q"; continue; }
    defauts $q | sed "s/^/DÉFAUT: constats-$q.json : /" >>"$T/defauts"; cat $c >>"$T/jeux"
  done
  [ -s "$T/defauts" ] && { cat "$T/defauts"; return 1; }
  [ -s "$T/jeux" ] || erreur "aucun fichier de constats"
  jq -n --slurpfile inv $INV --slurpfile jeux "$T/jeux" --arg absents "$absents" --arg version "$1" --arg perimetre "$3" -f /dev/stdin >"$T/rapport.json" <<'JQ' || erreur "composition du rapport impossible"
def plat: gsub("\\s+"; " ");
def cel: if . == null then "" else tostring end | gsub("\\s*\\n\\s*"; " ") | gsub("\\|"; "\\|") | gsub("^\\s+|\\s+$"; "") | if . == "" then "—" else . end;
def ligne: "| " + join(" | ") + " |";
def tableau($t; $l; $vide): if $l == [] then $vide, "" else ($t | ligne), "|" + ($t | map("---|") | add), ($l[] | map(cel) | ligne), "" end;
def oui($a; $b): if . == null then "inconnu" elif . then $a else $b end;
def f3: (. * 1000 | round) as $m | "\($m / 1000 | floor).\("00\($m % 1000)" | .[-3:])";
def eol: if has("fin_de_support") | not then "non répertorié" else (if .perimee then "dépassé" else "en cours" end) + (.fin_de_support | if type == "string" then " (\(.))" else "" end) end;
["critique", "majeure", "mineure", "info"] as $sev | $inv[0] as $inv
| def tous($k): [$jeux[] | .[$k] // [] | .[]];
  ([$sev[] as $s | tous("constats")[] | select(.severite == $s)] | to_entries | map(.value + {n: ("S-" + ("0\(.key + 1)" | if length > 2 and .[:1] == "0" then .[1:] else . end))})) as $constats
| ([$sev[] as $s | {key: $s, value: ([$constats[] | select(.severite == $s)] | length)}] | from_entries) as $nb
| tous("controles") as $controles | tous("ecartees") as $ecartees | ($inv.sources + tous("sources")) as $sources
| ($absents | split(" ") | map(select(. != ""))) as $absents
| ([($sources[] | select(.statut != "ok") | "\(.nom) : \(.statut) (\(.detail // "" | if . == "" then "sans détail" else . end))"),
    ($absents[] | "analyse « \(.) » absente : l'agent n'a pas abouti"), $inv.non_couvert[],
    ($controles[] | select(.resultat == "non vérifié") | "\(.element) : non vérifié\(if (.detail // "") != "" then " (\(.detail))" else "" end)"),
    ($inv.non_envoyes | select(. != []) | "paquets privés ou locaux, non envoyés aux bases : " + join(", "))] | map(plat)) as $limites
| ($inv.sources[0].statut != "échec") as $osv
| ((if $nb.critique > 0 then "à corriger avant livraison" elif $nb.majeure > 0 then "livrable avec réserves" elif $absents != [] or ($osv | not) then "non concluant" else "livrable" end)
   + (if $limites != [] then " — revue incomplète (voir Limites)" else "" end)) as $verdict
| ($inv.vulnerables + $inv.sains) as $tous
| {verdict: $verdict, limites: $limites, constats: ([$sev[] | "\($nb[.]) \(.)"] | join(", ")),
   critiques: [$constats[] | select(.severite == "critique") | "\(.n) \(.element) : \(.probleme | plat)"],
   md: ([
  "# Revue de sécurité — \($inv.produit) (\($version))",
  "Date: \($inv.date) · Commit: \($inv.commit) · Périmètre du code: \($perimetre) · Dépendances: tout le dépôt",
  "Verdict: \($verdict)", "", "## 1. Synthèse",
  tableau(["Critique", "Majeure", "Mineure", "Info"]; [[$sev[] | $nb[.]]]; ""),
  (if $osv then "\($tous | length) composants analysés, \($inv.vulnerables | length) avec au moins une faille connue ; \([$inv.vulnerables[].vulnerabilites[]] | length) failles connues, dont \($ecartees | length) écartée(s) après examen."
   else "\($tous | length) composants relevés, mais la base OSV n'a pas répondu : leurs failles connues n'ont pas été vérifiées." end), "",
  "## 2. Éléments analysés", "### Technologies et frameworks",
  tableau(["Technologie", "Version", "Support", "Dernière de la branche", "Source"]; [$inv.technologies[] | [.nom, .version, eol, .derniere, .source]]; "Aucune technologie reconnue."),
  "### Bibliothèques", "Fichiers lus : \([$inv.fichiers[] | "`\(.)`"] | join(", ") | if . == "" then "aucun" else . end). Liste complète en annexe.", "",
  tableau(["Bibliothèque vulnérable", "Version", "Directe", "Usage", "Failles", "Exploitée (KEV)", "EPSS max"];
    [$inv.vulnerables[] | ["\(.nom) (\(.ecosysteme))", .version, (.direct | oui("oui"; "non")), (.dev | oui("développement"; "production")), ([.vulnerabilites[].id] | join(", ")),
      ([.vulnerabilites[].exploitee] | if any(. == true) then "oui" elif any(. == null) then "inconnu" else "non" end), ([.vulnerabilites[].epss | numbers] | if . == [] then "" else max | f3 end)]];
    if $osv then "Aucune faille connue trouvée dans les bibliothèques interrogées." else "Base OSV en défaut : état des bibliothèques non établi." end),
  "### Contrôles", tableau(["Élément", "Méthode", "Résultat", "Détail"]; [$controles[] | [.element, .methode, .resultat, .detail]]; "Aucun contrôle."),
  "### Bases de connaissance interrogées", tableau(["Base", "Adresse", "Statut", "Détail"]; [$sources[] | [.nom, .url, .statut, .detail]]; "Aucune."),
  "## 3. Problèmes identifiés",
  ($sev[] as $s | "### \($s[:1] | ascii_upcase)\($s[1:])", tableau(["ID", "Élément", "Problème", "Références", "Preuve", "Risque"];
    [$constats[] | select(.severite == $s) | [.n, .element, .probleme, (.identifiants // [] | join(", ")), .preuve, .risque]]; "Aucun problème.")),
  "### Failles connues écartées", tableau(["Faille", "Élément", "Raison"]; [$ecartees[] | [.id, .element, .raison]]; "Aucune."),
  "## 4. Solutions proposées", tableau(["ID", "Sévérité", "Solution", "Effort (S/M/L)"]; [$constats[] | [.n, .severite, .solution, .effort]]; "Rien à corriger."),
  "### Propositions pour /factory:improve",
  ([$constats[] | select(.severite == "critique" or .severite == "majeure") | "- corriger : \(.solution | plat | gsub(" ; "; ", ") | sub("\\.+$"; "")) (\(.element), \(.n))"]
   | if . == [] then "Aucune : ni critique, ni majeure." else .[] end),
  "", "## 5. Limites", (if $limites == [] then "Aucune." else $limites[] | "- \(.)" end),
  "", "## Annexe : composants analysés",
  (if $tous == [] then "Aucun." else $tous | group_by(.ecosysteme)[] | "- \(.[0].ecosysteme) (\(length)) : \(map("\(.nom) \(.version)") | sort | join(", "))" end)
  ] | join("\n"))}
JQ
  mkdir -p .kabiri/reviews
  b=.kabiri/reviews/$(jq -r .date $INV)-$2-securite p=$b.md n=1
  while [ -e "$p" ]; do n=$((n + 1)); p=$b-$n.md; done
  jq -r .md "$T/rapport.json" >"$p"
  echo "RAPPORT: $p"
  jq -r '"VERDICT: \(.verdict)", "CONSTATS: \(.constats)", (.critiques[] | "CRITIQUE: " + .), (.limites[] | "LIMITE: " + .[:200])' "$T/rapport.json"
  niv=$(jq -r 'if .critiques != [] or .limites != [] then "alerte" else "info" end' "$T/rapport.json")
  suivi message "$niv" "revue de sécurité : $(jq -r '"\(.verdict) ; \(.constats)"' "$T/rapport.json") ; $p"
}

case "$#:${1:-}:${2:-}" in
  1:interroger:) interroger ;;
  2:verifier:composants | 2:verifier:code) verifier "$2" ;;
  4:rapport:*) rapport "$2" "$3" "$4" ;;
  *) erreur "$USAGE" ;;
esac
