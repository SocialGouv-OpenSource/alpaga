#!/bin/bash
# Le Mac de l'utilisateur comme machine de la CI d'Alpaga, à côté de celles de GitHub (note
# devops-mac-local.md). À lancer par l'utilisateur lui-même, avec son `gh` (droits
# d'administration du dépôt) et son mot de passe macOS (sudo) :
#
#   outils/mac-local.sh installer [nombre de machines, 1 par défaut, 2 au plus]
#   outils/mac-local.sh retirer
#   outils/mac-local.sh etat
#
# installer :
# 1. crée un compte macOS caché, « alpaga-ci », sans mot de passe connu, qui n'ouvre jamais de
#    session : les jobs tournent sous ce compte, pas sous le vôtre ;
# 2. y télécharge le runner officiel de GitHub (actions/runner, dernière version, empreinte
#    SHA-256 vérifiée), l'enregistre sur le dépôt SocialGouv-OpenSource/alpaga seulement, avec
#    l'étiquette « alpaga-mac » ;
# 3. pose une garde, à root, que le compte ne peut pas modifier : avant chaque job, elle refuse
#    tout ce qui n'est pas la file de fusion, main, un tag, la nuit ou un lancement à la demande
#    (jamais une PR, donc jamais le code d'une PR venue d'un fork) ; après chaque job, elle vide
#    le dossier de travail ;
# 4. lance le runner au démarrage du Mac (LaunchDaemon), sans session ouverte. Mac en veille ou
#    éteint : le runner est hors ligne, et les workflows prennent les Mac de GitHub.
# retirer : arrête le runner, le désenregistre de GitHub, supprime le LaunchDaemon, la garde et
# le compte « alpaga-ci » avec son dossier. Rien d'autre n'a été touché.
set -euo pipefail

DEPOT=SocialGouv-OpenSource/alpaga
COMPTE=alpaga-ci
DOSSIER=/Users/$COMPTE
ETIQUETTE=alpaga-mac
GARDE=/usr/local/libexec/alpaga-garde.sh
PLIST=/Library/LaunchDaemons/fr.gouv.social.alpaga.runner

action=${1:-}
nombre=${2:-1}
[[ "$nombre" =~ ^[12]$ ]] || { echo "1 ou 2 machines au plus." >&2; exit 2; }

jeton() { gh api -X POST "repos/$DEPOT/actions/runners/$1-token" -q .token; }

