#!/usr/bin/env bash
# Écrit sur la sortie standard le latest.json du greffon de mise à jour de Tauri (#598).
# Usage : assembler-latest-json.sh <tag vX.Y.Z> <adresse du dossier des fichiers> <dossier> [journal]
# Le dossier contient les fichiers sous leurs noms stables et leurs .sig (build.yml, job
# « publication »). Un système sans entrée dans `platforms` ne se met pas à jour.
#
# `notes` (#1340) : les sections du journal (CHANGELOG.md) de cette version et des précédentes, que
# l'app montre avant d'installer. Sans « À venir », sans le mot aux contributeurs ni les versions
# non publiées, et bornées aux plus récentes. Sans section pour la version publiée, une phrase seule :
# les notes d'avant passeraient pour les siennes. La publication n'échoue jamais pour les notes.
#
# `minimumMacOS` (#1431) : le macOS que demande l'app Mac publiée, lu dans son archive. L'app ne
# propose pas une version que son Mac ne pourrait pas ouvrir. Celles d'avant la 0.4.29 l'ignorent.
set -euo pipefail
tag=${1:?le tag est requis}
base=${2:?l adresse des fichiers est requise}
dossier=${3:?le dossier est requis}
journal=${4:-$(dirname "$0")/../CHANGELOG.md}
# Des octets : l'app refuse au-delà du double (`releaseNotes.ts`).
limite=30000
if [ ! -r "$journal" ]; then
  echo "::warning::latest.json : pas de journal à « $journal », la version part sans notes." >&2
  journal=/dev/null
fi

sig() { tr -d '\n' < "$dossier/$1.sig"; }
mac=Alpaga-macOS.app.tar.gz
exe=Alpaga-Windows-x64-setup.exe
msi=Alpaga-Windows-x64.msi
img=Alpaga-Linux-x64.AppImage

# Sans ce contrôle, une signature absente donnerait une signature vide, sans erreur : bash ne
# s'arrête pas sur un échec dans les arguments d'une commande.
for f in "$mac" "$exe" "$msi" "$img"; do
  if [ ! -s "$dossier/$f.sig" ]; then
    echo "::error::latest.json ne s'assemble pas : $f.sig est absent ou vide." >&2
    exit 1
  fi
done

# Un échec s'explique lui-même sur la sortie d'erreur, qui n'est pas mêlée à la valeur : un
# avertissement de Python n'y entre pas.
macos=$("$(dirname "$0")/assembler-latest-json.macos.py" "$dossier/$mac") || exit 1

jq -n \
  --arg macos "$macos" \
  --arg version "${tag#v}" \
  --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg base "$base" \
  --arg mac "$mac" --arg macsig "$(sig $mac)" \
  --arg exe "$exe" --arg exesig "$(sig $exe)" \
  --arg msi "$msi" --arg msisig "$(sig $msi)" \
  --arg img "$img" --arg imgsig "$(sig $img)" \
  --rawfile journal "$journal" \
  --argjson limite "$limite" \
  '
  def p($f; $s): {signature: $s, url: ($base + "/" + $f)};
  # Les sections des versions publiées, à partir de celle-ci, entières, tant qu elles tiennent.
  def notes:
    # Sans les commentaires HTML : le mot aux contributeurs, et les « <!-- #123 --> » que
    # preparer-version.sh laisse en bout de ligne.
    [ ("\n" + ($journal | gsub("\r|[ \t]*<!--[\\s\\S]*?-->"; "")) | split("\n## ") | .[1:][]) | "## " + sub("\\s+$"; "")
      | select(split("\n")[0] | test("^## [0-9]+[.][0-9]+[.][0-9]+ — [^()]+$")) ]
    | . as $sections
    | ([range(length) | select($sections[.] | startswith("## \($version) — "))] | first) as $ici
    | if $ici == null then []
      else reduce $sections[$ici:][] as $s ({gardees: [], plein: false};
             (.gardees + [$s] | join("\n\n")) as $suite
             | if .plein or ($suite | utf8bytelength) > $limite then .plein = true else .gardees += [$s] end)
           | .gardees
      end
    | if length == 0 then "Version \($version) d’Alpaga." else join("\n\n") end;
  {
    version: $version,
    notes: notes,
    pub_date: $date,
    minimumMacOS: $macos,
    platforms: {
      "darwin-aarch64": p($mac; $macsig),
      "darwin-aarch64-app": p($mac; $macsig),
      "darwin-x86_64": p($mac; $macsig),
      "darwin-x86_64-app": p($mac; $macsig),
      "windows-x86_64": p($exe; $exesig),
      "windows-x86_64-nsis": p($exe; $exesig),
      "windows-x86_64-msi": p($msi; $msisig),
      "linux-x86_64": p($img; $imgsig),
      "linux-x86_64-appimage": p($img; $imgsig)
    }
  }'
