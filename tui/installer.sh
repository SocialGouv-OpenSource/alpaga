#!/bin/sh
# Installe alpaga-tui, Alpaga dans le terminal, depuis la dernière version publiée (#760) :
#
#   curl -fsSL https://raw.githubusercontent.com/SocialGouv-OpenSource/alpaga/main/tui/installer.sh | sh
#
# Pour les Mac Apple Silicon et pour Linux x86-64. Le binaire va dans ~/.local/bin, ou dans le
# dossier donné par ALPAGA_TUI_DOSSIER. Relancer le script met alpaga-tui à jour. Téléchargé par
# curl, le binaire n'a pas la marque de quarantaine : macOS le lance sans avertissement.
set -eu

DEPOT=https://github.com/SocialGouv-OpenSource/alpaga
case "$(uname -s) $(uname -m)" in
  "Darwin arm64") fichier=alpaga-tui-macos-arm64 ;;
  "Linux x86_64") fichier=alpaga-tui-linux-x64 ;;
  *)
    echo "alpaga-tui existe pour les Mac Apple Silicon et pour Linux x86-64, pas pour ce système ($(uname -s) $(uname -m))." >&2
    exit 1
    ;;
esac

dossier=${ALPAGA_TUI_DOSSIER:-$HOME/.local/bin}
mkdir -p "$dossier"
# Dans le dossier d'arrivée : le déplacement final remplace l'ancien binaire d'un coup.
temporaire=$(mktemp "$dossier/.alpaga-tui.XXXXXX")
trap 'rm -f "$temporaire"' EXIT INT TERM
adresse="$DEPOT/releases/latest/download/$fichier"
if ! curl --proto '=https' -fsSL "$adresse" -o "$temporaire" 2>/dev/null; then
  # Juste après une version, ses binaires alpaga-tui arrivent après les autres fichiers (ils
  # se compilent plus longtemps) : on prend alors ceux de la version la plus récente qui les a.
  adresse=$(curl --proto '=https' -fsSL "https://api.github.com/repos/SocialGouv-OpenSource/alpaga/releases?per_page=20" |
    grep -o '"browser_download_url": *"[^"]*/'"$fichier"'"' | head -n 1 | sed 's/.*: *"//; s/"$//') || adresse=
  if [ -z "$adresse" ] || ! curl --proto '=https' -fsSL "$adresse" -o "$temporaire"; then
    echo "Téléchargement impossible : $DEPOT/releases/latest/download/$fichier" >&2
    exit 1
  fi
  echo "La dernière version n'a pas encore alpaga-tui : celui de la précédente est installé ($adresse)."
fi
chmod 755 "$temporaire"
mv -f "$temporaire" "$dossier/alpaga-tui"
trap - EXIT INT TERM

echo "alpaga-tui est installé : $dossier/alpaga-tui"
case ":$PATH:" in
  *":$dossier:"*) echo "Lancez-le avec : alpaga-tui" ;;
  *) echo "Lancez-le avec : $dossier/alpaga-tui" ;;
esac
echo "Première connexion et touches : $DEPOT/blob/main/tui/README.md"
