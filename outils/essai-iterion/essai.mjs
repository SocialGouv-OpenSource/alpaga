#!/usr/bin/env node
// Essai d'iterion sur une machine de GitHub : un workflow d'un seul nœud, sans outil,
// sur vingt conversations fictives, contre un faux serveur sur la machine elle-même.
// Aucun secret, aucun modèle, aucun vrai message. À ne pas lancer sur un poste : rien
// n'y confine iterion.
//
//   node outils/essai-iterion/essai.mjs <mesures.json> [appel-direct]
//
// Mesure : iterion démarre-t-il, en combien de temps, qu'écrit-il et où, qu'essaie-t-il
// de joindre, que reste-t-il après un arrêt brutal. Le journal ne montre que des noms de
// fichiers, des tailles et des nombres, jamais un contenu.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

if (process.env.GITHUB_ACTIONS !== "true") {
  console.error("Cet essai ne se lance que sur une machine de GitHub.");
  process.exit(2);
}

const [sortieMesures = "mesures.json", appelDirect] = process.argv.slice(2);
const ICI = import.meta.dirname;
const MAC = process.platform === "darwin";
const { envois } = JSON.parse(fs.readFileSync(path.join(ICI, "envois.json"), "utf8"));

// Version, tailles et empreintes : celles de src-tauri/src/iterion/pin.rs dans la PR #1024.
const VERSION = "v7.60.0";
const EPINGLES = {
  "linux-x64": ["iterion-linux-amd64", 163750050, "c6e83457f9d566d91c6734ae613289658e906d72463bc7b61bec2ae413b54e66beceb754a7aa51a89e9bac5fa6d260d3"],
  "darwin-arm64": ["iterion-darwin-arm64", 156011474, "3a001b2bc7c6108d1f39f3a5752c47c4408ed32832938c877f770787722e9289b4f48031b0c70178ecbe1490c8763d69"],
  "darwin-x64": ["iterion-darwin-amd64", 166902304, "97c2fac60f28a80aa03ea6a28f4a37e4f2c1454ee38abcbd82bf7cc5f677ac901a9ce007bdc90f022c6b6279320348df"],
};
const CLE = "cle-fictive-de-l-essai";
const TEMOIN = "REPONSE-TEMOIN";

// Hors du dossier personnel : l'essai sous confinement interdit celui-ci.
const RACINE = fs.realpathSync(fs.mkdtempSync(path.join(MAC ? "/private/tmp" : "/tmp", "essai-iterion-")));
const dossier = (nom) => {
  const d = path.join(RACINE, nom);
  fs.mkdirSync(d, { recursive: true, mode: 0o700 });
  return d;
};
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
const arrondi = (n) => Math.round(n * 10) / 10;
const mediane = (l) => [...l].sort((a, b) => a - b)[Math.floor(l.length / 2)];
const resumeTemps = (l) => (l.length ? { nombre: l.length, min: arrondi(Math.min(...l)), mediane: arrondi(mediane(l)), max: arrondi(Math.max(...l)) } : null);
const mesures = {};
const noter = (cle, valeur) => {
  mesures[cle] = valeur;
  console.log(`\n=== ${cle}\n${JSON.stringify(valeur, null, 1)}`);
  fs.writeFileSync(sortieMesures, JSON.stringify(mesures, null, 2));
};

// ------------------------------------------------------------------ faux serveur

