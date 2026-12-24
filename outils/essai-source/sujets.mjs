// Parcours d'essai (branche jetable) : quels sujets se jouent, et lesquels ne se jouent pas.
//
//   node outils/essai-source/sujets.mjs bilan
//       à la fin du lancement : ce qui s'est joué, d'après les étapes du job (variable ETAPES).

import { appendFileSync, readFileSync } from "node:fs";
import { join } from "node:path";

/** Les sujets de chaque système, et les apps dont chacun a besoin. L'étape d'un sujet s'appelle « joue-<sujet> », avec un suffixe s'il en a plusieurs. */
export const SUJETS = {
  darwin: { micro: [], ecran: ["ouverte"], onglet: ["ouverte"], dock: ["ouverte"], tardive: ["ouverte"], zoom: ["telle-quelle"], source: ["telle-quelle"] },
  win32: {
    source: ["telle-quelle"],
    micro: ["telle-quelle", "ouverte"],
    ecran: ["telle-quelle", "ouverte"],
    onglet: ["telle-quelle"],
    tardive: ["ouverte"],
    voix: ["ouverte"],
    zoom: ["telle-quelle"],
  },
};

/** Ce que demande `sujets.txt`. Un nom inconnu arrête tout : il ne doit pas passer pour un sujet joué. Un sujet de l'autre système se dit. */
export function choisir(texte, systeme) {
  const voulus = texte.split("\n").map((ligne) => ligne.replace(/#.*/, "").trim()).filter(Boolean);
  const [siens, connus] = [Object.keys(SUJETS[systeme]), new Set(Object.values(SUJETS).flatMap(Object.keys))];
  const inconnus = voulus.filter((nom) => !connus.has(nom));
  if (inconnus.length) throw new Error(`sujets.txt : « ${inconnus.join(" », « ")} » n'est pas un sujet`);
  const joues = siens.filter((nom) => !voulus.length || voulus.includes(nom));
  if (!joues.length) throw new Error(`sujets.txt : aucun de ces sujets ne se joue ici (${voulus.join(", ")})`);
  return { joues, laisses: siens.filter((nom) => !joues.includes(nom)), ailleurs: voulus.filter((nom) => !siens.includes(nom)) };
}

export const lireLeChoix = (systeme = process.platform) => choisir(readFileSync(join(import.meta.dirname, "sujets.txt"), "utf8"), systeme);

/** Au journal, et dans le résumé du lancement. */
export function dire(ligne) {
  console.log(ligne);
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${ligne.replace(/^::\w+::/, "")}\n\n`);
}

/** Lancement partiel, ou sujet demandé que ce système ne connaît pas : dit au début, et à la fin. */
export const direLesAbsents = ({ laisses, ailleurs }) => {
  if (ailleurs.length) dire(`::warning::Demandés, mais ce système ne les connaît pas : ${ailleurs.join(", ")}. Rien ne s'est joué pour eux ici.`);
  if (laisses.length) dire(`::warning::LANCEMENT PARTIEL, ce n'est pas une preuve complète. Pas joués : ${laisses.join(", ")}.`);
};

/** Une ligne par sujet : joué ou non, d'après le résultat de ses étapes. */
export function bilan(etapes, { joues, laisses }) {
  const lignes = joues.map((sujet) => {
    const siennes = Object.entries(etapes).filter(([id]) => id === `joue-${sujet}` || id.startsWith(`joue-${sujet}-`));
    const issues = siennes.map(([, { outcome }]) => outcome);
    if (!issues.length || issues.some((issue) => issue === "skipped" || issue === "cancelled")) return { sujet, issue: "PAS JOUÉ en entier" };
    return { sujet, issue: issues.every((issue) => issue === "success") ? "vert" : "ROUGE" };
  });
  return [...lignes, ...laisses.map((sujet) => ({ sujet, issue: "pas demandé" }))];
}

if (process.argv[1] === import.meta.filename) {
  if (process.argv[2] !== "bilan") {
    console.error("usage : sujets.mjs bilan");
    process.exit(2);
  }
  const choix = lireLeChoix();
  const lignes = bilan(JSON.parse(process.env.ETAPES), choix);
  lignes.forEach(({ sujet, issue }) => dire(`${sujet} : ${issue}`));
  direLesAbsents(choix);
  const manques = lignes.filter(({ issue }) => issue.startsWith("PAS JOUÉ"));
  if (manques.length) {
    console.log(`::error::Demandés et pas joués en entier : ${manques.map(({ sujet }) => sujet).join(", ")}`);
    process.exit(1);
  }
  if (!choix.laisses.length) dire("Tous les sujets de ce système se sont joués.");
}
