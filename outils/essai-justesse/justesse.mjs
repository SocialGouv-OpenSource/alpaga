// L'entrée courte du moteur garde-t-elle les bonnes actions ? Chaque phrase du corpus est dite
// dans un fichier par la voix du Mac, découpée par `phrases.js`, lue par le vrai moteur
// (`essai-delai`, programme `lecteur`), puis comprise par le vrai code de la page.
//
// Usage : node justesse.mjs <dossier du modèle> <dossier temporaire> [--eprouver]
// Les deux corpus passent l'un après l'autre.
// `--eprouver` : trois phrases hors du corpus, pour vérifier l'outil sans lire les résultats.
// `--verifier` : bien écrite, chaque phrase du corpus donne-t-elle ce qu'on attend ? Rien n'est lu.

import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { join } from "node:path";
import { Phrases, CADENCE } from "../../src-tauri/src/parc/phrases.js";
import { phrases as corpus1, produits } from "./corpus.mjs";
import { phrases as corpus2 } from "./corpus2.mjs";
import { creerPage } from "./page.mjs";

const [modele, dossier] = process.argv.slice(2);
const eprouver = process.argv.includes("--eprouver");
const ici = import.meta.dirname;
const MICRO = 48000;
const BLOC = 1024; // capture.js
/** Le silence qui clôt une phrase : PAUSE, et le bloc entamé. */
const SILENCE = 0.67;

/** `seconde` : la seconde lecture, si elle n'a pas le réglage de la première. */
const REGLAGES = [
  { nom: "actuel" },
  { nom: "entrée de 13 s", images: 1300 },
  { nom: "13 s, puis 30 s", images: 1300, seconde: {} },
];
/** Flo et Eddy sont bien plus artificielles : elles se lisent à part. */
const GROUPES = [
  ["trois voix naturelles", (r) => !/^(Flo|Eddy)/.test(r.voix)],
  ["Flo et Eddy", (r) => /^(Flo|Eddy)/.test(r.voix)],
];
const ORDRES = readFileSync(join(ici, "../../src-tauri/src/parc/voix.rs"), "utf8").match(/const ORDERS: &str = "([^"]+)"/)[1];

const page = creerPage(produits);
const phrases = eprouver
  ? [
      { corpus: 1, genre: "nom", texte: "Zoome sur Passerelle", attendu: { nom: "Passerelle" }, voix: "Thomas" },
      { corpus: 1, genre: "ordre", texte: "Prairie", attendu: { departement: "Prairie" }, voix: "Jacques" },
      { corpus: 2, genre: "conversation", texte: "Bonjour tout le monde, on commence.", attendu: null, voix: "Thomas" },
    ]
  : [...corpus1.map((p) => ({ corpus: 1, ...p })), ...corpus2.map((p) => ({ corpus: 2, ...p }))];

/** Dit la phrase dans un fichier, et rend les segments que la page enverrait. */
function dire({ texte, voix }, rang) {
  const fichier = join(dossier, `${rang}.wav`);
  if (!existsSync(fichier)) execFileSync("say", ["-v", voix, "-o", fichier, "--file-format=WAVE", `--data-format=LEI16@${MICRO}`, texte]);
  const octets = readFileSync(fichier);
  let place = 12;
  while (octets.toString("latin1", place, place + 4) !== "data") place += 8 + octets.readUInt32LE(place + 4);
  const taille = Math.min(octets.readUInt32LE(place + 4), octets.length - place - 8);
  // Une demi-seconde de silence avant, une et demie après.
  const son = new Float32Array(MICRO * 2 + taille / 2);
  for (let i = 0; i < taille / 2; i++) son[MICRO / 2 + i] = octets.readInt16LE(place + 8 + 2 * i) / 32768;
  const segments = [];
  const decoupe = new Phrases(MICRO, (segment) => segments.push(segment));
  for (let i = 0; i + BLOC <= son.length; i += BLOC) decoupe.pousser(son.slice(i, i + BLOC));
  if (!segments.length) throw new Error(`son vide : ${texte} (${voix})`);
  return segments.map((segment, i) => {
    const brut = join(dossier, `${rang}-${i}.pcm`);
    writeFileSync(brut, Buffer.from(segment.buffer));
    return { brut, secondes: segment.length / CADENCE };
  });
}