installer() {
  gh auth status >/dev/null || { echo "Il faut gh connecté au compte qui administre $DEPOT." >&2; exit 1; }
  sudo -v

  if ! id "$COMPTE" >/dev/null 2>&1; then
    echo "→ Compte macOS caché $COMPTE"
    sudo sysadminctl -addUser "$COMPTE" -fullName "Alpaga CI" -shell /bin/zsh \
      -password "$(openssl rand -base64 32)" -home "$DOSSIER" >/dev/null
    sudo createhomedir -c -u "$COMPTE" >/dev/null
    sudo dscl . create "/Users/$COMPTE" IsHidden 1
  fi
  sudo chmod 700 "$DOSSIER"

  # Rust pour ce compte (les actions de la CI choisissent ensuite la version et les cibles) ; Node,
  # lui, est posé par actions/setup-node dans le cache d'outils du runner. Xcode est celui du Mac.
  # Les commandes du compte se lancent depuis / : il ne peut pas entrer dans le dossier de
  # l'utilisateur (chmod 700), d'où ce script est lancé.
  cd /
  if ! sudo -u "$COMPTE" test -x "$DOSSIER/.cargo/bin/rustup"; then
    echo "→ rustup pour $COMPTE"
    sudo -u "$COMPTE" -H bash -c 'curl --proto =https --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path' >/dev/null
  fi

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
  sudo tee "$GARDE.fin" >/dev/null <<'FIN'
#!/bin/bash
# Après chaque job : le dossier de travail vidé (les caches de Rust et npm des actions restent).
rm -rf "${GITHUB_WORKSPACE:?}"/* "${GITHUB_WORKSPACE:?}"/.[!.]* 2>/dev/null || true
FIN
  sudo chown root:wheel "$GARDE" "$GARDE.fin"
  sudo chmod 755 "$GARDE" "$GARDE.fin"

  echo "→ Runner officiel de GitHub"
  version=$(gh api repos/actions/runner/releases/latest -q .tag_name)
  fichier="actions-runner-osx-arm64-${version#v}.tar.gz"
  empreinte=$(gh api repos/actions/runner/releases/latest -q ".assets[] | select(.name == \"$fichier\") | .digest" | sed 's/^sha256://')
  [ -n "$empreinte" ] || { echo "Empreinte de $fichier introuvable." >&2; exit 1; }
  # Hors du dossier temporaire de l'utilisateur, que le compte ne peut pas lire.
  depot_archive=$(mktemp -d /tmp/alpaga-runner.XXXXXX)
  chmod 755 "$depot_archive"
  archive=$depot_archive/$fichier
  curl -fsSL -o "$archive" "https://github.com/actions/runner/releases/download/$version/$fichier"
  echo "$empreinte  $archive" | shasum -a 256 -c -
  chmod 644 "$archive"

  for n in $(seq 1 "$nombre"); do
    ici="$DOSSIER/runner-$n"
    sudo -u "$COMPTE" mkdir -p "$ici"
    sudo -u "$COMPTE" tar -xzf "$archive" -C "$ici"
    sudo -u "$COMPTE" tee "$ici/.env" >/dev/null <<ENV
ACTIONS_RUNNER_HOOK_JOB_STARTED=$GARDE
ACTIONS_RUNNER_HOOK_JOB_COMPLETED=$GARDE.fin
PATH=$DOSSIER/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
ENV
    sudo -u "$COMPTE" bash -c "cd '$ici' && ./config.sh --unattended --replace \
      --url 'https://github.com/$DEPOT' --token '$(jeton registration)' \
      --name '$(scutil --get LocalHostName)-$n' --labels '$ETIQUETTE' --work _travail --disableupdate"
    sudo tee "$PLIST.$n.plist" >/dev/null <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>fr.gouv.social.alpaga.runner.$n</string>
  <key>UserName</key><string>$COMPTE</string>
  <key>WorkingDirectory</key><string>$ici</string>
  <key>ProgramArguments</key><array><string>$ici/run.sh</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ProcessType</key><string>Background</string>
  <key>Nice</key><integer>5</integer>
  <key>StandardOutPath</key><string>$ici/runner.log</string>
  <key>StandardErrorPath</key><string>$ici/runner.log</string>
</dict></plist>
PL
    sudo launchctl bootstrap system "$PLIST.$n.plist"
  done
  rm -rf "$depot_archive"
  echo "Installé : $nombre machine(s) « $ETIQUETTE » sous le compte $COMPTE. Retirer : outils/mac-local.sh retirer"
}

retirer() {
  sudo -v
  cd /
  for p in "$PLIST".*.plist; do
    [ -e "$p" ] || continue
    sudo launchctl bootout system "$p" 2>/dev/null || true
    sudo rm -f "$p"
  done
  for ici in "$DOSSIER"/runner-*; do
    [ -d "$ici" ] || continue
    sudo -u "$COMPTE" bash -c "cd '$ici' && ./config.sh remove --token '$(jeton remove)'" || true
  done
  sudo rm -f "$GARDE" "$GARDE.fin"
  if id "$COMPTE" >/dev/null 2>&1; then sudo sysadminctl -deleteUser "$COMPTE" >/dev/null; fi
  sudo rm -rf "$DOSSIER"
  echo "Retiré : runner, LaunchDaemon, garde et compte $COMPTE."
}

etat() {
  gh api "repos/$DEPOT/actions/runners" -q '.runners[] | "\(.name) \(.status) occupé=\(.busy) \([.labels[].name] | join(","))"'
}

case "$action" in
  installer) installer ;;
  retirer) retirer ;;
  etat) etat ;;
  *) echo "usage : outils/mac-local.sh installer [1|2] | retirer | etat" >&2; exit 2 ;;
esac