/** Les demandes reçues : des nombres et des noms, pas le texte. */
const demandes = [];
const faux = http.createServer(async (req, res) => {
  const arrivee = performance.now();
  const blocs = [];
  for await (const bloc of req) blocs.push(bloc);
  const corps = Buffer.concat(blocs);
  let demande = {};
  try {
    demande = JSON.parse(corps);
  } catch {
    // Une demande sans corps JSON est comptée, sans plus.
  }
  const messages = demande.messages ?? [];
  const taille = (role) =>
    messages.filter((m) => m.role === role).reduce((n, m) => n + (typeof m.content === "string" ? m.content : JSON.stringify(m.content ?? "")).length, 0);
  const texte = corps.toString("utf8");
  const vue = {
    chemin: `${req.method} ${req.url}`,
    arrivee,
    modele: demande.model,
    octets: corps.length,
    systeme: taille("system"),
    utilisateur: taille("user"),
    messages: messages.length,
    outils: (demande.tools ?? []).map((o) => o.function?.name),
    flux: demande.stream === true,
    cle: req.headers.authorization === `Bearer ${CLE}`,
    agent: req.headers["user-agent"],
    // Ce que l'outil ajouterait de la machine.
    nomDeMachine: texte.includes(os.hostname()),
    utilisateurDuSysteme: texte.includes(os.userInfo().username),
    cheminDeLEssai: texte.includes(RACINE),
  };
  demandes.push(vue);
  if (req.url !== "/v1/chat/completions") return void res.writeHead(404).end("{}");
  if (demande.model === "essai-lent") return; // la réponse ne vient jamais
  const reponse = `${TEMOIN} En bref : conversation fictive.`;
  const outil = demande.tools?.length === 1 ? demande.tools[0].function.name : null;
  res.writeHead(200, { "Content-Type": "text/event-stream" });
  const morceau = (delta, fin = null) => res.write(`data: ${JSON.stringify({ id: "essai", object: "chat.completion.chunk", model: demande.model, choices: [{ index: 0, delta, finish_reason: fin }] })}\n\n`);
  if (outil) {
    morceau({ role: "assistant", tool_calls: [{ index: 0, id: "appel-1", type: "function", function: { name: outil, arguments: JSON.stringify({ texte: reponse }) } }] });
    morceau({}, "tool_calls");
  } else {
    morceau({ role: "assistant", content: demande.response_format ? JSON.stringify({ texte: reponse }) : reponse });
    morceau({}, "stop");
  }
  res.write(`data: ${JSON.stringify({ id: "essai", object: "chat.completion.chunk", model: demande.model, choices: [], usage: { prompt_tokens: 10, completion_tokens: 10, total_tokens: 20 } })}\n\n`);
  res.end("data: [DONE]\n\n");
  vue.fin = performance.now();
});

/** Un mandataire qui note l'hôte demandé et refuse : tout ce qui n'est pas ce poste y passe. */
const refusees = [];
const mandataire = http.createServer((req, res) => {
  refusees.push(`${req.method} ${req.url}`);
  res.writeHead(403).end();
});
mandataire.on("connect", (req, socket) => {
  refusees.push(`CONNECT ${req.url}`);
  socket.on("error", () => {});
  socket.end("HTTP/1.1 403 Forbidden\r\n\r\n");
});
const ecouter = (s) => new Promise((r) => s.listen(0, "127.0.0.1", () => r(s.address().port)));
const PORT = await ecouter(faux);
const PORT_MANDATAIRE = await ecouter(mandataire);

// ------------------------------------------------------------------ lancer iterion

let binaire;
/** Comme #1024 : un environnement vidé, puis quelques variables. Sans PATH ni HOME. */
function environnement(maison, { mandate = true, plus = {} } = {}) {
  const env = {
    ITERION_HOME: maison,
    TMPDIR: dossier("tmp"),
    OPENAI_COMPATIBLE_BASE_URL: `http://127.0.0.1:${PORT}`,
    OPENAI_COMPATIBLE_API_KEY: CLE,
    ITERION_LLM_ENDPOINT_ALLOW_PRIVATE: "1",
    ...plus,
  };
  if (mandate) env.HTTPS_PROXY = env.HTTP_PROXY = `http://127.0.0.1:${PORT_MANDATAIRE}`;
  return env;
}

const enfants = (pid) => {
  const lignes = spawnSync("ps", ["-axo", "pid=,ppid=,rss=,comm="], { encoding: "utf8" }).stdout.split("\n").map((l) => l.trim().split(/\s+/));
  const suite = new Set([String(pid)]);
  for (let i = 0; i < 4; i++) for (const [p, parent] of lignes) if (suite.has(parent)) suite.add(p);
  return lignes.filter(([p]) => suite.has(p)).map(([p, , rss, ...nom]) => ({ pid: p, rss: Number(rss), nom: path.basename(nom.join(" ")) }));
};

