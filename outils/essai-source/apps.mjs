// Parcours d'essai (branche jetable) : les deux apps d'un lancement, « telle-quelle » et « ouverte »
// (barrières ouvertes et sondes, `ouvrir-les-barrieres.mjs`). Les compiler prend 13 à 16 minutes :
// tant que rien de ce qui y entre ne change, elles se reprennent du cache de GitHub.
//
//   node outils/essai-source/apps.mjs plan
//       les sujets à jouer, les apps qu'ils demandent, leurs clés et la version de Rust ;
//   node outils/essai-source/apps.mjs recues
//       ce que le cache a rendu : la bonne app, entière, ou rien ;
//   node outils/essai-source/apps.mjs compiler <telle-quelle|ouverte>
//       la compile et la met à sa place. « telle-quelle » d'abord : l'autre change les sources.
//
// La clé prend tout ce qui est suivi par git, sauf ce qui est sûr de ne pas entrer dans l'app : un
// dossier nouveau change donc la clé. Elle doit être exacte : jamais d'app d'un autre code.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, cpSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { commande, seulementSurGitHub } from "./commun.mjs";
import { ouvertes } from "./ouvrir-les-barrieres.mjs";
import { SUJETS, dire, direLesAbsents, lireLeChoix } from "./sujets.mjs";

export const APPS = ["telle-quelle", "ouverte"];
const DOSSIER = "apps-essai";
const place = (nom, ...reste) => join(DOSSIER, nom, ...reste);

/** Compiler vite : le parcours regarde ce que fait l'app, pas sa vitesse. Tout ceci entre dans la clé. */
const VITE = { CARGO_PROFILE_RELEASE_LTO: "off", CARGO_PROFILE_RELEASE_OPT_LEVEL: "1", CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "16" };
export const COMPILATION = {
  darwin: {
    // Sans « strip » : si l'app s'arrête d'elle-même, le rapport de macOS peut nommer ses fonctions.
    env: { ...VITE, APPLE_SIGNING_IDENTITY: "-", CARGO_PROFILE_RELEASE_STRIP: "none" },
    options: { "telle-quelle": ["--target", "aarch64-apple-darwin", "--bundles", "app"], ouverte: ["--target", "aarch64-apple-darwin", "--bundles", "app"] },
    produit: "src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Alpaga.app",
    app: "Alpaga.app",
    binaire: "Alpaga.app/Contents/MacOS/alpaga",
  },
  win32: {
    env: { ...VITE, AWS_LC_SYS_PREBUILT_NASM: "1" },
    options: { "telle-quelle": ["--no-bundle"], ouverte: ["--no-bundle"] },
    produit: "src-tauri/target/release/alpaga.exe",
    app: "alpaga.exe",
    binaire: "alpaga.exe",
  },
};

/** Ce qui n'entre pas dans l'app. Tout le reste change la clé. */
const DEHORS = /^(docs|e2e|tui|outils|\.github|\.vscode|\.claude)\/|^([^/]+\.md|LICENSE|\.gitignore|clippy\.toml|playwright\.config\.ts|vitest\.config\.ts)$/;
/** Les variables qui changent une compilation. */
const VARIABLES = /^(CARGO|RUST|TAURI|VITE|APPLE|AWS_LC|MACOSX|CMAKE|SDKROOT|NODE_ENV|CC|CXX|CFLAGS|CXXFLAGS|LDFLAGS)/;

const empreinte = (...morceaux) => createHash("sha256").update(JSON.stringify(morceaux)).digest("hex");
const git = (...args) => commande("git", args, { maxBuffer: 64 * 1024 * 1024 });

/** Les fichiers de l'app au commit : « mode type empreinte chemin ». */
export const entrees = (lignes) => lignes.filter((ligne) => !DEHORS.test(ligne.split("\t")[1]));

/** Les deux clés. `ouvertes` : le texte des fichiers changés, plutôt que le programme qui les change. */
export function cles({ systeme, lignes, changes, rust, image, node, env }) {
  const { env: siennes, options } = COMPILATION[systeme];
  const autour = Object.entries({ ...env, ...siennes }).filter(([nom]) => VARIABLES.test(nom)).sort(([a], [b]) => (a < b ? -1 : 1));
  const commun = [systeme, image, rust, node, autour, entrees(lignes)];
  return {
    "telle-quelle": `essai-app-${systeme}-telle-quelle-${empreinte(commun, options["telle-quelle"]).slice(0, 32)}`,
    ouverte: `essai-app-${systeme}-ouverte-${empreinte(commun, options.ouverte, changes).slice(0, 32)}`,
  };
}

/** La version de Rust que « stable » installerait. Sans elle, pas de clé : tout se compile. */
async function rustStable() {
  const canal = await fetch("https://static.rust-lang.org/dist/channel-rust-stable.toml", { signal: AbortSignal.timeout(30_000) });
  const version = canal.ok && /^\[pkg\.rust\]\nversion = "(\d+\.\d+\.\d+) /m.exec(await canal.text())?.[1];
  if (!version) throw new Error("version illisible");
  return version;
}

const rendre = (valeurs) => {
  const texte = Object.entries(valeurs).map(([nom, valeur]) => `${nom}=${valeur}\n`).join("");
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, texte);
};

