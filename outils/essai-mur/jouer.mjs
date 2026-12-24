// Essai du mur au lancement (branche jetable) : la vraie app, sur un Windows jetable de GitHub.
//
// Usage : node jouer.mjs machine | node jouer.mjs app <alpaga.exe>
//
// L'app est lancée comme Windows la lance à l'ouverture de session, fenêtre cachée. Le pilote ne
// clique jamais, et ne ramène jamais la fenêtre devant : il regarde l'écran, et tape Échap une fois.
// Aucun compte, aucune clé, aucun produit réel : le mur montre le jeu inventé de l'app.

import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { SORTIR, VENIR, guetter, machine, manques, premierPlanSeul, rien, sorti, tenus, venu } from "./seuils.mjs";

const ID = "fr.gouv.social.alpaga";
const COMME_A_L_OUVERTURE = "--ouverture-de-session";
const dormir = (ms) => new Promise((dit) => setTimeout(dit, ms));
let ratés = 0;
let sansReponse = 0;

// Jamais sur le poste de quelqu'un : l'app y est peut-être déjà, avec ses données.
const { GITHUB_ACTIONS, RUNNER_ENVIRONMENT, RUNNER_NAME = "" } = process.env;
if (process.platform !== "win32" || GITHUB_ACTIONS !== "true" || RUNNER_ENVIRONMENT !== "github-hosted" || /alpaga/i.test(RUNNER_NAME)) {
  console.error("Seulement sur une machine Windows jetable de GitHub.");
  process.exit(2);
}

const fenetre = (geste, pid) => execFileSync("pwsh", ["-NoProfile", "-File", join(import.meta.dirname, "fenetre.ps1"), geste, String(pid)], { encoding: "utf8", timeout: 60_000 });
const etat = (pid) => JSON.parse(fenetre("etat", pid));
const dire = (quoi) => console.log(quoi);

function voir(titre, seuils, etat) {
  dire(`\n== ${titre}`);
  for (const [nom, tenu] of Object.entries(seuils)) dire(`${tenu ? "tenu  " : "MANQUÉ"} ${nom}`);
  dire(`relevé : ${JSON.stringify(etat)}`);
  if (premierPlanSeul(seuils)) {
    dire(`Le mur est là, mais « ${etat.quiDevant} » a gardé le premier plan. Ce n'est pas compté comme un échec du mur.`);
    sansReponse++;
  } else ratés += manques(seuils).length;
}

const config = join(process.env.APPDATA ?? "", ID);
const fichier = join(process.env.LOCALAPPDATA ?? "", ID, "logs", "alpaga.log");
const journal = () => (existsSync(fichier) ? readFileSync(fichier, "utf8") : "");
/** Les lignes de la coque depuis `debut`. Sans compte, elles ne nomment personne. */
const lignes = (debut) => journal().slice(debut).split("\n").filter((ligne) => ligne.includes("coque"));

async function attendre(pid, secondes, seuils) {
  const debut = Date.now();
  for (;;) {
    const lu = etat(pid);
    const duree = (Date.now() - debut) / 1000;
    if (tenus(seuils(lu)) || duree > secondes) return { lu, duree };
    await dormir(250);
  }
}

async function lancer(app, reglages) {
  mkdirSync(config, { recursive: true });
  writeFileSync(join(config, "integrations.json"), JSON.stringify(reglages));
  const debut = journal().length;
  const processus = spawn(app, [COMME_A_L_OUVERTURE], { stdio: "ignore" });
  await new Promise((dit, refuse) => processus.once("spawn", dit).once("error", refuse));
  return { processus, debut };
}

async function quitter(processus) {
  if (processus.exitCode !== null) throw new Error(`l'app s'est fermée d'elle-même (code ${processus.exitCode})`);
  fenetre("quitter", processus.pid);
  for (let i = 0; i < 80 && processus.exitCode === null; i++) await dormir(250);
  if (processus.exitCode === null) throw new Error("l'app tourne encore 20 s après la demande de quitter");
}

async function jouer(app) {
  dire("Premier lancement : la clé est là.");
  const un = await lancer(app, { parc: true, parc_au_lancement: true });
  const { lu, duree } = await attendre(un.processus.pid, VENIR, venu);
  voir(`le mur vient seul, en ${VENIR} s au plus (${duree.toFixed(1)} s)`, venu(lu), lu);
  // Il y est encore cinq secondes après : ce n'était pas un passage.
  await dormir(5000);
  const encore = etat(un.processus.pid);
  voir("il y reste", venu(encore), encore);
  if (premierPlanSeul(venu(encore))) {
    dire("\n== Échap : NON PROUVÉ. L'app n'est pas devant, la touche n'est pas envoyée.");
    sansReponse++;
  } else {
    let parti = true;
    try {
      fenetre("echap", un.processus.pid);
    } catch {
      parti = false;
    }
    const apres = await attendre(un.processus.pid, SORTIR, sorti);
    voir(`Échap, sans un clic, l'en sort en ${SORTIR} s au plus`, { "la touche est partie dans l'app": parti, ...sorti(apres.lu) }, apres.lu);
  }
  dire(`journal :\n${lignes(un.debut).join("\n")}`);
  await quitter(un.processus);

  dire("\nSecond lancement : la même app, le même jeu, sans la clé du lancement.");
  const deux = await lancer(app, { parc: true });
  const fin = Date.now() + guetter(duree) * 1000;
  let vu = etat(deux.processus.pid);
  const dits = () => journal().slice(deux.debut);
  while (Date.now() < fin && tenus(rien(vu, dits()))) {
    await dormir(500);
    vu = etat(deux.processus.pid);
  }
  // Une app en panne ne montrerait rien non plus : elle tourne, et a écrit dans son journal.
  voir(`rien ne s'ouvre en ${guetter(duree)} s`, { ...rien(vu, dits()), "l'app tourne toujours": deux.processus.exitCode === null, "elle a écrit dans son journal": dits().length > 0 }, vu);
  dire(`journal :\n${lignes(deux.debut).join("\n") || "aucune ligne de la coque"}`);
  await quitter(deux.processus);
}

const [quoi, app] = process.argv.slice(2);
if (quoi === "machine") {
  const lu = etat(0);
  voir("la machine, avant de compiler", machine(lu), lu);
} else if (quoi === "app" && app) {
  const avant = etat(0);
  voir("la machine, avant l'app", machine(avant), avant);
  await jouer(app);
} else {
  console.error("Usage : node jouer.mjs machine | node jouer.mjs app <alpaga.exe>");
  process.exit(2);
}
// Un point sans réponse n'est ni un échec, ni une preuve : le lancement n'est pas vert pour autant.
if (ratés) dire(`\n${ratés} seuil(s) manqué(s).`);
if (sansReponse) dire(`\n${sansReponse} point(s) sans réponse : l'essai ne prouve pas tout.`);
if (!ratés && !sansReponse) dire("\nTous les seuils sont tenus.");
process.exit(ratés || sansReponse ? 1 : 0);