const lecteur = process.argv.includes("--verifier") ? null : spawn(join(ici, "../essai-delai/target/release/lecteur"), [modele], { stdio: ["pipe", "pipe", "inherit"] });
const reponses = lecteur && createInterface({ input: lecteur.stdout })[Symbol.asyncIterator]();
async function lire(brut, { images }, noms = []) {
  // Les indices de `run` dans voix.rs, sans noms dans voix.json.
  const indices = `${ORDRES}, ${noms.join(", ")}`;
  lecteur.stdin.write(`${JSON.stringify({ son: brut, indices, images })}\n`);
  const { value, done } = await reponses.next();
  if (done) throw new Error("le lecteur s'est arrêté");
  return JSON.parse(value);
}

/** Une phrase découpée, d'un bout à l'autre : les textes, le délai, et ce qui change à l'écran. */
async function entendre(brut, reglage, liste) {
  const premiere = await lire(brut, reglage);
  const vu = { textes: [premiere.texte], delai: SILENCE + premiere.secondes, effet: null };
  if (!premiere.texte.trim()) return vu;
  let suite = page.comprendre(premiere.texte, false, liste);
  if (suite.relire) {
    const seconde = await lire(brut, reglage.seconde ?? reglage, suite.relire);
    vu.textes.push(seconde.texte);
    vu.delai += seconde.secondes;
    suite = seconde.texte.trim() ? page.comprendre(seconde.texte, true, liste) : { effet: null };
  }
  return { ...vu, effet: suite.effet };
}

const pareil = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** Les quatre classes. Une liste sans le nom demandé efface l'écran pour rien : mauvaise action. */
function classer({ genre, texte, attendu }, effets) {
  const faits = effets.filter(Boolean);
  if (genre === "conversation") return faits.length ? "déclenchée" : "calme";
  if (!faits.length) return "sans effet";
  const notes = faits.map((effet) => {
    if (genre === "ordre") return pareil(effet, page.juste(texte)) ? "bonne" : "mauvaise";
    if (effet.fiche === attendu.nom) return "bonne";
    return effet.liste?.slice(0, 12).includes(attendu.nom) ? "liste" : "mauvaise";
  });
  return ["mauvaise", "bonne", "liste"].find((note) => notes.includes(note));
}

// Le corpus lui-même : bien écrite, chaque phrase donne ce qu'on attend d'elle.
for (const phrase of phrases) {
  const juste = page.juste(phrase.texte);
  const { genre, attendu } = phrase;
  const bon =
    genre === "conversation"
      ? juste === null
      : attendu.nom
        ? // « Gué » est aussi dans « Digue » : la page montre alors une liste, le bon nom en tête.
          (juste?.fiche ?? juste?.liste?.[0]) === attendu.nom
        : attendu.action
          ? juste?.ordre === attendu.action && juste.sens === attendu.sens
          : pareil(
              juste?.liste?.toSorted(),
              produits.filter((p) => Object.entries(attendu).every(([cle, v]) => [v].flat().includes(p[cle]))).map((p) => p.nom).toSorted(),
            );
  if (!bon) throw new Error(`corpus : « ${phrase.texte} » donne ${JSON.stringify(juste)}`);
}

if (process.argv.includes("--verifier")) {
  console.log(`corpus juste : ${phrases.length} phrases, ${produits.length} produits`);
  process.exit();
}

mkdirSync(dossier, { recursive: true });
const releves = [];
const foret = page.ouvrirForet();
for (const [rang, phrase] of phrases.entries()) {
  const segments = dire(phrase, rang);
  if (rang === 0) await lire(segments[0].brut, {}); // le premier calcul d'un modèle est plus lent
  // Les réglages se suivent phrase par phrase : une machine occupée les gêne tous autant.
  for (const reglage of REGLAGES) {
    const vus = [];
    // Pour la conversation, une liste est ouverte : « la deuxième » y aurait un effet.
    for (const { brut } of segments) vus.push(await entendre(brut, reglage, phrase.genre === "conversation" ? foret : null));
    releves.push({ ...phrase, reglage: reglage.nom, classe: classer(phrase, vus.map((vu) => vu.effet)), vus });
  }
}
lecteur.stdin.end();
writeFileSync(join(dossier, "releves.json"), JSON.stringify(releves, null, 1));

const s = (n) => n.toFixed(2).replace(".", ",");
const court = (effet) =>
  effet === null ? "rien" : effet.fiche ? `ouvre ${effet.fiche}` : effet.liste ? `liste « ${effet.titre} » (${effet.liste.length} : ${effet.liste.slice(0, 4).join(", ")}…)` : effet.ordre;
const CLASSES = ["bonne", "liste", "sans effet", "mauvaise"];
const mediane = (valeurs) => valeurs.toSorted((a, b) => a - b)[Math.floor(valeurs.length / 2)] ?? 0;
const utile = (r) => r.classe === "bonne" || r.classe === "liste";

