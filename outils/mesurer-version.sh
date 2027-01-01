#!/bin/bash
# Mesure du flux d'une version, à lancer après chaque publication (ALPAGA) :
#
#   outils/mesurer-version.sh            la dernière version (plus grand tag vX.Y.Z)
#   outils/mesurer-version.sh v0.4.15    une version donnée
#
# Écrit en Markdown, pour les PR arrivées depuis la version précédente :
# - le délai de la fusion de chaque PR à la publication de la version (médiane, 90e centile,
#   la plus ancienne), et le temps passé dans la file de fusion ;
# - les sorties de file, par raison (échec des vérifications, retrait à la main…) ;
# - le build de la version : du tag à la publication, et ses jobs les plus longs ;
# - le coût : les minutes de machine de tous les lancements d'Actions entre les deux
#   publications, par système, et en minutes pondérées comme les facture GitHub à un dépôt
#   privé (Linux × 1, Windows × 2, macOS × 10). Le dépôt est public : rien n'est facturé, mais
#   c'est ce que la CI consomme. Le Mac de l'utilisateur (runner auto-hébergé) est compté à part.
# Avec le `gh` de qui le lance, en lecture seule.
set -euo pipefail

DEPOT=SocialGouv-OpenSource/alpaga
cd "$(git rev-parse --show-toplevel)"
git fetch -q origin --tags

# vX.Y.Z seulement : un tag d'essai (v0.4.31-essai.1) n'est pas une version.
versions() { git tag -l 'v*' --sort=-v:refname | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$'; }
tag=${1:-$(versions | sed -n 1p)}
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "usage : outils/mesurer-version.sh [vX.Y.Z]" >&2; exit 2; }
precedent=$(versions | grep -A1 -x "$tag" | sed -n 2p)
[ -n "$precedent" ] || { echo "Pas de version avant $tag." >&2; exit 1; }

publie() { gh release view "$1" -R "$DEPOT" --json publishedAt -q .publishedAt 2>/dev/null || true; }
fin=$(publie "$tag")
debut=$(publie "$precedent")
[ -n "$fin" ] || { echo "$tag n'est pas publiée (pas de release, ou encore en brouillon)." >&2; exit 1; }
[ -n "$debut" ] || debut=$(git log -1 --format=%cI "$precedent")

# Durée lisible, depuis des secondes.
duree() { awk -v s="$1" 'BEGIN { s = int(s); if (s < 3600) printf "%d min", s / 60; else printf "%d h %02d", s / 3600, (s % 3600) / 60 }'; }

echo "# Flux de la version ${tag#v}"
echo
echo "Depuis ${precedent#v} : publiée le $debut ; ${tag#v} publiée le $fin."
echo

# 1. Les PR : leur numéro, en fin du titre de chaque commit de fusion entre les deux tags.
# (Ni mapfile ni tableaux associatifs : le bash 3.2 de macOS.)
prs=$(git log --format=%s "$precedent..$tag" | grep -oE '\(#[0-9]+\)$' | tr -d '(#)' | sort -un || true)
if [ -z "$prs" ]; then
  echo "Aucune PR entre $precedent et $tag."
  exit 0
fi

# Une requête GraphQL pour toutes : dates et passages dans la file.
requete="query {"
for n in $prs; do
  requete+=" p$n: repository(owner: \"SocialGouv-OpenSource\", name: \"alpaga\") { pullRequest(number: $n) {
    number title createdAt mergedAt
    timelineItems(first: 100, itemTypes: [ADDED_TO_MERGE_QUEUE_EVENT, REMOVED_FROM_MERGE_QUEUE_EVENT]) {
      nodes { __typename ... on AddedToMergeQueueEvent { createdAt } ... on RemovedFromMergeQueueEvent { createdAt reason } } } } }"
done
requete+=" }"
donnees=$(gh api graphql -f query="$requete" -q '[.data[] | .pullRequest | select(.mergedAt != null)]')

