#!/bin/bash
# Le Mac de l'utilisateur comme machine de la CI d'Alpaga, à côté de celles de GitHub (note
# devops-mac-local.md). À lancer par l'utilisateur lui-même, avec son `gh` (droits
# d'administration du dépôt) et son mot de passe macOS (sudo) :
#
#   outils/mac-local.sh installer [nombre de machines, 1 par défaut, 2 au plus]
#   outils/mac-local.sh relancer      après une mise à jour de ce script
#   outils/mac-local.sh pause | reprendre
#   outils/mac-local.sh retirer
#   outils/mac-local.sh etat
#
# installer et relancer mettent le Mac en pause le temps du travail, vérifient tout (garde,
# script de fin, runners en ligne chez GitHub), et ne lèvent la pause que si tout va bien.
# installer 2 sur un Mac qui a déjà une machine : remet la première à jour et ajoute la seconde.
#
# installer :
# 1. crée un compte macOS caché, « alpaga-ci », sans mot de passe connu, qui n'ouvre jamais de
#    session : les jobs tournent sous ce compte, pas sous le vôtre ;
# 2. y télécharge le runner officiel de GitHub (actions/runner, dernière version, empreinte
#    SHA-256 vérifiée), l'enregistre sur le dépôt SocialGouv-OpenSource/alpaga seulement, avec
#    l'étiquette « alpaga-mac » ;
# 3. pose une garde, à root, que le compte ne peut ni modifier ni désactiver (le dossier du
#    runner, son .env et le LaunchDaemon qui l'active sont à root) : avant chaque job, elle refuse
#    tout ce qui n'est pas la file de fusion, main, un tag, la nuit ou un lancement à la demande
#    (jamais une PR, donc jamais le code d'une PR venue d'un fork) ; après chaque job, elle vide
#    le dossier de travail ;
# 4. lance le runner au démarrage du Mac (LaunchDaemon), sans session ouverte ;
# 5. toutes les 2 min, depuis votre session (LaunchAgent, avec votre `gh`), écrit dans la
#    variable MAC_LOCAL du dépôt l'heure et le nombre de machines libres. Les workflows la lisent
#    (vars.MAC_LOCAL, sans secret). Trop ancienne (5 ou 10 min selon le workflow), ou sur batterie,
#    en pause ou trop chargé : ils prennent les Mac de GitHub. Occupé : ils attendent leur tour.
#    Pendant un job, sur secteur, il retient la veille du Mac (caffeinate), et la relâche avec le
#    job.
# Il ne change aucun réglage de votre Mac : à la fin, il propose ceux qui aident (veille), avec
# ce que chacun change.
# retirer : arrête le runner, le désenregistre de GitHub, supprime le LaunchDaemon, la garde et
# le compte « alpaga-ci » avec son dossier. Rien d'autre n'a été touché.
set -euo pipefail

DEPOT=SocialGouv-OpenSource/alpaga
COMPTE=alpaga-ci
DOSSIER=/Users/$COMPTE
ETIQUETTE=alpaga-mac
GARDE=/usr/local/libexec/alpaga-garde.sh
# Le runner n'accepte un hook que s'il finit par .sh.
FIN=/usr/local/libexec/alpaga-garde-fin.sh
PLIST=/Library/LaunchDaemons/fr.gouv.social.alpaga.runner
SIGNAL_DOSSIER="$HOME/Library/Application Support/alpaga-ci"
SIGNAL_PLIST="$HOME/Library/LaunchAgents/fr.gouv.social.alpaga.signal.plist"
CHEMIN=$DOSSIER/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin

action=${1:-}
nombre=${2:-1}
[[ "$nombre" =~ ^[12]$ ]] || { echo "1 ou 2 machines au plus." >&2; exit 2; }

jeton() { gh api -X POST "repos/$DEPOT/actions/runners/$1-token" -q .token; }

