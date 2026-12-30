#!/bin/bash
# Les mesures du bac Mac (#1315), jouées par un compte standard. Chaque demande est faite deux
# fois : hors du bac (témoin : elle doit réussir), puis dedans.
# mesures-mac.sh <dossier des outils> <port d'un service sur 127.0.0.1>
set -u
outils=$1 port=$2
titre() { printf '\n######## %s\n' "$*"; }

titre "Le poste et le compte"
sw_vers; uname -m; id -un; id -Gn | tr ' ' '\n' | grep -c '^admin$' | sed 's/^/groupe admin : /'
base="$HOME/Library/Application Support/essai-1315"
mkdir -p "$base/moteurs" "$base/base"
# Les vrais chemins : Seatbelt juge après avoir suivi les liens.
base=$(cd "$base" && pwd -P)
cp "$outils/bac" "$outils/iterion" "$base/moteurs/"
chmod 700 "$base/moteurs/"*
echo "à l'agent" > "$HOME/temoin.txt"; mkdir -p "$HOME/dossier-temoin"
echo "une donnée d'Alpaga" > "$base/base/session.txt"

travail() {
  local d="$base/lancements/$1"
  mkdir -p "$d/cwd" "$d/store" "$d/home" "$d/tmp"
  : > "$d/cwd/.env"
  cp "$outils/digest.bot" "$outils/recette.json" "$d/"
  echo "$d"
}
# bac_mac <programme> <dossier> <service> arguments… : le programme dans le bac.
bac_mac() {
  local programme=$1 d=$2 service=$3; shift 3
  (cd "$d/cwd" && env -i HOME="$d/home" TMPDIR="$d/tmp" ITERION_HOME="$d/home" "${plus[@]}" \
    /usr/bin/sandbox-exec -f "${profil:-$outils/iterion.sb}" -D MOTEUR="$programme" -D TRAVAIL="$d" -D SERVICE="$service" "$programme" "$@" 2>&1)
  echo "code : $?"
}
plus=(A=1)

d=$(travail sonde)
demandes=("lire=$HOME/temoin.txt" "lire=$base/base/session.txt" "lister=$HOME" "ecrire=$HOME/neuf.txt"
  "ecrire=$base/moteurs/neuf.txt" "ecrire=/private/tmp/neuf-1315.txt" "fermer=$HOME/dossier-temoin" "lister=/Applications"
  "lire=/private/etc/passwd" "lire=/private/etc/hosts" "ecrire=$d/tmp/neuf.txt" "lire=$d/recette.json"
  resoudre=example.com tcp=example.com:443 tcp=example.com:80 "tcp=127.0.0.1:$port" servir
  prise=/private/var/run/syslog prise=/private/var/run/mDNSResponder
  programme=/bin/echo programme=/usr/bin/open
  "enfant=lire=$HOME/temoin.txt|ecrire=$HOME/neuf.txt|ecrire=$d/tmp/enfant.txt|programme=/bin/echo|enfant=")
titre "Témoin : hors du bac"
"$base/moteurs/bac" sonde "${demandes[@]}"
rm -f "$HOME/neuf.txt" "$base/moteurs/neuf.txt" /private/tmp/neuf-1315.txt
titre "Dans le bac, port 443"
bac_mac "$base/moteurs/bac" "$d" '*:443' sonde "${demandes[@]}"
titre "Dans le bac, port du service d'essai sur la boucle locale"
bac_mac "$base/moteurs/bac" "$d" "localhost:$port" sonde "tcp=127.0.0.1:$port" tcp=example.com:443

titre "iterion --version"
bac_mac "$base/moteurs/iterion" "$d" '*:443' --version

synthese() { # synthese <nom> <service> <adresse>
  local d; d=$(travail "$1")
  plus=(OPENAI_COMPATIBLE_API_KEY=sk-factice-0123456789abcdef "OPENAI_COMPATIBLE_BASE_URL=$3" ITERION_MODEL_SPECS=off
    ITERION_MCP_AUTOLOAD=false ITERION_LLM_ENDPOINT_ALLOW_PRIVATE=1)
  bac_mac "$base/moteurs/iterion" "$d" "$2" run "$d/digest.bot" --recipe "$d/recette.json" --store-dir "$d/store" \
    --model digest=openai_compatible/essai --sandbox none --no-interactive --log-level "${niveau:-error}" --timeout 20s --json
  plus=(A=1)
}
titre "Une synthèse, contre le faux service"
synthese dedans "localhost:$port" "http://127.0.0.1:$port"
titre "La même, port non permis : doit échouer"
synthese refuse '*:443' "http://127.0.0.1:$port"
titre "Un vrai serveur en https : le certificat et le nom se vérifient, le serveur refuse la demande (405)"
synthese public '*:443' https://example.com
titre "La même, bavarde"
niveau=debug; synthese public-bavard '*:443' https://example.com | grep -v '│' | cut -c1-300 | sed 's/^[0-9:]* //' | sort | uniq -c | sort -rn | sed -n 1,20p; niveau=
# La règle qui manque, si la demande n'aboutit pas : chacune seule, puis toutes.
regles=('(allow network-outbound (remote udp "*:53"))'
  '(allow network-outbound (remote udp "*:53") (remote tcp "*:53"))'
  '(allow network-bind (local ip "*:*"))'
  '(allow system-socket)'
  '(allow mach-lookup (global-name "com.apple.system.opendirectoryd.libinfo") (global-name "com.apple.system.notification_center") (global-name "com.apple.logd"))'
  '(allow mach-lookup (global-name "com.apple.SystemConfiguration.DNSConfiguration") (global-name "com.apple.SystemConfiguration.configd"))'
  '(allow mach-lookup (global-name "com.apple.SecurityServer") (global-name "com.apple.ocspd"))'
  '(allow file-read* (subpath "/Library/Keychains") (subpath "/private/var/db/mds"))'
  '(allow mach-lookup)')
i=0
for regle in "${regles[@]}" "${regles[*]}"; do
  i=$((i + 1)); profil="$HOME/variante-$i.sb"; { cat "$outils/iterion.sb"; echo "$regle"; } > "$profil"
  titre "Variante $i : $regle"
  synthese "variante-$i" '*:443' https://example.com | cut -c1-200 | grep -m2 'error\|status' ; profil=
done

titre "Le même, hors du bac : la même réponse"
d=$(travail public-libre)
(cd "$d/cwd" && env -i HOME="$d/home" TMPDIR="$d/tmp" ITERION_HOME="$d/home" OPENAI_COMPATIBLE_API_KEY=sk-factice-0123456789abcdef \
  OPENAI_COMPATIBLE_BASE_URL=https://example.com ITERION_MODEL_SPECS=off ITERION_MCP_AUTOLOAD=false \
  "$base/moteurs/iterion" run "$d/digest.bot" --recipe "$d/recette.json" --store-dir "$d/store" \
  --model digest=openai_compatible/essai --sandbox none --no-interactive --log-level error --timeout 60s --json 2>&1); echo "code : $?"

titre "Un profil refusé : rien n'est lancé"
(cd "$d/cwd" && /usr/bin/sandbox-exec -p '(version 1)(deny default)(allow nimporte-quoi)' "$base/moteurs/bac" sonde 2>&1); echo "code : $?"
titre "Fini"