/** Lance une commande dans son groupe de processus ; rend le code, les sorties et la durée. */
function lancer(argv, { env, cwd, limite = 60_000, suivre = false, pendant } = {}) {
  return new Promise((finir) => {
    const depart = performance.now();
    const p = spawn(argv[0], argv.slice(1), { env, cwd, detached: true, stdio: ["ignore", "pipe", "pipe"] });
    let sortie = "";
    let erreurs = "";
    let memoire = 0;
    const vus = new Set();
    p.stdout.on("data", (d) => (sortie += d));
    p.stderr.on("data", (d) => (erreurs += d));
    p.on("error", (e) => (erreurs += String(e)));
    const minuteur = setTimeout(() => tuer(p.pid), limite);
    const regard = suivre
      ? setInterval(() => {
          const famille = enfants(p.pid);
          memoire = Math.max(memoire, famille.reduce((n, e) => n + e.rss, 0));
          for (const e of famille) if (e.pid !== String(p.pid)) vus.add(e.nom);
        }, 60)
      : null;
    p.on("close", (code, signal) => {
      clearTimeout(minuteur);
      clearInterval(regard);
      finir({ code, signal, sortie, erreurs, depart, ms: performance.now() - depart, memoireMo: Math.round(memoire / 1024), enfants: [...vus] });
    });
    pendant?.(p);
  });
}
function tuer(pid, signal = "SIGKILL") {
  try {
    process.kill(-pid, signal);
  } catch {
    // Le groupe a déjà fini.
  }
}

/** La recette : le texte de la conversation, dans un fichier réservé à l'utilisateur. */
function recette(envoi) {
  const fichier = path.join(dossier("entrees"), `${envoi.id}.json`);
  fs.writeFileSync(fichier, JSON.stringify({ name: envoi.id, workflow_ref: { name: "essai_resume" }, preset_vars: { messages: envoi.texte } }), { mode: 0o600 });
  return fichier;
}
const BOT = path.join(dossier("bot"), "resume.bot");
fs.copyFileSync(path.join(ICI, "resume.bot"), BOT);
const commandeRun = (envoi, magasin, plus = []) => ["run", BOT, "--recipe", recette(envoi), "--store-dir", magasin, "--no-interactive", "--json", ...plus];

/** Les premières lignes d'une erreur, pour comprendre un échec : la conversation est fictive, mais on coupe court. */
const extrait = (r) => (r.erreurs + "\n" + r.sortie).split("\n").filter((l) => l.trim()).slice(-6).map((l) => l.slice(0, 260));

// ------------------------------------------------------------------ regarder le disque

