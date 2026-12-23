// Parcours d'essai (branche jetable) : prépare la seconde compilation, sur la copie de la machine de
// GitHub. Jamais commité. Le correctif et les filtres de l'app restent en place ; ce qui change :
//
// - **Mac** : la page du PARC reçoit la sonde (`sonde-page.js`), et la variable
//   ALPAGA_ESSAI_SANS_BARRIERE saute le correctif, pour le témoin ;
// - **Windows** : la politique de la page n'interdit plus ni le micro ni l'écran, pour voir ce que
//   font les filtres quand la demande leur parvient ; la même variable laisse passer l'écran.

import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { seulementSurGitHub } from "./commun.mjs";

const SANS = 'std::env::var_os("ALPAGA_ESSAI_SANS_BARRIERE")';

/** Remplace un texte qui doit être là une fois, et une seule. */
function changer(texte, avant, apres) {
  const morceaux = texte.split(avant);
  if (morceaux.length !== 2) throw new Error(`« ${avant} » : ${morceaux.length - 1} trouvé(s), un seul attendu`);
  return morceaux.join(apres);
}

export const changements = {
  darwin: {
    "src-tauri/src/coque/vue.rs": (texte) =>
      changer(texte, "if let Err(error) = webkit::close_captures(&view, devices)", `if ${SANS}.is_none()\n            && let Err(error) = webkit::close_captures(&view, devices)`),
  },
  win32: {
    "src-tauri/src/coque/regles.rs": (texte) =>
      changer(changer(texte, 'open("microphone", Asked::Microphone)', '"microphone=(self)".to_owned(), "display-capture=(self)".to_owned()'), /^ +"display-capture",\r?\n(?= +"encrypted-media")/m, ""),
    "src-tauri/src/coque/vue/webview2.rs": (texte) => {
      const debut = texte.indexOf("capture d'écran refusée");
      if (debut < 0) throw new Error("filtre de l'écran introuvable");
      const fin = texte.indexOf("})),", debut);
      return texte.slice(0, debut) + changer(texte.slice(debut, fin), "args.SetCancel(true)", `args.SetCancel(${SANS}.is_none())`) + texte.slice(fin);
    },
  },
};

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  seulementSurGitHub();
  for (const [fichier, faire] of Object.entries(changements[process.platform])) writeFileSync(fichier, faire(readFileSync(fichier, "utf8")));
  if (process.platform === "darwin") appendFileSync("src-tauri/src/parc/mur.js", `\n${readFileSync(join(import.meta.dirname, "sonde-page.js"), "utf8")}`);
}
