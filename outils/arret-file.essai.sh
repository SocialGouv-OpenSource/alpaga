#!/usr/bin/env bash
# L'arrêt de la file de fusion au premier échec (#1864, #1865), lu dans checks.yml : chaque partie
# que « npm run verifier » exige a son job d'arrêt, et ce job ne peut rien faire d'autre.
#
# Usage : outils/arret-file.essai.sh
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

ruby -ryaml - .github/workflows/checks.yml "$tmp/arret.sh" <<'RUBY'
# encoding: utf-8
texte = File.read(ARGV[0], encoding: "UTF-8")
jobs = (YAML.respond_to?(:unsafe_load) ? YAML.unsafe_load(texte) : YAML.load(texte))["jobs"]
$rate = false
def verifier(nom, obtenu, attendu)
  return puts("ok    #{nom}") if obtenu == attendu
  puts "RATÉ  #{nom} : « #{obtenu} », attendu « #{attendu} »"
  $rate = true
end
arrets = jobs.select { |cle, _| cle.start_with?("arret-") }
exigees = jobs["verifier"]["needs"]
# Glisser-déposer : jamais dans la file.
verifier "glisser-mac n'est pas dans la file", jobs["glisser-mac"]["if"].include?("merge_group"), false
verifier "chaque partie exigée a son arrêt, et un seul",
         arrets.values.flat_map { |j| j["needs"] }.sort, (exigees - ["glisser-mac"]).sort
arrets.each do |cle, j|
  verifier "#{cle} : dans la file, sur un échec", j["if"],
           "${{ !cancelled() && github.event_name == 'merge_group' && contains(needs.*.result, 'failure') }}"
  verifier "#{cle} : annuler, et rien d'autre", j["permissions"], { "actions" => "write" }
  verifier "#{cle} : aucune action, aucune copie du dépôt", j["steps"].any? { |e| e.key?("uses") }, false
end
# Ce qui suit éprouve l'étape du premier : les autres doivent avoir la même, et rien de plus.
verifier "tous les arrêts ont les mêmes étapes", arrets.values.map { |j| j["steps"] }.uniq.size, 1
verifier "une seule étape, et aucun autre réglage", arrets.values.map { |j| [j["steps"].size, j.keys.sort] }.uniq,
         [[1, %w[if name needs permissions runs-on steps timeout-minutes]]]
# Clippy du Mac échoue en 3 minutes ; avec les navigateurs (20 minutes), son arrêt les attendrait.
verifier "les parties longues ont chacune leur arrêt",
         %w[moteur navigateurs mac navigateurs-mac veille-mac].reject { |p| arrets.values.any? { |j| j["needs"] == [p] } }, []
verifier "aucun autre job n'a ce droit",
         jobs.select { |_, j| (j["permissions"] || {})["actions"] == "write" }.keys.sort, arrets.keys.sort
verifier "la synthèse n'attend aucun arrêt", exigees & arrets.keys, []
verifier "la synthèse tourne dans un passage annulé", jobs["verifier"]["if"],
         "${{ always() && (!cancelled() || github.event_name == 'merge_group') && github.event_name != 'schedule' }}"
verifier "un navigateur en échec arrête l'autre, dans la file", jobs["navigateurs"]["strategy"]["fail-fast"],
         "${{ github.event_name == 'merge_group' }}"
File.write(ARGV[1], arrets.values.first["steps"][0]["run"])
exit($rate ? 1 : 0)
RUBY

# L'étape elle-même, avec un faux gh.
mkdir "$tmp/bin"
printf '#!/bin/sh\necho "$@" > "%s/appel"\n' "$tmp" > "$tmp/bin/gh"
chmod +x "$tmp/bin/gh"
PATH="$tmp/bin:$PATH" GITHUB_RUN_ID=42 GITHUB_REPOSITORY=exemple/depot GITHUB_STEP_SUMMARY="$tmp/resume" \
  PARTIES='{"android":{"result":"success"},"windows":{"result":"failure"},"tui":{"result":"cancelled"}}' \
  bash -e "$tmp/arret.sh" > /dev/null
[ "$(cat "$tmp/appel")" = "run cancel 42 -R exemple/depot" ] || { echo "RATÉ  l'appel : $(cat "$tmp/appel")"; exit 1; }
grep -q "premier échec : windows\." "$tmp/resume" || { echo "RATÉ  le résumé : $(cat "$tmp/resume")"; exit 1; }
echo "ok    l'étape annule ce lancement et nomme la partie en échec"
echo "Arrêt de la file : tout est bon."