export async function plan(systeme) {
  const choix = lireLeChoix(systeme);
  const { joues } = choix;
  const voulues = APPS.filter((nom) => joues.some((sujet) => SUJETS[systeme][sujet].includes(nom)));
  dire(`Sujets à jouer : ${joues.join(", ")}. Apps demandées : ${voulues.join(", ") || "aucune"}.`);
  direLesAbsents(choix);
  const { ImageOS, ImageVersion } = process.env;
  let [rust, siennes] = ["stable", {}];
  try {
    if (!ImageOS || !ImageVersion) throw new Error("l'image de la machine ne dit pas sa version");
    rust = await rustStable();
    siennes = cles({ systeme, lignes: git("ls-tree", "-r", "HEAD").trim().split("\n"), changes: ouvertes(systeme), rust, image: `${ImageOS} ${ImageVersion}`, node: process.version, env: process.env });
    dire(`Rust ${rust}, image ${ImageOS} ${ImageVersion}, Node ${process.version}`);
  } catch (erreur) {
    [rust, siennes] = ["stable", {}];
    dire(`::warning::Pas de clé (${erreur.message}) : tout se compile, et rien n'est gardé.`);
  }
  rendre({
    rust,
    ...Object.fromEntries(joues.map((sujet) => [sujet, "oui"])),
    // Une clé vide : l'app ne se cherche pas dans le cache, et ne s'y met pas.
    ...Object.fromEntries(voulues.map((nom) => [`cle-${nom}`, siennes[nom] ?? ""])),
    voulues: voulues.join(" "),
  });
}

const somme = (fichier) => createHash("sha256").update(readFileSync(fichier)).digest("hex");

/** L'app rendue par le cache est-elle celle de cette clé, entière ? Sinon, ce qui ne va pas. */
export function defaut(systeme, nom, cle) {
  if (!existsSync(place(nom, "origine.json"))) return "absente du cache";
  const origine = JSON.parse(readFileSync(place(nom, "origine.json"), "utf8"));
  if (origine.cle !== cle) return "gardée sous une autre clé";
  if (somme(place(nom, COMPILATION[systeme].binaire)) !== origine.somme) return "abîmée";
  if (systeme === "darwin") {
    try {
      commande("codesign", ["--verify", "--deep", "--strict", place(nom, "Alpaga.app")]);
    } catch (erreur) {
      return `sa signature ne se vérifie pas (${erreur.message})`;
    }
  }
  return null;
}

export function recues(systeme) {
  const { VOULUES = "", CLE_TELLE_QUELLE = "", CLE_OUVERTE = "" } = process.env;
  const siennes = { "telle-quelle": CLE_TELLE_QUELLE, ouverte: CLE_OUVERTE };
  const manquent = VOULUES.split(" ").filter(Boolean).filter((nom) => {
    const raison = siennes[nom] ? defaut(systeme, nom, siennes[nom]) : "pas de clé";
    if (raison) {
      // Une app qui ne va pas ne reste pas à la place d'une bonne.
      rmSync(place(nom), { recursive: true, force: true });
      dire(`App « ${nom} » NEUVE, à compiler : ${raison}. Clé ${siennes[nom] || "aucune"}`);
      return true;
    }
    const { commit, lancement, date } = JSON.parse(readFileSync(place(nom, "origine.json"), "utf8"));
    dire(`App « ${nom} » GARDÉE, compilée au commit ${commit} par le lancement ${lancement}, le ${date}. Clé ${siennes[nom]}`);
    return false;
  });
  rendre({ compiler: manquent.length ? "oui" : "non", ...Object.fromEntries(manquent.map((nom) => [nom, "neuve"])) });
}

function compiler(systeme, nom, cle) {
  const { env, options, produit, app, binaire } = COMPILATION[systeme];
  if (nom === "ouverte") for (const [fichier, texte] of Object.entries(ouvertes(systeme))) writeFileSync(fichier, texte);
  // Sous Windows, npm est un fichier de commandes : il lui faut un shell. Aucun argument ne vient du dehors.
  execFileSync("npm", ["run", "tauri", "build", "--", ...options[nom]], { stdio: "inherit", env: { ...process.env, ...env }, shell: systeme === "win32" });
  rmSync(place(nom), { recursive: true, force: true });
  mkdirSync(place(nom), { recursive: true });
  if (systeme === "darwin") commande("ditto", [produit, place(nom, app)]);
  else cpSync(produit, place(nom, app));
  const { GITHUB_SHA = "inconnu", GITHUB_RUN_ID = "inconnu" } = process.env;
  // En dernier : sa présence dit que l'app est entière.
  writeFileSync(place(nom, "origine.json"), JSON.stringify({ cle, somme: somme(place(nom, binaire)), commit: GITHUB_SHA, lancement: GITHUB_RUN_ID, date: new Date().toISOString() }, null, 2));
  dire(`App « ${nom} » compilée : ${(statSync(place(nom, binaire)).size / 1e6).toFixed(0)} Mo avant compression. Clé ${cle || "aucune, elle n'est pas gardée"}`);
}

if (process.argv[1] === import.meta.filename) {
  seulementSurGitHub();
  const [geste, nom] = process.argv.slice(2);
  if (geste === "plan") await plan(process.platform);
  else if (geste === "recues") recues(process.platform);
  else if (geste === "compiler" && APPS.includes(nom)) compiler(process.platform, nom, process.env.CLE ?? "");
  else {
    console.error("usage : apps.mjs plan | recues | compiler <telle-quelle|ouverte>");
    process.exit(2);
  }
}
