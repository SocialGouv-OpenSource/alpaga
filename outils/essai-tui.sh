#!/bin/bash
# Branche jetable : répéter un essai de la TUI dans plusieurs conditions, et compter.
set -uo pipefail
J=$(mktemp -d)
essai() { # <fichier d'essai> <arguments…>
  local quoi=$1; shift
  cargo test --manifest-path tui/Cargo.toml --locked -p alpaga-tui --test "$quoi" -- --nocapture "$@"
}
compter() { # <condition> <fois> <commande…>
  local nom=$1 fois=$2 rouges=0; shift 2
  for i in $(seq "$fois"); do
    if ! "$@" >"$J/$nom-$i.log" 2>&1; then
      rouges=$((rouges + 1))
      [ "$rouges" -le 2 ] && { echo "--- $nom, échec au passage $i"; grep -E "MESURE|panicked|déjà chargée|attente trop|backfill|remontée" "$J/$nom-$i.log" | cut -c1-420 | tail -40; }
    fi
  done
  echo "COMPTE $nom : $rouges échec(s) sur $fois"
}

case $1 in
  connexion)
    echo "limite : $(ulimit -n) ; processeurs : $(nproc) ; $(df -h /tmp | tail -1)"
    cat /sys/devices/system/clocksource/clocksource0/current_clocksource
    compter telle-quelle 200 essai connexion
    grep -h "MESURE fin" "$J"/telle-quelle-*.log | sort | uniq -c | sort -rn | head -5
    # L'écart entre les heures prises par les trois essais d'un même passage.
    python3 - "$J" <<'PY'
import glob, re, sys
ecarts = []
for f in glob.glob(sys.argv[1] + "/telle-quelle-*.log"):
    h = sorted(int(x) for x in re.findall(r"MESURE dossier (\d+)", open(f, errors="replace").read()))
    ecarts += [b - a for a, b in zip(h, h[1:])]
ecarts.sort()
print("ECARTS", len(ecarts), "en ns, les plus petits :", ecarts[:12], "médian", ecarts[len(ecarts) // 2] if ecarts else None)
print("ECARTS nuls :", sum(e == 0 for e in ecarts), "; sous 1 µs :", sum(e < 1000 for e in ecarts), "; sous 10 µs :", sum(e < 10000 for e in ecarts))
PY
    ESSAI_MEME_NOM=1 compter meme-nom 20 essai connexion
    limite() { (ulimit -n "$1"; shift; "$@"); }
    compter peu-de-fichiers 5 limite 64 essai connexion
    ;;
  trouve)
    export RUST_LOG=alpaga_moteur=info,matrix_sdk::event_cache=debug,matrix_sdk::latest_events=debug
    passage() {
      outils/synapse-essai.sh demarrer "$J/essai.env" || { echo "MESURE Synapse ne démarre pas"; return 1; }
      # shellcheck disable=SC1091
      (source "$J/essai.env" && essai synapse --ignored --test-threads=1 "$@")
    }
    comme_la_ci() { passage reel_canal reel_liste reel_mentionner reel_message_trouve; }
    compter comme-la-ci 10 comme_la_ci
    ESSAI_ATTENTE_0=45 compter attente-avant-d-ouvrir 4 passage reel_message_trouve
    ESSAI_ATTENTE_1=45 compter attente-canal-ouvert 6 passage reel_message_trouve
    export ESSAI_SANS_REMONTEE=1
    ESSAI_ATTENTE_1=45 compter attente-sans-remontee 6 passage reel_message_trouve
    compter ci-sans-remontee 6 comme_la_ci
    echo "--- un passage de chaque, en entier"
    for f in comme-la-ci-1 attente-canal-ouvert-1 attente-sans-remontee-1; do
      echo "== $f"; grep -E "MESURE|remontée|backfill" "$J/$f.log" | cut -c1-260 | head -60
    done
    outils/synapse-essai.sh arreter
    ;;
esac
exit 0
