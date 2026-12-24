// Parcours d'essai de la source (branche jetable) : ce que les deux systèmes partagent.

import { execFile, execFileSync } from "node:child_process";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

export const ID = "fr.gouv.social.alpaga.essai-voix";
/** Le service du trousseau où la source range la clé (`coque/source.rs`). */
export const SERVICE = `${ID}.source`;

/** Jamais sur le poste de quelqu'un : l'app y écrirait dans ses données et dans son trousseau. */
export function seulementSurGitHub() {
  const { GITHUB_ACTIONS, RUNNER_ENVIRONMENT, RUNNER_NAME = "" } = process.env;
  if (GITHUB_ACTIONS !== "true" || RUNNER_ENVIRONMENT !== "github-hosted" || /alpaga/i.test(RUNNER_NAME)) {
    console.error("Seulement sur une machine jetable de GitHub.");
    process.exit(2);
  }
}

export const dormir = (ms) => new Promise((dit) => setTimeout(dit, ms));

/** Attend que `essai` rende quelque chose de vrai, et le rend ; sinon, `null`. */
export async function attendre(essai, secondes = 20, pas = 400) {
  const fin = Date.now() + secondes * 1000;
  for (;;) {
    const rendu = await Promise.resolve().then(essai).catch(() => null);
    if (rendu) return rendu;
    if (Date.now() > fin) return null;
    await dormir(pas);
  }
}

/** Une image non compressée, telle que Windows l'écrit : où commencent ses points, et leur forme. */
function image(octets) {
  const [largeur, hauteur, taille] = [octets.readInt32LE(18), Math.abs(octets.readInt32LE(22)), octets.readUInt16LE(28) / 8];
  if (octets.toString("latin1", 0, 2) !== "BM" || taille < 3) throw new Error("image de l'écran illisible");
  return { largeur, hauteur, taille, debut: octets.readUInt32LE(10), rang: Math.ceil((largeur * taille) / 4) * 4 };
}

/** La part de l'écran qui a changé entre deux images de même taille, de 0 à 1. */
export function change(avant, apres) {
  const [a, b] = [image(avant), image(apres)];
  if (["largeur", "hauteur", "taille"].some((quoi) => a[quoi] !== b[quoi])) throw new Error("l'écran a changé de taille");
  let points = 0;
  for (let y = 0; y < a.hauteur; y++)
    for (let x = 0; x < a.largeur; x++) {
      const ici = y * a.rang + x * a.taille;
      if ([0, 1, 2].some((i) => avant[a.debut + ici + i] !== apres[b.debut + ici + i])) points++;
    }
  return points / (a.largeur * a.hauteur);
}

/** Le numéro d'une fenêtre : elle le garde, même si elle change de place ou de taille. */
export const rang = (fenetre) => fenetre.split("|")[0];

/** Les espaces insécables se lisent comme les autres. */
export const propre = (texte) => texte.replace(/\s+/gu, " ").trim();

/** Un nom exact, ou une expression régulière précédée de « ~ » (`(?i)` en tête : casse libre). */
export function motif(nom) {
  if (!nom.startsWith("~")) return nom;
  const libre = nom.startsWith("~(?i)");
  return new RegExp(nom.slice(libre ? 5 : 1), libre ? "i" : "");
}

/** Une commande du système. Lève si elle échoue, sans répéter ses arguments. */
export function commande(programme, args, options = {}) {
  try {
    return execFileSync(programme, args, { encoding: "utf8", timeout: 60_000, stdio: ["pipe", "pipe", "pipe"], ...options });
  } catch (erreur) {
    throw new Error(`${programme} : ${propre(erreur.stderr || erreur.message.split("\n")[0]).slice(0, 300)}`);
  }
}

/**
 * Un geste demandé à la machine, pas à l'app : trousseau, certificat, proxy. S'il échoue, la faute
 * est à l'essai, et l'erreur le porte.
 */
export const aLaMachine = (geste) => (...args) => {
  const marquer = (erreur) => {
    throw Object.assign(erreur, { faute: "l'essai" });
  };
  try {
    const rendu = geste(...args);
    return rendu instanceof Promise ? rendu.catch(marquer) : rendu;
  } catch (erreur) {
    return marquer(erreur);
  }
};

export const enFond = (programme, args) => execFile(programme, args, { timeout: 60_000 }, () => {});

/** Les fichiers de ces dossiers qui contiennent ce texte. `muets` : ceux que l'app tient fermés. */
export function porteurs(dossiers, texte) {
  const [voulu, large] = [Buffer.from(texte), Buffer.from(texte, "utf16le")];
  const rendu = { trouves: [], lus: 0, muets: 0 };
  const visiter = (dossier) => {
    let entrees = [];
    try {
      entrees = readdirSync(dossier, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entree of entrees) {
      const chemin = join(dossier, entree.name);
      if (entree.isDirectory()) visiter(chemin);
      else if (entree.isFile()) {
        try {
          if (statSync(chemin).size > 64 * 1024 * 1024) throw new Error("trop grand");
          const octets = readFileSync(chemin);
          rendu.lus++;
          if (octets.includes(voulu) || octets.includes(large)) rendu.trouves.push(entree.name);
        } catch {
          rendu.muets++;
        }
      }
    }
  };
  [...new Set(dossiers)].forEach(visiter);
  return rendu;
}