function tableau(titre, garder) {
  const lignes = releves.filter(garder);
  const actuels = lignes.filter((r) => r.reglage === "actuel");
  const total = (genre) => actuels.filter((r) => r.genre === genre).length;
  console.log(`\n### ${titre}\n`);
  console.log(`| Réglage | ${total("ordre")} ordres | ${total("nom")} noms rares | ${total("conversation")} conversations : déclenchées | Réponses utiles gagnées / perdues | Délai médian (s) | Pire (s) | Secondes lectures |`);
  console.log("|---|---|---|--:|--:|--:|--:|--:|");
  for (const { nom } of REGLAGES) {
    const siennes = lignes.filter((r) => r.reglage === nom);
    const classes = (genre) => CLASSES.map((classe) => siennes.filter((r) => r.genre === genre && r.classe === classe).length).join(" / ");
    const actes = siennes.filter((r) => r.genre !== "conversation");
    const delais = actes.flatMap((r) => r.vus.filter((vu) => vu.effet).map((vu) => vu.delai));
    const gagnees = siennes.filter((r, i) => r.genre !== "conversation" && utile(r) && !utile(actuels[i])).length;
    const perdues = siennes.filter((r, i) => r.genre !== "conversation" && !utile(r) && utile(actuels[i])).length;
    const relues = actes.filter((r) => r.vus.some((vu) => vu.textes.length > 1)).length;
    const declenchees = siennes.filter((r) => r.classe === "déclenchée").length;
    console.log(`| ${nom} | ${classes("ordre")} | ${classes("nom")} | ${declenchees} | ${gagnees} / ${perdues} | ${s(mediane(delais))} | ${s(Math.max(0, ...delais))} | ${relues} |`);
  }
}

console.log("Classes : bonne action / bonne réponse dans une liste / sans effet / mauvaise action.");
for (const corpus of [1, 2]) {
  tableau(`Corpus ${corpus}, toutes les voix`, (r) => r.corpus === corpus);
  for (const [groupe, garder] of GROUPES) tableau(`Corpus ${corpus}, ${groupe}`, (r) => r.corpus === corpus && garder(r));
}
for (const [groupe, garder] of GROUPES) tableau(`Les deux corpus, ${groupe}`, garder);

const texteDe = (r) => r.vus.map((vu) => `${vu.textes.map((t) => `« ${t} »`).join(" puis ")} → ${court(vu.effet)}`).join(" ; ");
const lister = (titre, garder, plus = () => "") => {
  console.log(`\n### ${titre}\n`);
  for (const r of releves.filter(garder)) console.log(`- [corpus ${r.corpus}, ${r.reglage}] « ${r.texte} » (${r.voix}) : ${texteDe(r)}${plus(r)}`);
};

// Les ordres sans effet qui n'étaient qu'à une lettre ou à un son d'un ordre connu.
const connus = [...new Set(phrases.filter((p) => p.genre === "ordre").map((p) => p.texte))];
for (const r of releves.filter((r) => r.genre === "ordre" && r.classe === "sans effet")) {
  const notes = r.vus.flatMap((vu) => vu.textes).map((texte) => page.presque(texte, connus, page.juste(r.texte)));
  r.presque = ["lettre", "son"].find((note) => notes.includes(note)) ?? null;
}
console.log("\n### Ordres sans effet, à une lettre ou à un son d'un ordre connu\n");
console.log("| Corpus | Voix | Réglage | Sans effet | À une lettre | À un son |\n|---|---|---|--:|--:|--:|");
for (const corpus of [1, 2])
  for (const [groupe, garder] of GROUPES)
    for (const { nom } of REGLAGES) {
      const siens = releves.filter((r) => r.corpus === corpus && garder(r) && r.reglage === nom && r.genre === "ordre" && r.classe === "sans effet");
      const n = (note) => siens.filter((r) => r.presque === note).length;
      console.log(`| ${corpus} | ${groupe} | ${nom} | ${siens.length} | ${n("lettre")} | ${n("son")} |`);
    }
lister("Ordres sans effet", (r) => r.genre === "ordre" && r.classe === "sans effet", (r) => (r.presque ? ` [à ${r.presque === "son" ? "un son" : "une lettre"}]` : ""));
lister("Mauvaises actions", (r) => r.classe === "mauvaise" || r.classe === "déclenchée");
lister("Noms rares sans effet", (r) => r.genre === "nom" && r.classe === "sans effet");