function* fichiers(racine) {
  let entrees = [];
  try {
    entrees = fs.readdirSync(racine, { withFileTypes: true });
  } catch {
    return;
  }
  for (const e of entrees) {
    const p = path.join(racine, e.name);
    if (e.isDirectory()) yield* fichiers(p);
    else if (e.isFile()) yield p;
  }
}
/** Une phrase propre à chaque conversation, sans rien que JSON échappe. */
const phrase = (envoi) => {
  const segments = envoi.texte.split("\n").slice(2).flatMap((l) => l.split(/["\\<>&]|\u00a0: /)).map((s) => s.trim());
  return Buffer.from(segments.sort((a, b) => b.length - a.length)[0].slice(0, 60));
};
const PHRASES = envois.map(phrase);
function examiner(racine) {
  const liste = [];
  for (const p of fichiers(racine)) {
    const contenu = fs.readFileSync(p);
    liste.push({
      nom: path.relative(racine, p),
      octets: contenu.length,
      droits: (fs.statSync(p).mode & 0o777).toString(8),
      entree: PHRASES.some((x) => contenu.includes(x)),
      reponse: contenu.includes(TEMOIN),
      cle: contenu.includes(CLE),
    });
  }
  return liste;
}
/** Regroupe les fichiers d'une série : `runs/<id>/run.json` × 20. */
function regrouper(liste) {
  const groupes = new Map();
  for (const f of liste) {
    const nom = f.nom.replace(/runs\/[^/]+/, "runs/<exécution>").replace(/[0-9a-f]{12,}/g, "<empreinte>").replace(/\d{6,}/g, "<nombre>");
    const g = groupes.get(nom) ?? { nom, nombre: 0, octets: 0, droits: new Set(), entree: 0, reponse: 0, cle: 0 };
    g.nombre++;
    g.octets += f.octets;
    g.droits.add(f.droits);
    for (const c of ["entree", "reponse", "cle"]) g[c] += f[c] ? 1 : 0;
    groupes.set(nom, g);
  }
  return [...groupes.values()].map((g) => ({ ...g, droits: [...g.droits].join(",") })).sort((a, b) => b.octets - a.octets).slice(0, 40);
}
const marque = path.join(RACINE, "marque");
/** Ce qui a changé ailleurs que dans le dossier de l'essai : dossier personnel et dossiers temporaires. */
function ailleurs() {
  const lieux = [os.homedir(), os.tmpdir(), "/tmp", ...(MAC ? ["/private/tmp"] : [])];
  const vus = new Set();
  for (const lieu of new Set(lieux.map((l) => fs.realpathSync(l)))) {
    const r = spawnSync("find", [lieu, "-type", "f", "-newer", marque, "-not", "-path", `${RACINE}/*`, "-not", "-path", "*/_diag/*", "-not", "-path", "*/work/*", "-not", "-path", "*/actions-runner/*"], { encoding: "utf8", timeout: 60_000, maxBuffer: 1 << 26 });
    for (const l of (r.stdout ?? "").split("\n")) if (l) vus.add(l);
  }
  const tous = [...vus];
  return { nombre: tous.length, nommantIterion: tous.filter((f) => /iterion|claw/i.test(f)).slice(0, 20), exemples: tous.slice(0, 20) };
}

// ------------------------------------------------------------------ l'essai

const machine = { systeme: `${os.type()} ${os.release()}`, processeur: `${process.arch}, ${os.cpus()[0]?.model}, ${os.cpus().length} cœurs`, docker: !spawnSync("docker", ["--version"]).error };
if (MAC) machine.macos = spawnSync("sw_vers", ["-productVersion"], { encoding: "utf8" }).stdout.trim();
noter("machine", machine);

// 1. Le binaire : pris sur la page des versions, refusé s'il n'est pas l'épinglé.
const [nom, octets, empreinte] = EPINGLES[`${process.platform}-${process.arch}`];
{
  const depart = performance.now();
  const reponse = await fetch(`https://github.com/iterion-cloud/iterion/releases/download/${VERSION}/${nom}`);
  if (!reponse.ok) throw new Error(`téléchargement refusé : ${reponse.status}`);
  const contenu = Buffer.from(await reponse.arrayBuffer());
  const lue = createHash("sha384").update(contenu).digest("hex");
  if (contenu.length !== octets || lue !== empreinte) throw new Error("ce n'est pas le binaire épinglé : rien n'est lancé");
  binaire = path.join(dossier("moteur"), nom);
  fs.writeFileSync(binaire, contenu, { mode: 0o700 });
  // Comme #1024 : un `.env` vide arrête la remontée d'iterion vers ceux du poste.
  const signature = MAC ? spawnSync("codesign", ["-dv", binaire], { encoding: "utf8" }).stderr.split("\n").filter((l) => /Signature|TeamIdentifier|flags/.test(l)) : undefined;
  const gatekeeper = MAC ? (spawnSync("spctl", ["-a", "-vv", "-t", "exec", binaire], { encoding: "utf8" }).stderr ?? "").trim().split("\n").slice(0, 3).map((l) => l.replace(binaire, nom)) : undefined;
  noter("binaire", { nom, version: VERSION, octets, empreinteVerifiee: true, telechargementMs: Math.round(performance.now() - depart), signature, gatekeeper });
}
fs.writeFileSync(marque, "");
await pause(1100);

const travail = dossier("travail");
fs.writeFileSync(path.join(travail, ".env"), "");

// 2. Il se lance, avec l'environnement réduit de #1024.
{
  const temps = [];
  let premier;
  for (let i = 0; i < 4; i++) {
    const r = await lancer([binaire, "--version"], { env: environnement(dossier("maison-version")), cwd: travail });
    premier ??= { code: r.code, dit: r.sortie.trim().slice(0, 80), ms: Math.round(r.ms), erreur: r.code === 0 ? undefined : extrait(r) };
    if (i > 0) temps.push(r.ms);
  }
  noter("version", { premier, ensuite: resumeTemps(temps) });
  if (premier.code !== 0) process.exit(1);
}

// 3. Le workflow est valide.
{
  const r = await lancer([binaire, "validate", BOT], { env: environnement(dossier("maison-version")), cwd: travail });
  noter("validation", { code: r.code, ms: Math.round(r.ms), dit: extrait(r) });
}

// 4. De quel environnement a-t-il besoin ? Le plus réduit qui marche sert à la suite.
const VARIANTES = [
  ["sans HOME ni PATH, comme #1024", {}],
  ["avec un HOME factice", { HOME: dossier("home-factice") }],
  ["avec un HOME factice et PATH", { HOME: dossier("home-factice"), PATH: process.env.PATH }],
];
let choisi;
{
  const essais = [];
  for (const [titre, plus] of VARIANTES) {
    const r = await lancer([binaire, ...commandeRun(envois[18], dossier("magasin-variantes"))], { env: environnement(dossier("maison-variantes"), { plus }), cwd: travail });
    const reussi = r.code === 0 && /finished/.test(r.sortie);
    essais.push({ titre, code: r.code, reussi, ms: Math.round(r.ms), dit: reussi ? undefined : extrait(r) });
    if (reussi) {
      choisi = plus;
      break;
    }
  }
  noter("environnement", essais);
  if (!choisi) process.exit(1);
}

// 5. Les vingt conversations, l'une après l'autre, un processus par conversation, comme le ferait Alpaga.
const magasin = dossier("magasin");
const maison = dossier("maison");
{
  demandes.length = 0;
  refusees.length = 0;
  const temps = [];
  const avant = [];
  const apres = [];
  let reussies = 0;
  const echecs = [];
  for (const envoi of envois) {
    const rang = demandes.length;
    const r = await lancer([binaire, ...commandeRun(envoi, magasin)], { env: environnement(maison, { plus: choisi }), cwd: travail });
    temps.push(r.ms);
    const vue = demandes[rang];
    if (vue?.fin) {
      avant.push(vue.arrivee - r.depart);
      apres.push(r.depart + r.ms - vue.fin);
    }
    if (r.code === 0) reussies++;
    else echecs.push({ id: envoi.id, code: r.code, dit: extrait(r) });
  }
  const un = demandes[0] ?? {};
  noter("serie", {
    reussies: `${reussies} sur ${envois.length}`,
    echecs: echecs.slice(0, 3),
    parConversationMs: resumeTemps(temps),
    avantLaDemandeMs: resumeTemps(avant),
    apresLaReponseMs: resumeTemps(apres),
    demandesRecues: demandes.length,
    demande: { ...un, arrivee: undefined, fin: undefined },
    texteDuPrototype: envois[0].texte.length,
    machineDansLaDemande: demandes.filter((d) => d.nomDeMachine || d.utilisateurDuSysteme || d.cheminDeLEssai).length,
  });
  noter("reseauParMandataire", { refusees: Object.fromEntries([...new Set(refusees)].map((h) => [h, refusees.filter((x) => x === h).length])) });
}

// 6. Ce qu'il a écrit, et où.
noter("disqueMagasin", regrouper(examiner(magasin)));
noter("disqueMaison", regrouper(examiner(maison)));
noter("disqueTravailEtTmp", [...regrouper(examiner(travail)), ...regrouper(examiner(path.join(RACINE, "tmp"))), ...regrouper(examiner(dossier("home-factice")))]);
noter("disqueAilleurs", ailleurs());

// 7. Mémoire et programmes lancés, sur une conversation.
{
  const r = await lancer([binaire, ...commandeRun(envois[10], dossier("magasin-suivi"))], { env: environnement(maison, { plus: choisi }), cwd: travail, suivre: true });
  noter("processus", { code: r.code, memoireMaxMo: r.memoireMo, programmesLances: r.enfants });
}

// 8. Catalogue de modèles éteint : reste-t-il des demandes vers l'extérieur ?
{
  refusees.length = 0;
  const r = await lancer([binaire, ...commandeRun(envois[1], dossier("magasin-sans-catalogue"))], { env: environnement(dossier("maison-sans-catalogue"), { plus: { ...choisi, ITERION_MODEL_SPECS: "off" } }), cwd: travail });
  noter("reseauCatalogueEteint", { code: r.code, refusees: [...refusees] });
}

// 9. Le réseau vu du système : ce que le mandataire n'aurait pas vu. Mac : tout est refusé hors
// de la machine ; Linux : le mandataire reste, et la trace montre ce qui l'évite.
if (MAC) {
  // Deux profils, éprouvés à part sur un petit programme. « adresse » tue sur toute adresse IP hors
  // de la machine ; « nom » tue sur toute demande de nom au système, même « localhost ». Survivre,
  // c'est n'avoir rien tenté. Le témoin garde le catalogue, sans mandataire : il doit être tué.
  const profils = {
    adresse: '(version 1)\n(allow default)\n(deny network-outbound (with send-signal SIGKILL) (remote ip "*:*"))\n(allow network-outbound (remote ip "localhost:*"))\n',
    nom: '(version 1)\n(allow default)\n(deny network-outbound (with send-signal SIGKILL) (literal "/private/var/run/mDNSResponder"))\n',
  };
  const eteint = { ...choisi, ITERION_MODEL_SPECS: "off" };
  const cas = {
    temoinSansMandataire: { mandate: false, plus: choisi },
    avecMandataire: { plus: choisi },
    catalogueEteint: { plus: eteint },
    catalogueEteintSansMandataire: { mandate: false, plus: eteint },
  };
  const vu = {};
  for (const [titre, texte] of Object.entries(profils)) {
    const profil = path.join(RACINE, `reseau-${titre}.sb`);
    fs.writeFileSync(profil, texte);
    vu[titre] = {};
    for (const [nomDuCas, options] of Object.entries(cas)) {
      const r = await lancer(["/usr/bin/sandbox-exec", "-f", profil, binaire, ...commandeRun(envois[2], dossier(`magasin-${titre}-${nomDuCas}`))], { env: environnement(dossier(`maison-${titre}-${nomDuCas}`), options), cwd: travail });
      vu[titre][nomDuCas] = r.signal ?? (r.code === 0 ? "a fini" : `code ${r.code}`);
    }
  }
  noter("reseauVuDuSysteme", vu);
} else if (!spawnSync("strace", ["-V"]).error) {
  const trace = path.join(RACINE, "trace.txt");
  const r = await lancer(["strace", "-f", "-qq", "-s", "120", "-e", "trace=connect,sendto,sendmmsg,execve", "-o", trace, binaire, ...commandeRun(envois[2], dossier("magasin-reseau"))], { env: environnement(dossier("maison-reseau"), { plus: choisi }), cwd: travail });
  const lignes = fs.readFileSync(trace, "utf8").split("\n");
  const compte = (l) => Object.fromEntries([...new Set(l)].slice(0, 25).map((x) => [x, l.filter((y) => y === x).length]));
  const adresses = lignes.filter((l) => l.includes("connect(")).map((l) => /sin6?_port=htons\((\d+)\).*?"([^"]+)"/.exec(l) ?? /sun_path="([^"]+)"/.exec(l)).filter(Boolean).map((m) => (m[2] ? `${m[2]}:${m[1] === String(PORT) ? "faux serveur" : m[1]}` : `prise ${m[1]}`));
  // Les noms demandés au DNS : des étiquettes lisibles dans les octets envoyés au port 53.
  const noms = lignes.filter((l) => /send(to|mmsg)\(/.test(l)).flatMap((l) => l.match(/\\\d+[a-z0-9-]{2,}(\\\d+[a-z0-9-]{2,})+/g) ?? []).map((n) => n.replace(/\\\d+/g, ".").slice(1));
  const programmes = lignes.map((l) => /execve\("([^"]+)".*= 0$/.exec(l)?.[1]).filter(Boolean).map((p) => p.replace(RACINE, "<essai>"));
  noter("reseauVuDuSysteme", { code: r.code, adresses: compte(adresses), nomsDemandes: compte(noms), programmes: compte(programmes) });
}

// 10. L'arrêt brutal, pendant que le modèle « réfléchit ».
for (const signal of ["SIGKILL", "SIGTERM"]) {
  const mag = dossier(`magasin-${signal}`);
  const chez = dossier(`maison-${signal}`);
  demandes.length = 0;
  const r = await lancer([binaire, ...commandeRun(envois[3], mag, ["--model", "openai_compatible/essai-lent"])], {
    env: environnement(chez, { plus: choisi }),
    cwd: travail,
    limite: 40_000,
    suivre: true,
    pendant: async (p) => {
      for (let i = 0; i < 300 && demandes.length === 0; i++) await pause(50);
      await pause(500);
      tuer(p.pid, signal);
    },
  });
  await pause(1000);
  const restants = spawnSync("ps", ["-axo", "pid=,comm="], { encoding: "utf8" }).stdout.split("\n").filter((l) => l.includes(nom)).length;
  const etat = [...fichiers(mag)].filter((f) => f.endsWith("run.json")).map((f) => JSON.parse(fs.readFileSync(f, "utf8")).status);
  const reste = regrouper(examiner(mag));
  // Une exécution normale sur le même magasin nettoie-t-elle ce que l'arrêt a laissé ?
  await lancer([binaire, ...commandeRun(envois[4], mag)], { env: environnement(chez, { plus: choisi }), cwd: travail });
  const phraseLaissee = PHRASES[3];
  const encoreLa = [...fichiers(mag)].filter((f) => fs.readFileSync(f).includes(phraseLaissee)).length;
  noter(`arret${signal}`, { demandeRecue: demandes.length > 0, code: r.code, signal: r.signal, ms: Math.round(r.ms), memoireMaxMo: r.memoireMo, processusRestants: restants, etat, reste, fichiersEnClairApresUneAutreExecution: encoreLa, chezLui: regrouper(examiner(chez)).filter((f) => f.entree || f.cle) });
}

// 11. Mac : le système peut-il confiner iterion ? Rien hors du dossier de l'essai, rien vers l'extérieur.
if (MAC) {
  const temoin = path.join(os.homedir(), "temoin-essai-iterion.txt");
  fs.writeFileSync(temoin, "témoin");
  const profil = path.join(RACINE, "confine.sb");
  fs.writeFileSync(profil, `(version 1)\n(allow default)\n(deny network-outbound)\n(allow network-outbound (remote ip "localhost:*"))\n(deny file-write*)\n(allow file-write* (subpath "${RACINE}") (subpath "/dev"))\n(deny file-read* (subpath "${fs.realpathSync(os.homedir())}"))\n(deny process-exec*)\n(allow process-exec* (literal "${binaire}"))\n`);
  const confine = (argv, plus = {}) => lancer(["/usr/bin/sandbox-exec", "-f", profil, ...argv], { env: environnement(dossier("maison-confine"), { plus: choisi }), cwd: travail, ...plus });
  // Le profil mord-il ? Lire le témoin par un programme, avec l'exécution permise, doit échouer.
  const profilLecture = path.join(RACINE, "lecture.sb");
  fs.writeFileSync(profilLecture, fs.readFileSync(profil, "utf8").replace(/\(deny process-exec\*\)\n.*\n/, ""));
  const lecture = spawnSync("/usr/bin/sandbox-exec", ["-f", profilLecture, "/bin/cat", temoin], { encoding: "utf8" });
  const execution = spawnSync("/usr/bin/sandbox-exec", ["-f", profil, "/bin/echo", "x"], { encoding: "utf8" });
  const r = await confine([binaire, ...commandeRun(envois[5], dossier("magasin-confine"))]);
  // Plus souple, s'il échoue : les mêmes interdits, sauf celui de lancer d'autres programmes.
  const souple = r.code === 0 ? undefined : await lancer(["/usr/bin/sandbox-exec", "-f", profilLecture, binaire, ...commandeRun(envois[5], dossier("magasin-souple"))], { env: environnement(dossier("maison-souple"), { plus: choisi }), cwd: travail });
  fs.rmSync(temoin);
  noter("confinementMac", { temoinIllisible: lecture.status !== 0, autreProgrammeRefuse: execution.status !== 0, iterionReussit: r.code === 0, ms: Math.round(r.ms), dit: r.code === 0 ? undefined : extrait(r), sansInterditDeLancer: souple && { reussit: souple.code === 0, dit: souple.code === 0 ? undefined : extrait(souple) } });

  // `sandbox: auto` sans Docker : iterion continue-t-il sans isolation, comme sa documentation le dit ?
  if (!machine.docker) {
    const mag = dossier("magasin-auto");
    const auto = await lancer([binaire, ...commandeRun(envois[6], mag, ["--sandbox", "auto"])], { env: environnement(dossier("maison-auto"), { plus: choisi }), cwd: travail });
    const journalAuto = [...fichiers(mag)].filter((f) => f.endsWith("events.jsonl")).map((f) => fs.readFileSync(f, "utf8")).join("");
    noter("sandboxAutoSansDocker", { code: auto.code, evenementSandboxSkipped: journalAuto.includes("sandbox_skipped"), dit: auto.code === 0 ? undefined : extrait(auto) });
  }
}

// 12. L'appel direct du prototype, sur la même machine et le même faux serveur.
if (appelDirect) {
  const r = await lancer([path.resolve(appelDirect), path.join(ICI, "envois.json"), `http://127.0.0.1:${PORT}`], { env: {}, cwd: travail });
  const temps = r.code === 0 ? JSON.parse(r.sortie).map((x) => x.ms) : [];
  noter("appelDirect", { code: r.code, parConversationMs: resumeTemps(temps), dit: r.code === 0 ? undefined : extrait(r) });
}

faux.closeAllConnections();
faux.close();
mandataire.close();
fs.rmSync(RACINE, { recursive: true, force: true });
console.log("\nFini.");
process.exit(0);