# La garde (avant chaque job) et le nettoyage (après), à root.
poser_garde() {
  sudo rm -f /usr/local/libexec/alpaga-garde.sh.fin
  echo "→ Garde des jobs ($GARDE, à root)"
  sudo mkdir -p "$(dirname "$GARDE")"
  sudo tee "$GARDE" >/dev/null <<'GARDE'
#!/bin/bash
# Avant chaque job (ACTIONS_RUNNER_HOOK_JOB_STARTED) : seulement le dépôt d'Alpaga, et seulement
# la file de fusion, main, un tag, la nuit ou un lancement à la demande.
case "$GITHUB_REPOSITORY:$GITHUB_EVENT_NAME:$GITHUB_REF" in
  SocialGouv-OpenSource/alpaga:merge_group:refs/heads/gh-readonly-queue/main/*) ;;
  SocialGouv-OpenSource/alpaga:push:refs/heads/main | SocialGouv-OpenSource/alpaga:push:refs/tags/v*) ;;
  SocialGouv-OpenSource/alpaga:schedule:refs/heads/main) ;;
  SocialGouv-OpenSource/alpaga:workflow_dispatch:refs/heads/main | SocialGouv-OpenSource/alpaga:workflow_dispatch:refs/tags/v*) ;;
  *) echo "Refusé sur ce Mac : $GITHUB_REPOSITORY, $GITHUB_EVENT_NAME, $GITHUB_REF." >&2; exit 1 ;;
esac
GARDE
  sudo tee "$FIN" >/dev/null <<'FIN'
#!/bin/bash
# Après chaque job : le dossier de travail vidé (les caches de Rust et npm des actions restent).
rm -rf "${GITHUB_WORKSPACE:?}"/* "${GITHUB_WORKSPACE:?}"/.[!.]* 2>/dev/null || true
FIN
  sudo chown root:wheel "$GARDE" "$FIN"
  sudo chmod 755 "$GARDE" "$FIN"
}

# Le .env d'un runner, à root : il active la garde (comme le LaunchDaemon).
ecrire_env() {
  local ici=$1
  sudo tee "$ici/.env" >/dev/null <<ENV
ACTIONS_RUNNER_HOOK_JOB_STARTED=$GARDE
ACTIONS_RUNNER_HOOK_JOB_COMPLETED=$FIN
PATH=$CHEMIN
ENV
}

# Le LaunchDaemon d'un runner, à root, qui porte aussi les variables des hooks. Il lance
# Runner.Listener en direct : run.sh recopie run-helper.sh dans le dossier du runner à chaque
# démarrage, et ce dossier est à root. launchd relance le runner s'il s'arrête (KeepAlive).
# ProcessType Standard, et non Background : « Background » cantonne le job aux cœurs économes, à la
# priorité 4, et un job ne peut pas en sortir. Mesuré le 23/12 : le binaire x86_64 a pris 1 h 04,
# contre moins de 30 min chez GitHub, et un même calcul était 6 à 37 fois plus lent. Nice 5 suffit
# à laisser passer d'abord ce que fait l'utilisateur.
lancer() {
  local n=$1 ici="$DOSSIER/runner-$1"
  sudo launchctl bootout system "$PLIST.$n.plist" 2>/dev/null || true
    sudo tee "$PLIST.$n.plist" >/dev/null <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>fr.gouv.social.alpaga.runner.$n</string>
  <key>UserName</key><string>$COMPTE</string>
  <key>WorkingDirectory</key><string>$ici</string>
  <key>ProgramArguments</key><array><string>$ici/bin/Runner.Listener</string><string>run</string><string>--startuptype</string><string>service</string></array>
  <key>EnvironmentVariables</key><dict>
    <key>ACTIONS_RUNNER_HOOK_JOB_STARTED</key><string>$GARDE</string>
    <key>ACTIONS_RUNNER_HOOK_JOB_COMPLETED</key><string>$FIN</string>
    <key>PATH</key><string>$CHEMIN</string>
    <key>HOME</key><string>$DOSSIER</string>
    <key>USER</key><string>$COMPTE</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ProcessType</key><string>Standard</string>
  <key>Nice</key><integer>5</integer>
  <key>StandardOutPath</key><string>$ici/runner.log</string>
  <key>StandardErrorPath</key><string>$ici/runner.log</string>
</dict></plist>
PL
    sudo launchctl bootstrap system "$PLIST.$n.plist"
}

# Le signal de disponibilité : signal.sh et le LaunchAgent de l'utilisateur qui le lance.
poser_signal() {
  echo "→ Signal de disponibilité (variable MAC_LOCAL du dépôt, toutes les 2 min)"
  mkdir -p "$SIGNAL_DOSSIER" "$(dirname "$SIGNAL_PLIST")"
  cat > "$SIGNAL_DOSSIER/signal.sh" <<'SIGNAL'
#!/bin/bash
# « <heure en secondes> <machines libres> <raison> » dans la variable MAC_LOCAL du dépôt
# d'Alpaga ; raison : libre, occupé, charge, batterie, hors-ligne, pause ou a-relancer. Avec le fichier « pause » à
# côté de ce script (outils/mac-local.sh pause), ou sans le script de fin de job au nom que le
# runner accepte (outils/mac-local.sh relancer), le Mac s'annonce sans machine libre : les
# workflows prennent les Mac de GitHub, et choix-mac en écrit la raison.
export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin
ici=$(cd "$(dirname "$0")" && pwd)
en_ligne=$(pgrep -u alpaga-ci -f Runner.Listener | wc -l | tr -d ' ')
occupes=$(pgrep -u alpaga-ci -f Runner.Worker | wc -l | tr -d ' ')
libres=$((en_ligne - occupes))
# Règle de charge de l'équipe : deux travaux lourds au plus sur le Mac, jobs de la CI compris.
# Les places prises par les sessions (lourd.sh, /tmp/alpaga-lourd/placeN tenue par un processus
# vivant) et les jobs en cours se partagent ces deux places ; et rien de nouveau si la charge
# dépasse deux fois le nombre de cœurs.
prises=0
for d in /tmp/alpaga-lourd/place*; do
  pid=$(cat "$d/pid" 2>/dev/null) || continue
  [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null && prises=$((prises + 1))
done
places=$((2 - prises - occupes))
# Pendant un job, et sur secteur seulement, le Mac ne s'endort pas : caffeinate -s ne vaut que sur
# secteur, et -w le lie au job, donc il s'arrête avec lui, même s'il plante. Aucun réglage changé.
# setsid : sans lui, launchd l'arrêterait à la fin de ce script.
for w in $(pgrep -u alpaga-ci -f Runner.Worker); do
  pgrep -u "$(id -u)" -f "caffeinate -s -w $w\$" >/dev/null ||
    /usr/bin/perl -MPOSIX -e 'fork and exit; setsid; exec @ARGV' /usr/bin/caffeinate -s -w "$w" >/dev/null 2>&1 </dev/null
done
secteur=$(/usr/bin/pmset -g batt | grep -c "'AC Power'")
charge=$(/usr/sbin/sysctl -n vm.loadavg | awk '{ print int($2) }')
coeurs=$(/usr/sbin/sysctl -n hw.ncpu)
if [ -e "$ici/pause" ]; then libres=0; raison=pause
elif [ ! -x /usr/local/libexec/alpaga-garde-fin.sh ]; then libres=0; raison=a-relancer
elif [ "$en_ligne" -eq 0 ]; then libres=0; raison=hors-ligne
elif [ "$libres" -le 0 ]; then libres=0; raison=occupé
elif [ "$secteur" -eq 0 ]; then libres=0; raison=batterie
elif [ "$places" -le 0 ] || [ "$charge" -ge $((2 * coeurs)) ]; then libres=0; raison=charge
else
  [ "$libres" -gt "$places" ] && libres=$places
  raison=libre
fi
gh variable set MAC_LOCAL -R SocialGouv-OpenSource/alpaga -b "$(date +%s) $libres $raison"
SIGNAL
  chmod 755 "$SIGNAL_DOSSIER/signal.sh"
  cat > "$SIGNAL_PLIST" <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>fr.gouv.social.alpaga.signal</string>
  <key>ProgramArguments</key><array><string>$SIGNAL_DOSSIER/signal.sh</string></array>
  <key>StartInterval</key><integer>120</integer>
  <key>RunAtLoad</key><true/>
  <key>StandardErrorPath</key><string>$SIGNAL_DOSSIER/signal.log</string>
</dict></plist>
PL
  launchctl bootout "gui/$(id -u)" "$SIGNAL_PLIST" 2>/dev/null || true
  launchctl bootstrap "gui/$(id -u)" "$SIGNAL_PLIST"
}

installer() {
  gh auth status >/dev/null || { echo "Il faut gh connecté au compte qui administre $DEPOT." >&2; exit 1; }
  sudo -v
  # Les commandes du compte se lancent depuis / : il ne peut pas entrer dans le dossier de
  # l'utilisateur (chmod 700), d'où ce script est lancé.
  cd /

  if ! id "$COMPTE" >/dev/null 2>&1; then
    echo "→ Compte macOS caché $COMPTE"
    sudo sysadminctl -addUser "$COMPTE" -fullName "Alpaga CI" -shell /bin/zsh \
      -password "$(openssl rand -base64 32)" -home "$DOSSIER" >/dev/null
    sudo createhomedir -c -u "$COMPTE" >/dev/null
    sudo dscl . create "/Users/$COMPTE" IsHidden 1
  fi
  # Le dossier du compte : lisible par vous (groupe staff, pour `etat`), jamais l'inverse.
  sudo chmod 750 "$DOSSIER"

  # Rust pour ce compte (les actions de la CI choisissent ensuite la version et les cibles) ; Node,
  # lui, est posé par actions/setup-node dans le cache d'outils du runner. Xcode est celui du Mac.
  if ! sudo -u "$COMPTE" test -x "$DOSSIER/.cargo/bin/rustup"; then
    echo "→ rustup pour $COMPTE"
    sudo -u "$COMPTE" -H bash -c 'curl --proto =https --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path' >/dev/null
  fi

  mkdir -p "$SIGNAL_DOSSIER"
  touch "$SIGNAL_DOSSIER/pause"
  poser_garde

  echo "→ Runner officiel de GitHub"
  version=$(gh api repos/actions/runner/releases/latest -q .tag_name)
  fichier="actions-runner-osx-arm64-${version#v}.tar.gz"
  empreinte=$(gh api repos/actions/runner/releases/latest -q ".assets[] | select(.name == \"$fichier\") | .digest" | sed 's/^sha256://')
  [ -n "$empreinte" ] || { echo "Empreinte de $fichier introuvable." >&2; exit 1; }
  # Hors du dossier temporaire de l'utilisateur, que le compte ne peut pas lire.
  depot_archive=$(mktemp -d /tmp/alpaga-runner.XXXXXX)
  chmod 755 "$depot_archive"
  archive=$depot_archive/$fichier
  curl --proto '=https' -fsSL -o "$archive" "https://github.com/actions/runner/releases/download/$version/$fichier"
  echo "$empreinte  $archive" | shasum -a 256 -c -
  chmod 644 "$archive"

  for n in $(seq 1 "$nombre"); do
    ici="$DOSSIER/runner-$n"
    if [ -e "$ici/.runner" ]; then
      echo "→ runner-$n déjà installé : .env et LaunchDaemon remis à jour"
      ecrire_env "$ici"
      lancer "$n"
      continue
    fi
    sudo -u "$COMPTE" mkdir -p "$ici"
    sudo -u "$COMPTE" tar -xzf "$archive" -C "$ici"
    sudo -u "$COMPTE" bash -c "cd '$ici' && ./config.sh --unattended --replace \
      --url 'https://github.com/$DEPOT' --token '$(jeton registration)' \
      --name '$(scutil --get LocalHostName)-$n' --labels '$ETIQUETTE' --work _travail --disableupdate"
    # Ce qui active la garde, hors de portée des jobs : le dossier du runner (programmes, run.sh,
    # .env, identifiants) passe à root ; le compte n'y écrit plus que ses journaux et son dossier
    # de travail. Les mêmes variables sont aussi dans le LaunchDaemon, à root.
    ecrire_env "$ici"
    sudo -u "$COMPTE" mkdir -p "$ici/_diag" "$ici/_travail"
    sudo chown -R root:staff "$ici"
    sudo chmod -R go-w "$ici"
    sudo chmod 640 "$ici/.credentials" "$ici/.credentials_rsaparams" 2>/dev/null || true
    sudo chown -R "$COMPTE" "$ici/_diag" "$ici/_travail"
    sudo touch "$ici/runner.log"
    sudo chown "$COMPTE" "$ici/runner.log"
    lancer "$n"
  done
  rm -rf "$depot_archive"

  poser_signal
  verifier_puis_reprendre

  echo "Installé et vérifié : $nombre machine(s) « $ETIQUETTE » sous le compte $COMPTE, pause levée. Retirer : outils/mac-local.sh retirer"
  conseils
}

# Réglages du Mac qui aident, proposés et jamais appliqués par ce script.
conseils() {
  cat <<'CONSEILS'

Réglages proposés (à vous de choisir ; aucun n'a été appliqué) :
- Pas de veille sur secteur, écran éteint au bout de 10 min : les jobs ne s'arrêtent pas en
  cours, et le Mac reste disponible capot ouvert. Capot fermé sans écran externe, il dort quand
  même, et les jobs passent chez GitHub dans les 5 min.
    sudo pmset -c sleep 0 displaysleep 10      (revenir : sudo pmset -c sleep 1)
- Votre dossier fermé aux autres comptes du Mac, dont alpaga-ci :
    chmod 700 "$HOME"                          (revenir : chmod 755 "$HOME")
CONSEILS
  ls -ld "$HOME" | grep -q '^drwx------' && echo "  (déjà fait pour votre dossier)"
  return 0
}

retirer() {
  sudo -v
  cd /
  for p in "$PLIST".*.plist; do
    [ -e "$p" ] || continue
    sudo launchctl bootout system "$p" 2>/dev/null || true
    sudo rm -f "$p"
  done
  # Désenregistrés par l'API de GitHub : le dossier du runner est à root, et config.sh remove ne
  # peut plus y effacer ses identifiants (il le fait avant de les retirer du serveur).
  hote=$(scutil --get LocalHostName)
  gh api "repos/$DEPOT/actions/runners" -q ".runners[] | select(.name | startswith(\"$hote-\")) | .id" |
    while read -r id; do gh api -X DELETE "repos/$DEPOT/actions/runners/$id" && echo "Runner $id désenregistré."; done
  launchctl bootout "gui/$(id -u)" "$SIGNAL_PLIST" 2>/dev/null || true
  pkill -u "$(id -u)" -f "caffeinate -s -w [0-9]+$" 2>/dev/null || true
  rm -rf "$SIGNAL_PLIST" "$SIGNAL_DOSSIER"
  gh variable delete MAC_LOCAL -R "$DEPOT" 2>/dev/null || true
  sudo rm -f "$GARDE" "$FIN" /usr/local/libexec/alpaga-garde.sh.fin
  if id "$COMPTE" >/dev/null 2>&1; then sudo sysadminctl -deleteUser "$COMPTE" >/dev/null; fi
  sudo rm -rf "$DOSSIER"
  echo "Retiré : runner, LaunchDaemon, garde, signal (LaunchAgent et variable MAC_LOCAL) et compte $COMPTE."
}

etat() {
  gh api "repos/$DEPOT/actions/runners" -q '.runners[] | "\(.name) \(.status) occupé=\(.busy) \([.labels[].name] | join(","))"'
  for ici in "$DOSSIER"/runner-*; do
    n=${ici##*-}
    active=oui
    [ "$(stat -f %Su "$GARDE" 2>/dev/null)" = root ] || active="non (garde absente ou pas à root)"
    [ "$(stat -f %Su "$ici" 2>/dev/null)" = root ] || active="non (dossier du runner pas à root)"
    grep -qx "ACTIONS_RUNNER_HOOK_JOB_STARTED=$GARDE" "$ici/.env" 2>/dev/null || active="non (.env sans la garde)"
    grep -q "<string>$GARDE</string>" "$PLIST.$n.plist" 2>/dev/null || active="non (LaunchDaemon sans la garde)"
    echo "runner-$n : garde active : $active"
  done 2>/dev/null
  if pgrep -u "$(id -u)" -f "caffeinate -s -w [0-9]+$" >/dev/null; then
    echo "Veille : retenue pendant le job en cours (sur secteur seulement)."
  else
    echo "Veille : pas retenue, le Mac s'endort selon ses réglages."
  fi
  # Le signal, et ce qu'il devrait dire au vu du runner : tout écart est une ALERTE, car
  # choix-mac envoie alors les jobs chez GitHub sans que rien ne casse.
  local signal heure libres raison age gh_libres alertes=0
  signal=$(gh variable get MAC_LOCAL -R "$DEPOT" 2>/dev/null || true)
  read -r heure libres raison <<< "${signal:-0 0 absent}"
  [[ "$heure" =~ ^[0-9]+$ ]] || heure=0
  age=$(( $(date +%s) - heure ))
  gh_libres=$(gh api "repos/$DEPOT/actions/runners" \
    -q "[.runners[] | select(.status == \"online\" and .busy == false and ([.labels[].name] | index(\"$ETIQUETTE\")))] | length")
  echo "MAC_LOCAL : « ${signal:-absente} », il y a ${age} s : ${libres:-0} machine(s) libre(s) annoncée(s) (${raison:-sans raison}) ; GitHub en voit $gh_libres en ligne et libre(s)."
  alerte() { echo "ALERTE : $*"; alertes=$((alertes + 1)); }
  if [ -e "$SIGNAL_DOSSIER/pause" ]; then
    alerte "en pause, tous les jobs Mac partent chez GitHub. Lever : outils/mac-local.sh relancer (vérifie, puis lève la pause si tout va bien)"
  fi
  local probleme
  while IFS= read -r probleme; do
    [ -n "$probleme" ] && alerte "$probleme : outils/mac-local.sh relancer"
  done <<< "$(verifier)"
  if [ -z "$signal" ]; then
    alerte "pas de variable MAC_LOCAL : l'agent du signal n'a jamais tourné"
  elif [ "$age" -ge 300 ]; then
    alerte "signal périmé (${age} s) : l'agent ne tourne pas (launchctl list | grep alpaga), ou le Mac dormait"
  elif [ "${libres:-0}" -ne "$gh_libres" ] && [ "$raison" != pause ] && [ "$raison" != a-relancer ] && [ "$raison" != charge ] && [ "$raison" != batterie ]; then
    alerte "écart : le signal annonce ${libres:-0} machine(s) libre(s), GitHub en voit $gh_libres"
  fi
  [ "$alertes" -eq 0 ] && echo "Cohérent : choix-mac enverra les jobs admis sur ce Mac quand il est libre."
  return 0
}

# verifier : ce que le runner doit trouver pour qu'un job réussisse ; une ligne par problème,
# rien si tout va bien. Utilisé par relancer (qui ne lève la pause que si c'est vide) et etat.
verifier() {
  local f p n ici attendus en_ligne
  for p in "$PLIST".*.plist; do
    [ -e "$p" ] && grep -A1 "<key>ProcessType</key>" "$p" | grep -q "<string>Background</string>" &&
      echo "$(basename "$p" .plist) : jobs cantonnés aux cœurs économes (ProcessType Background)"
  done
  for f in "$GARDE" "$FIN"; do
    case "$f" in *.sh) ;; *) echo "$f : le runner refuse un hook qui ne finit pas par .sh" ;; esac
    [ -x "$f" ] || { echo "$f absent ou non exécutable"; continue; }
    [ "$(stat -f %Su:%Sg "$f")" = root:wheel ] || echo "$f n'appartient pas à root:wheel"
  done
  [ -e "$GARDE.fin" ] && echo "l'ancien $GARDE.fin est encore là"
  if [ -x "$GARDE" ]; then
    GITHUB_REPOSITORY=$DEPOT GITHUB_EVENT_NAME=merge_group GITHUB_REF=refs/heads/gh-readonly-queue/main/essai \
      "$GARDE" 2>/dev/null || echo "la garde refuse la file de fusion"
    GITHUB_REPOSITORY=$DEPOT GITHUB_EVENT_NAME=pull_request GITHUB_REF=refs/pull/1/merge \
      "$GARDE" 2>/dev/null && echo "la garde accepte une PR"
  fi
  attendus=0
  for p in "$PLIST".*.plist; do
    [ -e "$p" ] || continue
    attendus=$((attendus + 1))
    n=${p%.plist}; n=${n##*.}; ici="$DOSSIER/runner-$n"
    grep -qx "ACTIONS_RUNNER_HOOK_JOB_STARTED=$GARDE" "$ici/.env" 2>/dev/null || echo "runner-$n : .env sans la garde"
    grep -qx "ACTIONS_RUNNER_HOOK_JOB_COMPLETED=$FIN" "$ici/.env" 2>/dev/null || echo "runner-$n : .env sans le script de fin $FIN"
    grep -q "<string>$GARDE</string>" "$p" || echo "runner-$n : LaunchDaemon sans la garde"
    grep -q "<string>$FIN</string>" "$p" || echo "runner-$n : LaunchDaemon sans le script de fin $FIN"
  done
  [ "$attendus" -ge 1 ] || { echo "aucun runner installé (outils/mac-local.sh installer)"; return 0; }
  en_ligne=$(pgrep -u "$COMPTE" -f Runner.Listener | wc -l | tr -d ' ')
  [ "$en_ligne" -ge "$attendus" ] || echo "$en_ligne Runner.Listener lancé(s) pour $attendus runner(s)"
  en_ligne=$(gh api "repos/$DEPOT/actions/runners" \
    -q "[.runners[] | select(.status == \"online\" and ([.labels[].name] | index(\"$ETIQUETTE\")))] | length")
  [ "$en_ligne" -ge "$attendus" ] || echo "GitHub voit $en_ligne runner(s) « $ETIQUETTE » en ligne pour $attendus installé(s)"
  return 0
}

# relancer : réécrit la garde, le script de fin, le .env, le LaunchDaemon des runners déjà
# installés et le signal, les recharge, puis vérifie le tout : la pause n'est levée que si
# tout va bien ; sinon elle reste, avec la raison.
relancer() {
  sudo -v
  if pgrep -u "$COMPTE" -f Runner.Worker >/dev/null; then echo "→ Un job tourne sur ce Mac : il est interrompu, à relancer chez GitHub."; fi
  cd /
  touch "$SIGNAL_DOSSIER/pause"
  poser_garde
  for p in "$PLIST".*.plist; do
    [ -e "$p" ] || continue
    n=${p%.plist}; n=${n##*.}
    ecrire_env "$DOSSIER/runner-$n"
    lancer "$n"
  done
  poser_signal
  verifier_puis_reprendre
  echo "Relancé et vérifié : pause levée, MAC_LOCAL « $(gh variable get MAC_LOCAL -R "$DEPOT") »."
}

# Attend que tout soit en place (jusqu'à 90 s, le temps que les runners se reconnectent à
# GitHub), puis lève la pause ; sinon la laisse, dit pourquoi et sort en erreur.
verifier_puis_reprendre() {
  echo "→ Vérification (jusqu'à 90 s, le temps que les runners se reconnectent à GitHub)"
  local problemes essai
  for essai in 1 2 3 4 5 6; do
    sleep 15
    problemes=$(verifier)
    [ -z "$problemes" ] && break
  done
  if [ -n "$problemes" ]; then
    echo "La pause reste : les jobs Mac partent chez GitHub. Ce qui ne va pas :"
    echo "$problemes" | sed 's/^/  - /'
    "$SIGNAL_DOSSIER/signal.sh"
    exit 1
  fi
  rm -f "$SIGNAL_DOSSIER/pause"
  "$SIGNAL_DOSSIER/signal.sh"
}

# pause : le Mac s'annonce sans machine libre (MAC_LOCAL « <heure> 0 ») ; tout part chez GitHub,
# le runner reste installé. reprendre : l'inverse. Sans sudo.
pause() {
  touch "$SIGNAL_DOSSIER/pause"
  "$SIGNAL_DOSSIER/signal.sh"
  echo "En pause : les jobs Mac partent chez GitHub. Reprendre : outils/mac-local.sh reprendre"
}
reprendre() {
  rm -f "$SIGNAL_DOSSIER/pause"
  "$SIGNAL_DOSSIER/signal.sh"
  echo "Repris : les jobs Mac viennent sur ce Mac quand il est libre."
}

case "$action" in
  installer) installer ;;
  pause) pause ;;
  reprendre) reprendre ;;
  relancer) relancer ;;
  retirer) retirer ;;
  etat) etat ;;
  *) echo "usage : outils/mac-local.sh installer [1|2] | relancer | pause | reprendre | retirer | etat" >&2; exit 2 ;;
esac
