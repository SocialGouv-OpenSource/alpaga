// Parcours d'essai de la source (branche jetable) : un Windows jetable de GitHub.
//
// L'app est la vraie, sans rien de changé. Pour voir ses pages, le parcours pose la règle de machine
// que Microsoft prévoit pour ajouter des options à WebView2 : chaque page ouvre alors un port de
// débogage sur cette machine. L'app ne le demande pas et n'en sait rien. La variable
// d'environnement du même usage ne suffit pas : depuis la version 150, WebView2 l'ignore pour une
// app lancée en administrateur, et tout l'est sur une machine de GitHub.

import { spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, openSync, readFileSync, rmSync } from "node:fs";
import { basename, join } from "node:path";
import { chromium } from "@playwright/test";
import { ID, SERVICE, aLaMachine, attendre, commande, dormir, seulementSurGitHub } from "./commun.mjs";
import { gestes } from "./pages.mjs";

const REGLAGES = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
const OPTIONS = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";

export function posteWindows({ app, sortie, travail, enPlus = "" }) {
  const config = join(process.env.APPDATA, ID);
  const donnees = join(process.env.LOCALAPPDATA, ID);
  // Chaque page a son dossier, donc son navigateur et son port.
  const ports = { chat: join(donnees, "EBWebView", "DevToolsActivePort"), onglet: join(donnees, "onglets", "parc", "EBWebView", "DevToolsActivePort") };
  const adresses = { chat: /\/\/tauri\.localhost/, onglet: /\/\/alpaga-parc\.localhost/ };
  const liens = {};
  let processus = null;
  let journal = null;
  const ps = (geste, quoi) => commande("pwsh", ["-NoProfile", "-File", join(import.meta.dirname, "windows.ps1"), geste, String(quoi)]);

  /** Les éléments de l'app au Gestionnaire d'identification : sa session et la clé de la source. */
  const auNomDeLApp = () => [...commande("cmdkey", ["/list"]).matchAll(/target=(\S+)/g)].map(([, nom]) => nom).filter((nom) => nom.includes(ID));

  /** Les ports où une page peut répondre : ceux que WebView2 note, et ceux que ses processus écoutent. */
  function candidats(vue) {
    const notes = [vue, "chat", "onglet"].filter((nom) => existsSync(ports[nom])).map((nom) => readFileSync(ports[nom], "utf8").split("\n")[0].trim());
    const siens = new Set([...commande("tasklist", ["/fi", "imagename eq msedgewebview2.exe", "/fo", "csv", "/nh"]).matchAll(/^"[^"]+","(\d+)"/gm)].map(([, pid]) => pid));
    const ecoutes = [...commande("netstat", ["-ano", "-p", "tcp"]).matchAll(/127\.0\.0\.1:(\d+)\s+\S+\s+\S+\s+(\d+)\s*$/gm)];
    return [...new Set([...notes, ...ecoutes.filter(([, , pid]) => siens.has(pid)).map(([, port]) => port)])];
  }

  /** La page de cette vue. `sinon` : rien si elle n'est pas ouverte, au lieu d'attendre. */
  async function page(vue, sinon = false) {
    const ouverte = () => liens[vue]?.navigateur.isConnected() && lire(liens[vue].navigateur);
    const lire = (navigateur) => navigateur.contexts().flatMap((contexte) => contexte.pages()).find((p) => adresses[vue].test(p.url()));
    const chercher = async () => {
      if (ouverte()) return ouverte();
      for (const port of candidats(vue)) {
        const cibles = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(2000) }).then((r) => r.json(), () => []);
        if (!cibles.some((cible) => adresses[vue].test(cible.url))) continue;
        liens[vue] = { navigateur: await chromium.connectOverCDP(`http://127.0.0.1:${port}`, { timeout: 8000 }) };
        return lire(liens[vue].navigateur) ?? null;
      }
      return null;
    };
    const rendue = sinon ? await chercher().catch(() => null) : await attendre(chercher, 40);
    if (!rendue && !sinon) throw new Error(`la page « ${vue} » ne répond pas`);
    return rendue;
  }

  async function demanderAuNavigateur(vue, quoi) {
    await page(vue);
    const session = await liens[vue].navigateur.newBrowserCDPSession();
    try {
      return await session.send(quoi);
    } finally {
      await session.detach().catch(() => {});
    }
  }

  const poste = {
    systeme: "windows",
    config,
    donnees,
    dossiers: [config, donnees],
    page,
    ...gestes(page),
    /** Une étape arrêtée avant sa fin a pu laisser son app. Seulement sur une machine jetable. */
    menage() {
      // Il efface les données de l'app : jamais sur le poste de quelqu'un, d'où qu'on l'appelle.
      seulementSurGitHub();
      if (commande("tasklist", ["/fi", `imagename eq ${basename(app)}`, "/nh"]).includes(basename(app))) commande("taskkill", ["/f", "/t", "/im", basename(app)]);
      // Ni session, ni réglage d'un sujet d'avant.
      for (const dossier of new Set([poste.config, poste.donnees])) rmSync(dossier, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
      // La session et la clé sont ailleurs : sans cela, le sujet d'après s'ouvrirait déjà connecté.
      const restes = poste.viderLeTrousseau();
      if (restes.length) throw new Error(`le ménage laisse ${restes.length} élément(s) de l'app au Gestionnaire d'identification : le sujet s'ouvrirait connecté`);
    },
    async preparer() {
      mkdirSync(travail, { recursive: true });
      if (!existsSync(app)) throw new Error("app introuvable");
    },
    approuve: (serveur) => ps("approuve", serveur).trim() === "True",
    approuver(autorite) {
      commande("certutil", ["-addstore", "Root", autorite]);
    },
    /** `valeur` : ce qu'écrivent les Paramètres de Windows, « hôte:port », ou une autre forme. */
    poserProxy(port, valeur = `127.0.0.1:${port}`) {
      commande("reg", ["add", REGLAGES, "/v", "ProxyServer", "/t", "REG_SZ", "/d", valeur, "/f"]);
      commande("reg", ["add", REGLAGES, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "1", "/f"]);
    },
    retirerProxy() {
      commande("reg", ["add", REGLAGES, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "0", "/f"]);
    },
    proxyPose: () => /ProxyEnable\s+REG_DWORD\s+0x1/.test(commande("reg", ["query", REGLAGES, "/v", "ProxyEnable"])),
    async lancer(nom, variables = {}) {
      for (const fichier of Object.values(ports)) rmSync(fichier, { force: true });
      journal = join(travail, `brut-${nom}.log`);
      const ecrit = openSync(journal, "w");
      commande("reg", ["add", OPTIONS, "/v", basename(app), "/t", "REG_SZ", "/d", `--remote-debugging-port=0 ${enPlus}`.trim(), "/f"]);
      const env = { ...process.env, ...variables };
      processus = spawn(app, [], { stdio: ["ignore", ecrit, ecrit], env });
      processus.on("error", () => {});
      if (!(await page("chat"))) throw new Error(`${nom} : l'app n'a pas montré sa page`);
    },
    async quitter() {
      if (!processus) return;
      ps("quitter", processus.pid);
      if (!(await attendre(() => processus.exitCode !== null, 20))) throw new Error("l'app tourne encore 20 s après la demande de quitter");
      processus = null;
    },
    /** Sans lui laisser le choix, avec les programmes de ses pages. */
    tuer() {
      if (processus?.exitCode === null) commande("taskkill", ["/f", "/t", "/pid", String(processus.pid)]);
      processus = null;
    },
    // Playwright envoie de vraies touches et de vrais clics au moteur : il y voit une personne.
    cliquerPourDeVrai: (vue, nom) => poste.cliquer(vue, nom),
    /**
     * Ramène la fenêtre dans la place libre de l'écran. Sur une machine de GitHub, il est plus petit
     * qu'elle : le bas de la page est alors sous la barre des tâches, et un clic irait à celle-ci.
     */
    tenir: () => ps("tenir", processus.pid).trim(),
    /**
     * La souris et le clavier, sur une fenêtre à nous, avant de compiler : un clic hors d'elle est-il
     * refusé, et une fois ramenée dans l'écran, reçoit-elle le clic puis la touche ?
     */
    async eprouverLesMains() {
      seulementSurGitHub();
      const fichier = join(travail, "mains.txt");
      rmSync(fichier, { force: true });
      const fenetre = spawn("pwsh", ["-NoProfile", "-File", join(import.meta.dirname, "windows.ps1"), "fenetre", fichier], { stdio: "ignore" });
      fenetre.on("error", () => {});
      const lire = () => {
        try {
          const [x, y, texte, devant] = readFileSync(fichier, "utf8").split("|");
          return devant === undefined ? null : { x, y, texte, devant };
        } catch {
          return null;
        }
      };
      const cliquer = async () => {
        const { x, y } = await attendre(lire, 5);
        ps("clic", `${fenetre.pid}|${x}|${y}`);
      };
      try {
        if (!(await attendre(lire, 30))) throw new Error("la fenêtre d'essai ne s'ouvre pas");
        if (!(await attendre(() => lire()?.devant === "oui", 15))) throw new Error(`la fenêtre d'essai ne vient pas devant, « ${lire()?.devant} » y est`);
        // Ce qui est devant après chaque geste : dit si l'épreuve s'arrête.
        const suite = [];
        const noter = (quoi) => void suite.push(`${quoi} : ${ps("devant", fenetre.pid).trim()}`);
        try {
          noter("ouverte");
          const refus = await cliquer().then(() => "", (erreur) => erreur.message);
          noter(`clic dehors (${refus || "parti"})`);
          const tenue = ps("tenir", fenetre.pid).trim();
          noter(`ramenée à ${tenue}`);
          await cliquer();
          noter("clic dedans");
          ps("touche", `${fenetre.pid}|x`);
          return { refus, tenue, ecrit: !!(await attendre(() => lire()?.texte === "x", 5)) };
        } catch (erreur) {
          erreur.message += ` [${suite.join(" | ")}]`;
          throw erreur;
        }
      } finally {
        fenetre.kill();
      }
    },
    /**
     * À la vraie souris : Playwright s'adresse au moteur de la page, sans passer par Windows, et ne
     * déplace pas le clavier d'une page à l'autre. `haut` : où la page commence dans la fenêtre.
     */
    async pointer(vue, nom, haut = 0) {
      if (!(await attendre(async () => (await poste.voit(vue, nom)) || (await poste.voit(vue, nom, "champ")), 25))) throw new Error(`rien à cliquer qui s'appelle « ${nom} »`);
      const { x, y } = await poste.milieu(vue, nom);
      ps("clic", `${processus.pid}|${Math.round(x)}|${Math.round(y + haut)}`);
      await dormir(500);
    },
    /** Une vraie touche : la coque et WebView2 ne voient pas celles que Playwright envoie à la page. */
    touche: (laquelle) => void ps("touche", `${processus.pid}|${laquelle}`),
    /** Toutes les fenêtres visibles : « numéro|programme ». */
    fenetres: () => ps("fenetres", "toutes").split(/\r?\n/).filter(Boolean),
    /** L'écran entier, point par point. */
    ecran: aLaMachine(() => {
      const fichier = join(travail, "ecran.bmp");
      ps("photo", fichier);
      return readFileSync(fichier);
    }),
    vit: () => !!processus && processus.exitCode === null,
    /** Le temps de calcul de l'app et de ses pages, en secondes, et l'heure du relevé. */
    calcul() {
      const [app, pages] = ps("calcul", processus.pid).trim().split("|").map(Number);
      return { app, pages, heure: Date.now() };
    },
    /** Partie d'elle-même, sans que le parcours l'ait demandé. */
    disparue: () => !!processus && processus.exitCode !== null,
    fin: async () => [`code de fin : ${processus?.exitCode}`],
    /** Les options reçues par le navigateur de cette vue : celles de l'app et celles du parcours. */
    async options(vue) {
      return (await demanderAuNavigateur(vue, "SystemInfo.getInfo")).commandLine;
    },
    /** Les processus des deux pages, dits par leurs navigateurs : l'onglet a le sien. */
    async moteurs() {
      const de = async (vue) => (await demanderAuNavigateur(vue, "SystemInfo.getProcessInfo")).processInfo.filter(({ type }) => type === "renderer").map(({ id }) => id);
      const rendu = { onglet: await de("onglet"), chat: await de("chat") };
      return rendu.onglet.length && rendu.chat.length ? rendu : null;
    },
    arreterUnMoteur: (lui) => commande("taskkill", ["/f", "/pid", String(lui)]),
    journal: () => (journal ? readFileSync(journal, "utf8") : ""),
    /** Retire du Gestionnaire d'identification ce qui est au nom de l'app. Rend ce qui y reste. */
    viderLeTrousseau() {
      seulementSurGitHub();
      for (const nom of auNomDeLApp()) commande("cmdkey", [`/delete:${nom}`]);
      return auNomDeLApp();
    },
    /**
     * Le ménage retire-t-il vraiment une session et une clé, et rien d'autre ? Trois faux éléments,
     * rangés comme le fait l'app (`keyring` : « compte.service »), dont un qui n'est pas à elle.
     */
    eprouverLeMenage() {
      seulementSurGitHub();
      const [faux, voisin] = [[`session.${ID}`, `parc.${SERVICE}`], "voisin.parcours-essai"];
      for (const nom of [...faux, voisin]) commande("cmdkey", [`/generic:${nom}`, "/user:essai", "/pass:rien"]);
      const poses = auNomDeLApp();
      const restes = poste.viderLeTrousseau();
      const voisinLa = commande("cmdkey", ["/list"]).includes(voisin);
      commande("cmdkey", [`/delete:${voisin}`]);
      return { poses: faux.every((nom) => poses.includes(nom)), restes: restes.length, voisinLa };
    },
    /** La clé est-elle au Gestionnaire d'identification ? Son nom seulement. */
    clePresente: () => commande("cmdkey", ["/list"]).includes(SERVICE),
    /** L'entrée dit-elle la clé au poste ? « oui » ou « non », rien d'autre n'en sort. */
    cleAuPoste: () => ps("auposte", `parc.${SERVICE}`).trim(),
    /** Cette lecture distingue-t-elle une clé du poste d'une clé de compte ? Sur une fausse entrée. */
    lectureEprouvee: () => ps("temoin", "temoin.parcours-essai").trim() === "non|oui",
    // Windows ne pose pas de question pour une clé rangée par la même personne.
    provoquerUneDemande: null,
    droits(fichier) {
      const lignes = ps("droits", fichier).trim().split(/\r?\n/).map((ligne) => ligne.split("|"));
      const moi = lignes.find(([qui]) => qui === "moi")[1];
      // La personne, le système, les administrateurs de la machine.
      const permis = { [moi]: "la personne", "S-1-5-18": "le système", "S-1-5-32-544": "les administrateurs" };
      const tous = lignes.filter(([qui, regle]) => qui !== "moi" && regle === "Allow").map(([qui]) => qui);
      return { bon: tous.length > 0 && tous.every((qui) => qui in permis), dit: tous.map((qui) => permis[qui] ?? `un autre (${qui})`).join(", ") };
    },
    ouvrirATous(fichier) {
      const copie = `${fichier}.temoin`;
      copyFileSync(fichier, copie);
      // Tout le monde, en lecture.
      commande("icacls", [copie, "/grant", "*S-1-1-0:(R)"]);
      return copie;
    },
    photo: (nom) => ps("photo", join(sortie, `${nom}.png`)),
  };
  return poste;
}
