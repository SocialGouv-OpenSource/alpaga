// Essai du mur au lancement (branche jetable) : la vraie app, sur un Windows jetable de GitHub.
//
// Usage : node jouer.mjs machine | node jouer.mjs app <alpaga.exe>
//
// L'app est lancée comme Windows la lance à l'ouverture de session, fenêtre cachée. Le pilote ne
// ramène jamais la fenêtre devant : il regarde l'écran, et tape Échap une fois. Il ne clique qu'une
// fois, sur l'onglet du chat, et seulement après la preuve d'Échap.
// Aucun compte, aucune clé, aucun produit réel : le mur montre le jeu inventé de l'app.

import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { SORTIR, VENIR, auChat, ditEteinte, fermee, guetter, machine, manques, posee, premierPlanSeul, rien, sorti, sousLaBarre, tenus, venu } from "./seuils.mjs";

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

const fenetre = (geste, pid, ...ou) => execFileSync("pwsh", ["-NoProfile", "-File", join(import.meta.dirname, "fenetre.ps1"), geste, String(pid), ...ou.map(String)], { encoding: "utf8", timeout: 60_000 });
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
    dire("\n== Échap et le retour au chat : NON PROUVÉS. L'app n'est pas devant, rien n'est envoyé.");
    sansReponse++;
  } else {
    let parti = true;
    let avant = journal().length;
    const depuis = () => journal().slice(avant);
    try {
      fenetre("echap", un.processus.pid);
    } catch {
      parti = false;
    }
    const libre = (lu) => ({ ...sorti(lu), ...sousLaBarre(depuis()) });
    const apres = await attendre(un.processus.pid, SORTIR, libre);
    const prouve = { "la touche est partie dans l'app": parti, ...libre(apres.lu) };
    voir(`Échap, sans un clic, l'en sort en ${SORTIR} s au plus`, prouve, apres.lu);
    if (tenus(prouve)) {
      // La barre finit là où la page commence ; l'onglet du chat est le premier.
      const { y } = posee(depuis());
      avant = journal().length;
      let clique = true;
      try {
        fenetre("clic", un.processus.pid, 48, Math.max(4, y - 20));
      } catch {
        clique = false;
      }
      const retour = (lu) => auChat(lu, depuis());
      const fini = await attendre(un.processus.pid, SORTIR, retour);
      voir(`un clic sur l'onglet du chat le remet devant en ${SORTIR} s au plus`, { "le clic est parti dans l'app": clique, ...retour(fini.lu) }, fini.lu);
    } else dire("\nLe clic sur l'onglet du chat n'est pas joué : Échap n'est pas prouvé.");
  }
  dire(`journal :\n${lignes(un.debut).join("\n")}`);
  await quitter(un.processus);

  dire("\nSecond lancement : la même app, le même jeu, sans la clé du lancement.");
  // Une app en panne ne montrerait rien non plus : elle tourne, et a écrit dans son journal.
  await guette(app, { parc: true }, guetter(duree), rien, (dits) => ({ "elle a écrit dans son journal": dits.length > 0 }));

  dire("\nTroisième lancement : la clé est là, pour une intégration éteinte et pour une que l'app ne connaît pas.");
  const lus = await guette(app, { parc: false, parc_au_lancement: true, inconnue: true, inconnue_au_lancement: true }, guetter(duree), fermee, ditEteinte);
  // Constaté, pas un seuil : l'app ne parcourt que les intégrations qu'elle connaît.
  const inconnue = lus.split("\n").filter((une) => une.includes("inconnue"));
  dire(`Pour la clé inconnue, le journal dit : ${inconnue.join(" / ") || "rien"}`);
}

/**
 * Lance l'app et la regarde tout ce temps, même après un défaut : c'est le premier relevé fautif qui
 * compte, et le dernier s'écrit aussi. Rend ce que le journal a dit.
 */
async function guette(app, reglages, secondes, seuils, alaFin) {
  const { processus, debut } = await lancer(app, reglages);
  const dits = () => journal().slice(debut);
  const fin = Date.now() + secondes * 1000;
  let [fautif, vu, relevés, devant] = [null, null, 0, 0];
  do {
    vu = etat(processus.pid);
    relevés++;
    devant += vu.devantCachee ? 1 : 0;
    if (!tenus(seuils(vu, dits()))) fautif ??= vu;
    await dormir(500);
  } while (Date.now() < fin);
  const juge = fautif ?? vu;
  voir(`rien ne s'ouvre en ${secondes} s (${relevés} relevés)`, { ...seuils(juge, dits()), ...alaFin(dits()), "l'app tourne toujours": processus.exitCode === null }, juge);
  if (fautif) dire(`dernier relevé : ${JSON.stringify(vu)}`);
  // Constaté, pas un seuil : cela ne vient pas de l'ouverture au lancement.
  dire(`Fenêtre cachée, mais premier plan à l'app : ${devant} relevé(s) sur ${relevés}, le dernier : ${vu.devantCachee}`);
  dire(`journal :\n${lignes(debut).join("\n") || "aucune ligne de la coque"}`);
  await quitter(processus);
  return dits();
}

const [quoi, app] = process.argv.slice(2);
if (quoi === "machine") {
  const lu = etat(0);
  // Un programme quelconque, le pilote : tout ce qui lit une fenêtre a tourné avant de compiler.
  etat(process.pid);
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
