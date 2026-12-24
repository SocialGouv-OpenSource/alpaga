// Essai jetable : voir tourner l'app d'essai avec la voix, sous Windows.
//
//   node voir.mjs verifier <phrase.wav> <travail>       avant de compiler : la machine sait-elle le faire ?
//   node voir.mjs installer <installateur.exe>          en silence, sans élévation
//   node voir.mjs cle <travail>                         sans compte, en démo : la clé du poste, saisie, gardée, supprimée
//   node voir.mjs jouer <modele> <travail>              l'app installée charge le modèle et lit la phrase
//
// Le son passe par le vrai chemin du micro : la page demande le micro, la coque l'accorde, et
// WebView2 rend un micro inventé, dont le son est un fichier. L'app est telle quelle.

import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { lookup } from "node:dns/promises";
import { createServer } from "node:http";
import { availableParallelism, cpus } from "node:os";
import { join, resolve } from "node:path";
import { chromium } from "@playwright/test";
import { attendre, commande, propre, seulementSurGitHub } from "./commun.mjs";
import { jouer } from "./flux.mjs";
import { HOTE, grist, jouerLaCle } from "./flux-cle.mjs";
import { posteWindows } from "./poste-windows.mjs";

seulementSurGitHub();
const [geste, ...reste] = process.argv.slice(2);
const NOM = "Alpaga Essai Voix";
const APP = join(process.env.LOCALAPPDATA, NOM, "alpaga-essai-voix.exe");
/** La première façon passe si le navigateur sait lire le fichier depuis son bac à sable. */
const FACONS = { "bac à sable gardé": [], "bac à sable du navigateur ouvert, pour l'essai": ["--no-sandbox"] };
const options = (son, plus) => ["--use-fake-device-for-media-stream", `--use-file-for-fake-audio-capture=${son}`, ...plus];
let echecs = 0;
const voir = (quoi, bon) => {
  if (!bon) echecs++;
  console.log(bon ? `OK : ${quoi}` : `::error::ÉCHEC : ${quoi}`);
  return !!bon;
};
const dire = (quoi) => console.log(`OBSERVÉ : ${quoi}`);

/** La phrase, puis trois secondes de silence : le micro inventé rejoue le fichier en boucle. */
function preparerLeSon(source, travail) {
  const octets = readFileSync(source);
  const son = octets.subarray(octets.indexOf("data") + 8);
  const [avant, apres] = [Buffer.alloc(32_000), Buffer.alloc(32_000 * 3)];
  const donnees = Buffer.concat([avant, son, apres]);
  const tete = Buffer.alloc(44);
  tete.write("RIFF", 0);
  tete.writeUInt32LE(36 + donnees.length, 4);
  tete.write("WAVEfmt ", 8);
  tete.writeUInt32LE(16, 16);
  tete.writeUInt16LE(1, 20);
  tete.writeUInt16LE(1, 22);
  tete.writeUInt32LE(16_000, 24);
  tete.writeUInt32LE(32_000, 28);
  tete.writeUInt16LE(2, 32);
  tete.writeUInt16LE(16, 34);
  tete.write("data", 36);
  tete.writeUInt32LE(donnees.length, 40);
  const fichier = join(travail, "micro.wav");
  writeFileSync(fichier, Buffer.concat([tete, donnees]));
  return fichier;
}

/** Edge a le même moteur que WebView2 : entend-il la phrase, et ses silences ? */
async function ecouterAvecEdge(son, plus) {
  const serveur = createServer((_, rep) => rep.end("<!doctype html><title>essai</title>")).listen(0, "127.0.0.1");
  await new Promise((pret) => serveur.once("listening", pret));
  const adresse = `http://127.0.0.1:${serveur.address().port}`;
  const navigateur = await chromium.launch({ channel: "msedge", chromiumSandbox: !plus.length, args: options(son, plus) });
  try {
    const contexte = await navigateur.newContext();
    await contexte.grantPermissions(["microphone"], { origin: adresse });
    const page = await contexte.newPage();
    await page.goto(adresse);
    return await page.evaluate(async () => {
      const flux = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } });
      const contexte = new AudioContext();
      await contexte.resume();
      const oreille = contexte.createAnalyser();
      oreille.fftSize = 2048;
      contexte.createMediaStreamSource(flux).connect(oreille);
      const [bloc, niveaux] = [new Float32Array(2048), []];
      for (let i = 0; i < 160; i++) {
        await new Promise((suite) => setTimeout(suite, 50));
        oreille.getFloatTimeDomainData(bloc);
        niveaux.push(Math.sqrt(bloc.reduce((somme, x) => somme + x * x, 0) / bloc.length));
      }
      // La plus longue suite de blocs forts, en secondes : une phrase, pas le bip du micro inventé.
      let [suite, longue] = [0, 0];
      for (const [i] of niveaux.entries()) {
        suite = Math.max(...niveaux.slice(Math.max(0, i - 4), i + 1)) > 0.01 ? suite + 1 : 0;
        longue = Math.max(longue, suite);
      }
      return { fort: Math.max(...niveaux), silences: niveaux.filter((n) => n < 0.004).length / niveaux.length, phrase: longue * 0.05 };
    });
  } finally {
    await navigateur.close();
    serveur.close();
  }
}

