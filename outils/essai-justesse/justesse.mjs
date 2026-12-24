// L'entrée courte du moteur garde-t-elle les bonnes actions ? Chaque phrase du corpus est dite
// dans un fichier par la voix du Mac, découpée par `phrases.js`, lue par le vrai moteur
// (`essai-delai`, programme `lecteur`), puis comprise par le vrai code de la page.
//
// Usage : node justesse.mjs <dossier du modèle> <dossier temporaire> [--eprouver]
// `--eprouver` : trois phrases hors du corpus, pour vérifier l'outil sans lire les résultats.
// `--verifier` : bien écrite, chaque phrase du corpus donne-t-elle ce qu'on attend ? Rien n'est lu.

import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { join } from "node:path";
import { Phrases, CADENCE } from "../../src-tauri/src/parc/phrases.js";
import { phrases as corpus, produits } from "./corpus.mjs";
import { creerPage } from "./page.mjs";

const [modele, dossier] = process.argv.slice(2);
const eprouver = process.argv.includes("--eprouver");
const ici = import.meta.dirname;
const MICRO = 48000;
const BLOC = 1024; // capture.js
/** Le silence qui clôt une phrase : PAUSE, et le bloc entamé. */
const SILENCE = 0.67;

const REGLAGES = [
  { nom: "actuel" },
  { nom: "entrée de 13 s", images: 1300 },
  { nom: "13 s, faisceau de 1", images: 1300, faisceau: 1 },
  { nom: "trois candidats", candidats: 3 },
  { nom: "trois candidats, 13 s", candidats: 3, images: 1300 },
];
const ORDRES = readFileSync(join(ici, "../../src-tauri/src/parc/voix.rs"), "utf8").match(/const ORDERS: &str = "([^"]+)"/)[1];

const page = creerPage(produits);
const phrases = eprouver
  ? [
      { genre: "nom", texte: "Zoome sur Passerelle", attendu: { nom: "Passerelle" }, voix: "Thomas" },
      { genre: "ordre", texte: "Prairie", attendu: { departement: "Prairie" }, voix: "Jacques" },
      { genre: "conversation", texte: "Bonjour tout le monde, on commence.", attendu: null, voix: "Thomas" },
    ]
  : corpus;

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
async function lire(brut, { images, faisceau, candidats }, noms = []) {
  // Les indices de `run` dans voix.rs, sans noms dans voix.json.
  const indices = `${ORDRES}, ${noms.join(", ")}`;
  lecteur.stdin.write(`${JSON.stringify({ son: brut, indices, images, faisceau, candidats })}\n`);
  const { value, done } = await reponses.next();
  if (done) throw new Error("le lecteur s'est arrêté");
  return JSON.parse(value);
}

/** Une phrase découpée, d'un bout à l'autre : les textes, le délai, et ce qui change à l'écran. */
async function entendre(brut, reglage, liste) {
  const premiere = await lire(brut, reglage);
  const vu = { textes: [premiere.texte], delai: SILENCE + premiere.secondes, effet: null };
  if (!premiere.texte.trim()) return vu;
  if (reglage.candidats) {
    const textes = premiere.texte.split("\n").map((t) => t.trim()).filter(Boolean);
    return { ...vu, textes, ...page.comprendreCandidats(textes, liste) };
  }
  let suite = page.comprendre(premiere.texte, false, liste);
  if (suite.relire) {
    const seconde = await lire(brut, reglage, suite.relire);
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
      : genre === "nom"
        ? // « Gué » est aussi dans « Digue » : la page montre alors une liste, le bon nom en tête.
          (juste?.fiche ?? juste?.liste?.[0]) === attendu.nom
        : attendu.action
          ? juste?.ordre === attendu.action && juste.sens === attendu.sens
          : pareil(
              juste?.liste?.toSorted(),
              produits.filter((p) => Object.entries(attendu).every(([cle, v]) => p[cle] === v)).map((p) => p.nom).toSorted(),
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
const compte = (reglage, genre, classe) => releves.filter((r) => r.reglage === reglage && r.genre === genre && r.classe === classe).length;
const CLASSES = ["bonne", "liste", "sans effet", "mauvaise"];
console.log("| Réglage | Ordres : bonne / liste / sans effet / mauvaise | Noms rares : bonne / liste / sans effet / mauvaise | Conversation déclenchée | Délai médian (s) | Pire (s) |");
console.log("|---|---|---|--:|--:|--:|");
for (const { nom } of REGLAGES) {
  const delais = releves
    .filter((r) => r.reglage === nom && r.genre !== "conversation")
    .flatMap((r) => r.vus.filter((vu) => vu.effet).map((vu) => vu.delai))
    .sort((a, b) => a - b);
  const classes = (genre) => CLASSES.map((classe) => compte(nom, genre, classe)).join(" / ");
  console.log(
    `| ${nom} | ${classes("ordre")} | ${classes("nom")} | ${compte(nom, "conversation", "déclenchée")} | ${s(delais[Math.floor(delais.length / 2)] ?? 0)} | ${s(delais.at(-1) ?? 0)} |`,
  );
}
for (const [titre, garder] of [
  ["Mauvaises actions", (r) => r.classe === "mauvaise" || r.classe === "déclenchée"],
  ["Ordres et noms sans effet", (r) => r.classe === "sans effet"],
]) {
  console.log(`\n${titre} :\n`);
  for (const r of releves.filter(garder))
    console.log(`- [${r.reglage}] « ${r.texte} » (${r.voix}) : ${r.vus.map((vu) => `${vu.textes.map((t) => `« ${t} »`).join(" puis ")} → ${court(vu.effet)}`).join(" ; ")}`);
}