jq -r --arg fin "$fin" '
  def s: fromdateiso8601;
  def dur: (. / 60 | floor) as $m | if $m < 60 then "\($m) min" else "\($m / 60 | floor) h \($m % 60 | tostring | if length < 2 then "0" + . else . end)" end;
  def centile($p): sort | .[((length - 1) * $p | floor)];
  [ .[] | {
      n: .number, titre: .title,
      attente: (($fin | s) - (.mergedAt | s)),
      cycle: ((.mergedAt | s) - (.createdAt | s)),
      file: (([.timelineItems.nodes[] | select(.__typename == "AddedToMergeQueueEvent") | .createdAt | s] | min) as $entree
            | if $entree then (.mergedAt | s) - $entree else null end),
      sorties: [.timelineItems.nodes[] | select(.__typename == "RemovedFromMergeQueueEvent" and (.reason | ascii_downcase) != "merged") | .reason]
    } ] as $p
  | "## Les PR (\($p | length))\n",
    "| | médiane | 90e centile | maximum |",
    "|---|---|---|---|",
    "| De la fusion à la publication | \([$p[].attente] | centile(0.5) | dur) | \([$p[].attente] | centile(0.9) | dur) | \([$p[].attente] | max | dur) |",
    "| De l’ouverture à la fusion | \([$p[].cycle] | centile(0.5) | dur) | \([$p[].cycle] | centile(0.9) | dur) | \([$p[].cycle] | max | dur) |",
    (if ([$p[].file | select(. != null)] | length) > 0 then
      "| De l’entrée dans la file à la fusion | \([$p[].file | select(. != null)] | centile(0.5) | dur) | \([$p[].file | select(. != null)] | centile(0.9) | dur) | \([$p[].file | select(. != null)] | max | dur) |"
     else empty end),
    "",
    ($p | max_by(.attente) | "La plus ancienne : #\(.n), « \(.titre) », fusionnée \(.attente | dur) avant la publication."),
    "",
    "## Sorties de file\n",
    ([$p[].sorties[]] | length) as $total
    | if $total == 0 then "Aucune." else
        "\($total) sortie(s), pour \([$p[] | select(.sorties | length > 0)] | length) PR sur \($p | length) :",
        ([$p[].sorties[]] | group_by(.) | map("- \(.[0] // "sans raison") : \(length)") | .[]),
        "",
        "Les PR sorties le plus souvent : " + ([$p[] | select(.sorties | length > 0)] | sort_by(-(.sorties | length)) | .[:5] | map("#\(.n) (\(.sorties | length))") | join(", ")) + "."
      end
' <<<"$donnees"
echo

# 2. Le build de la version.
build=$(gh run list -R "$DEPOT" -w build.yml -L 50 --json databaseId,headBranch,createdAt,updatedAt,conclusion \
  -q "[.[] | select(.headBranch == \"$tag\")] | sort_by(.createdAt) | last")
echo "## Le build de la version"
echo
if [ -n "$build" ] && [ "$build" != null ]; then
  id=$(jq -r .databaseId <<<"$build")
  gh api "repos/$DEPOT/actions/runs/$id/jobs?per_page=100" -q '.jobs' | jq -r --argjson b "$build" --arg fin "$fin" '
    def s: fromdateiso8601;
    def dur: (. / 60 | floor) as $m | if $m < 60 then "\($m) min" else "\($m / 60 | floor) h \($m % 60 | tostring | if length < 2 then "0" + . else . end)" end;
    [ .[] | select(.started_at != null and .completed_at != null and .conclusion != "skipped")
      | {nom: .name, d: ((.completed_at | s) - (.started_at | s)), machine: (.runner_name // "?")} ] as $j
    | "Lancement \($b.databaseId) (\($b.conclusion)) : du début du build à la publication, \((($fin | s) - ($b.createdAt | s)) | dur).",
      "",
      "Les jobs les plus longs :",
      ($j | sort_by(-.d) | .[:6][] | "- \(.nom) : \(.d | dur)")'
else
  echo "Aucun lancement de build.yml trouvé pour $tag."
fi
echo

# 3. Le coût : tous les lancements d'Actions entre les deux publications.
echo "## Le coût"
echo
lancements=$(gh api --paginate "repos/$DEPOT/actions/runs?created=$debut..$fin&per_page=100" -q '.workflow_runs[].id')
minutes=$(for id in $lancements; do
  gh api --paginate "repos/$DEPOT/actions/runs/$id/jobs?per_page=100" -q '.jobs[]
    | select(.started_at != null and .completed_at != null)
    | [ (if (.labels | index("self-hosted")) then "auto-hébergé"
         elif ([.labels[] | ascii_downcase | select(startswith("windows"))] | length) > 0 then "Windows"
         elif ([.labels[] | ascii_downcase | select(startswith("macos"))] | length) > 0 then "macOS"
         else "Linux" end),
        (((.completed_at | fromdateiso8601) - (.started_at | fromdateiso8601)) / 60 | ceil) ] | @tsv'
done)
awk -F'\t' -v n="$(wc -w <<<"$lancements" | tr -d ' ')" '
  { m[$1] += $2 }
  END {
    poids["Linux"] = 1; poids["Windows"] = 2; poids["macOS"] = 10
    printf "%d lancements d’\''Actions entre les deux publications.\n\n", n
    print "| Machines | minutes | pondérées |"
    print "|---|---|---|"
    split("Linux Windows macOS auto-hébergé", ordre, " ")
    for (i = 1; i <= 4; i++) {
      o = ordre[i]
      if (!(o in m)) continue
      p = (o in poids) ? m[o] * poids[o] : 0
      total += p
      printf "| %s | %d | %s |\n", o, m[o], (o in poids) ? p : "—"
    }
    printf "| **Total** | | **%d** |\n", total
  }' <<<"$minutes"
