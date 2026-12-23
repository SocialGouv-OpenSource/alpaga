// Parcours d'essai de la source (branche jetable) : ouvre le micro dans la politique que la coque
// donne à ses pages, pour savoir ce que fait le filtre de la vue quand la demande lui parvient. Le
// filtre ne change pas. Appliqué par le workflow après le parcours, sur sa copie ; jamais commité.

import { readFileSync, writeFileSync } from "node:fs";
import { seulementSurGitHub } from "./commun.mjs";

seulementSurGitHub();
const fichier = "src-tauri/src/coque/regles.rs";
const avant = 'open("microphone", Asked::Microphone)';
const morceaux = readFileSync(fichier, "utf8").split(avant);
if (morceaux.length !== 2) throw new Error(`« ${avant} » : ${morceaux.length - 1} trouvé(s), un seul attendu`);
writeFileSync(fichier, morceaux.join('"microphone=(self)".to_owned()'));