if (geste === "verifier") {
  const [source, travail] = reste.map((chemin) => resolve(chemin));
  mkdirSync(travail, { recursive: true });
  const session = commande("pwsh", ["-NoProfile", "-File", join(import.meta.dirname, "session.ps1")]).trim();
  dire(session);
  // Le nombre de fils se déduit : l'app ne l'écrit pas (`parc/voix.rs`, au chargement du modèle).
  dire(`processeur : ${cpus()[0].model.trim()}, ${availableParallelism()} fils ; l'app en donne ${Math.min(availableParallelism(), 6)} à la voix (déduit)`);
  // Le nom inventé ne doit mener nulle part, et le dire vite : l'app abandonne au bout de 10 s.
  const depart = Date.now();
  const adresse = await lookup(HOTE).then(({ address }) => address, (erreur) => erreur.code);
  const duree = Date.now() - depart;
  dire(`${HOTE} : ${adresse}, en ${duree} ms`);
  voir("le serveur inventé n'existe pas, et la machine le dit en moins de 5 s", adresse === "ENOTFOUND" && duree < 5000);
  voir("la session est à l'écran et ouverte, pour la coque", session.includes("niveau 1, 0|1 "));
  const son = preparerLeSon(source, travail);
  let retenue = null;
  for (const [nom, plus] of Object.entries(FACONS)) {
    const lu = await ecouterAvecEdge(son, plus).catch((erreur) => ({ erreur: propre(erreur.message).slice(0, 200) }));
    dire(`Edge, ${nom} : ${JSON.stringify(lu)}`);
    if (lu.fort > 0.02 && lu.silences > 0.2 && lu.phrase > 0.6) {
      retenue = nom;
      break;
    }
  }
  if (voir("Edge entend la phrase par son micro inventé", !!retenue)) writeFileSync(join(travail, "facon.txt"), retenue);
}

if (geste === "installer") {
  const setup = resolve(reste[0]);
  const manifeste = /requestedExecutionLevel[^>]*level="(\w+)"/.exec(readFileSync(setup, "latin1"))?.[1];
  voir(`l'installateur ne demande pas d'élévation (${manifeste})`, manifeste === "asInvoker");
  const depart = Date.now();
  commande(setup, ["/S"], { timeout: 180_000 });
  dire(`installée en ${((Date.now() - depart) / 1000).toFixed(1)} s`);
  voir("l'app est dans le dossier de la personne", await attendre(() => existsSync(APP), 30));
  const cle = `Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${NOM}`;
  const inscrite = (ruche) => {
    try {
      return !!commande("reg", ["query", `${ruche}\\${cle}`]);
    } catch {
      return false;
    }
  };
  voir("elle est inscrite pour cette personne, pas pour la machine", inscrite("HKCU") && !inscrite("HKLM"));
  voir("rien dans Program Files", ![process.env.ProgramFiles, process.env["ProgramFiles(x86)"]].some((dossier) => existsSync(join(dossier, NOM))));
}

if (geste === "cle") {
  const travail = resolve(reste[0]);
  const poste = posteWindows({ app: APP, sortie: travail, travail });
  poste.menage();
  await poste.preparer();
  mkdirSync(poste.config, { recursive: true });
  writeFileSync(join(poste.config, "integrations.json"), JSON.stringify({ parc: true }));
  writeFileSync(join(poste.config, "grist.json"), JSON.stringify(grist));
  await jouerLaCle(poste, { voir, dire });
}

if (geste === "jouer") {
  const [modele, travail] = reste.map((chemin) => resolve(chemin));
  const facon = readFileSync(join(travail, "facon.txt"), "utf8");
  dire(`le micro inventé, ${facon}`);
  const poste = posteWindows({ app: APP, sortie: travail, travail, enPlus: options(join(travail, "micro.wav"), FACONS[facon]).join(" ") });
  poste.menage();
  await poste.preparer();
  mkdirSync(poste.config, { recursive: true });
  writeFileSync(join(poste.config, "integrations.json"), JSON.stringify({ parc: true }));
  const empreintes = Object.fromEntries(readdirSync(modele).map((nom) => [nom, createHash("sha256").update(readFileSync(join(modele, nom))).digest("hex")]));
  writeFileSync(join(poste.config, "voix.json"), JSON.stringify({ modele, empreintes, entree: 13 }));
  await jouer(poste, { voir, dire });
}
process.exit(echecs ? 1 : 0);
