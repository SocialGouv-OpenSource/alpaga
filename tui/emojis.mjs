// Refait `app/src/emojis.txt`, la liste où la TUI cherche une réaction (#1889), depuis
// emojibase-data, le paquet du sélecteur de l'app de bureau :
//
//   node tui/emojis.mjs [dossier d'emojibase-data]
//
// À relancer quand la version du paquet change dans `package.json`.

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const ici = fileURLToPath(new URL(".", import.meta.url));
const paquet = process.argv[2] ?? join(ici, "../node_modules/emojibase-data");
const json = (nom) => JSON.parse(readFileSync(join(paquet, nom), "utf8"));

// Un terminal ne dit pas quels emojis il sait dessiner : ceux d'après 2023 restent dehors.
const DERNIERE_VERSION = 15.1;

const codes = json("en/shortcodes/iamcal.json");
const versions = new Map();
for (const [version, liste] of Object.entries(json("versions/emoji.json")))
  for (const hexcode of liste) versions.set(hexcode, Number(version));

const mots = (texte) => texte.split(/[^\p{L}\p{N}+]+/u).filter(Boolean);
const lignes = json("fr/compact.json")
  // Sans groupe : les lettres des drapeaux. Groupe 2 : les teintes de peau seules.
  .filter((e) => e.group !== undefined && e.group !== 2 && (versions.get(e.hexcode) ?? 0) <= DERNIERE_VERSION)
  .sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
  .map((e) => {
    const cles = new Set((e.tags ?? []).flatMap(mots));
    const siens = [codes[e.hexcode] ?? []].flat();
    return [e.unicode, e.label, versions.get(e.hexcode) ?? 0, [...cles].join(" "), siens.join(" ")].join("\t");
  });

const entete = [
  `Produit par tui/emojis.mjs depuis emojibase-data ${json("package.json").version} : ne pas modifier à la main.`,
  "Emoji, nom français, version d'Emoji, mots-clés, codes, séparés par des tabulations.",
  "",
  ...readFileSync(join(paquet, "LICENSE"), "utf8").trim().split("\n"),
].map((ligne) => `# ${ligne}`.trimEnd());

writeFileSync(join(ici, "app/src/emojis.txt"), `${[...entete, ...lignes].join("\n")}\n`);
console.log(`${lignes.length} emojis`);
