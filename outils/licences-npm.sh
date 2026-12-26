#!/bin/bash
# Licences des dépendances npm (#1373). Lancé par le job « Licences des dépendances »
# d'audit.yml. Alpaga est sous licence MIT : aucun code sous GPL, AGPL ou LGPL n'y entre.
# Sur une PR, c'est le script de main qui juge, pas celui de la PR : celui-ci est essayé à part.
#
#   outils/licences-npm.sh [<package-lock.json>]   celui du dépôt par défaut
#
# Lit la licence que chaque paquet déclare dans le fichier de verrouillage (champ `license`,
# format 2 ou 3) : rien n'est installé, rien n'est téléchargé. Les paquets de développement
# comptent aussi.
# - Échoue (code 1) si un paquet ne peut être pris que sous une licence GNU : GPL, AGPL ou LGPL,
#   sous toute version, avec ou sans exception (`WITH`). Dans une expression, « OR » laisse le
#   choix : `(MIT OR GPL-3.0)` passe, on prend le paquet sous MIT. « AND » impose les deux :
#   `(MIT AND GPL-3.0)` est refusé.
# - Une expression qui ne se lit pas est refusée si elle cite une licence GNU, sinon signalée.
# - Signale, sans échouer, les paquets sans licence déclarée, ou dont la licence ne se lit
#   pas (`UNLICENSED`, `SEE LICENSE IN …`) : ils se relisent à la main.
# - Affiche les licences présentes, avec leur nombre.
# Limites : la licence est celle que le paquet déclare, pas celle de ses fichiers. Seules les
# licences GNU sont refusées : une autre licence à copyleft fort passerait, et la liste
# affichée se relit pour cela.
# Un fichier illisible ou d'un autre format fait échouer (code 2), jamais réussir.
set -euo pipefail

verrou=${1:-"$(cd "$(dirname "$0")/.." && pwd)/package-lock.json"}
if [ ! -f "$verrou" ]; then
  echo "licences-npm.sh : « $verrou » est introuvable." >&2
  exit 2
fi

# Ce fichier vient de la PR, et le journal de la CI est public : les caractères de contrôle
# sont remplacés par « ? », et aucune ligne écrite ici ne commence par une valeur lue dedans.
# Une ligne par paquet : verdict, chemin, version, « dev » ou rien, licence. Séparateur :
# U+001F, qu'aucune valeur ne peut donc contenir.
sep=$'\x1f'
paquets=$(mktemp)
trap 'rm -f "$paquets"' EXIT

