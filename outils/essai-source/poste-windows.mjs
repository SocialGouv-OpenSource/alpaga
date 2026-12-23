// Parcours d'essai de la source (branche jetable) : un Windows jetable de GitHub.
//
// L'app est la vraie, sans rien de changé. Pour voir ses pages, le parcours l'ouvre avec la
// variable que Microsoft prévoit pour les essais de WebView2 : chaque page ouvre alors un port de
// débogage sur cette machine. L'app ne le demande pas et n'en sait rien.

import { spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, openSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "@playwright/test";
import { ID, SERVICE, attendre, commande } from "./commun.mjs";
import { gestes } from "./pages.mjs";

const REGLAGES = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";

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

  const poste = {
    systeme: "windows",
    config,
    donnees,
    dossiers: [config, donnees],
    page,
    ...gestes(page),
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
      const env = { ...process.env, ...variables, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=0 ${enPlus}`.trim() };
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
      if (processus) commande("taskkill", ["/f", "/t", "/pid", String(processus.pid)]);
      processus = null;
    },
    // Playwright envoie de vraies touches et de vrais clics au moteur : il y voit une personne.
    cliquerPourDeVrai: (vue, nom) => poste.cliquer(vue, nom),
    /** Toutes les fenêtres visibles : « numéro|programme ». */
    fenetres: () => ps("fenetres", "toutes").split(/\r?\n/).filter(Boolean),
    vit: () => !!processus && processus.exitCode === null,
    journal: () => (journal ? readFileSync(journal, "utf8") : ""),
    /** La clé est-elle au Gestionnaire d'identification ? Son nom seulement. */
    clePresente: () => commande("cmdkey", ["/list"]).includes(SERVICE),
    // Windows ne pose pas de question pour une clé rangée par la même personne.
    demandes: () => [],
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