# shellcheck disable=SC2016 # le programme de jq, pas du shell
if ! jq -r '
  def net: tostring | explode | map(if . < 32 or . == 127 then 63 else . end) | implode;
  def gnu: test("GPL"; "i");
  # Entrée : les mots de l’expression. Sortie : [vrai si elle se satisfait sans licence GNU,
  # mots restants]. Un seul nom pour les trois niveaux : jq n’a pas de récursion croisée.
  def lire($niveau):
    if $niveau == "ou" then
      lire("et")
      | until((.[1] | length) == 0 or (.[1][0] | ascii_upcase) != "OR";
          .[0] as $gauche | (.[1][1:] | lire("et")) | [($gauche or .[0]), .[1]])
    elif $niveau == "et" then
      lire("un")
      | until((.[1] | length) == 0 or (.[1][0] | ascii_upcase) != "AND";
          .[0] as $gauche | (.[1][1:] | lire("un")) | [($gauche and .[0]), .[1]])
    elif length == 0 then error("expression incomplète")
    elif .[0] == "(" then
      (.[1:] | lire("ou"))
      | if (.[1] | length) > 0 and .[1][0] == ")" then [.[0], .[1][1:]]
        else error("parenthèse non fermée") end
    elif .[0] == ")" or (.[0] | ascii_upcase | IN("AND", "OR", "WITH")) then error("mot inattendu")
    else
      [(.[0] | gnu | not), .[1:]]
      # « licence WITH exception » : l’exception ne change pas la famille de la licence.
      | if (.[1] | length) >= 2 and (.[1][0] | ascii_upcase) == "WITH" then [.[0], .[1][2:]]
        else . end
    end;
  def verdict:
    . as $texte
    | if test("^\\s*$") or $texte == "UNLICENSED" then "sans"
      elif test("general\\s+public\\s+licen[sc]e"; "i") then "refusee"
      else
        try (
          [match("[()]|[^\\s()]+"; "g").string] | lire("ou")
          | if (.[1] | length) > 0 then error("mots en trop")
            elif .[0] then "ok" else "refusee" end
        ) catch (if ($texte | gnu) then "refusee" else "illisible" end)
      end;
  if (.packages | type) != "object" then
    error("pas de table « packages » : fichier de verrouillage au format 1, ou autre fichier")
  else . end
  | .packages | to_entries[]
  # "" est Alpaga lui-même ; un lien renvoie à un paquet du dépôt, lu à sa propre entrée.
  | select(.key != "" and .value.link != true)
  | .value.license as $l
  | (if $l == null then ""
     elif ($l | type) == "string" then $l
     # Ancienne forme : { "type": "MIT", "url": "…" }.
     elif ($l | type) == "object" and ($l.type | type) == "string" then $l.type
     else ($l | tojson) end) as $licence
  | [($licence | verdict), (.key | net), (.value.version // "?" | net),
     (if .value.dev == true or .value.devOptional == true then "dev" else "" end),
     ($licence | net)]
  | join("\u001f")
' "$verrou" > "$paquets"; then
  echo "licences-npm.sh : « $verrou » ne se lit pas comme un fichier de verrouillage de npm." >&2
  exit 2
fi

total=0
refuses=()
a_relire=()
licences=$(mktemp)
trap 'rm -f "$paquets" "$licences"' EXIT
while IFS=$sep read -r verdict chemin version dev licence; do
  total=$((total + 1))
  ou="$chemin $version${dev:+ (développement)}"
  case "$verdict" in
    ok) printf '%s\n' "$licence" >> "$licences" ;;
    refusee)
      printf '%s\n' "$licence" >> "$licences"
      refuses+=("$ou : $licence")
      ;;
    illisible)
      printf '%s\n' "$licence" >> "$licences"
      a_relire+=("$ou : licence illisible, « $licence »")
      ;;
    sans) a_relire+=("$ou : ${licence:-aucune licence déclarée}") ;;
    *)
      echo "licences-npm.sh : verdict inconnu pour « $chemin »." >&2
      exit 2
      ;;
  esac
done < "$paquets"

if [ "$total" = 0 ]; then
  echo "licences-npm.sh : aucun paquet dans « $verrou »." >&2
  exit 2
fi

# Le nombre d'abord, à largeur fixe : `uniq -c` n'écrit pas la même marge sur Mac et sous Linux.
tab=$'\t'
echo "$total paquet(s) npm. Licences déclarées :"
awk '{ n[$0]++ } END { for (l in n) printf "%d\t%s\n", n[l], l }' "$licences" \
  | LC_ALL=C sort -t "$tab" -k1,1nr -k2,2 \
  | while IFS=$tab read -r nombre licence; do printf '%6d  %s\n' "$nombre" "$licence"; done

# « ${tableau[@]+…} » : avec `set -u`, le bash 3.2 de macOS prend un tableau vide pour une
# variable absente.
if [ "${#a_relire[@]}" != 0 ]; then
  echo
  echo "::warning title=Licences npm à relire::${#a_relire[@]} paquet(s) sans licence déclarée ou lisible : à relire à la main."
  for ligne in ${a_relire[@]+"${a_relire[@]}"}; do printf 'à relire : %s\n' "$ligne"; done
else
  echo
  echo "Aucun paquet sans licence déclarée."
fi

if [ "${#refuses[@]}" = 0 ]; then
  echo "Aucun paquet npm sous GPL, AGPL ou LGPL."
  exit 0
fi

echo
echo "::error title=Licence npm refusée::${#refuses[@]} paquet(s) npm sous GPL, AGPL ou LGPL."
for ligne in ${refuses[@]+"${refuses[@]}"}; do printf 'refusé : %s\n' "$ligne"; done
cat <<'FIN'

Alpaga est sous licence MIT : aucun code sous GPL, AGPL ou LGPL n'y entre, même pour le
développement. `npm ls <paquet>` dit par quel chemin le paquet arrive. Remplacez-le, ou retirez
la dépendance qui l'apporte. Si sa licence est mal déclarée, dites-le dans le ticket, avec la
preuve : docs/securite.md, « Licences des dépendances ».
FIN
exit 1
