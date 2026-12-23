// Parcours d'essai de la source (branche jetable) : un Mac jetable de GitHub.
//
// L'app est ouverte par LaunchServices, comme un double clic, et pilotée par `mac.swift`.

import { chmodSync, copyFileSync, mkdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { homedir, userInfo } from "node:os";
import { join } from "node:path";
import { ID, SERVICE, attendre, commande, dormir, enFond, seulementSurGitHub } from "./commun.mjs";

/** Le poste : ce que le parcours demande à la machine. Même forme dans `poste-windows.mjs`. */
export function posteMac({ app, sortie, travail }) {
  const outil = join(travail, "mac");
  const donnees = join(homedir(), "Library", "Application Support", ID);
  let pid = null;
  let journal = null;
  const mac = (...args) => commande(outil, args.map(String));
  const executable = () => commande("/usr/libexec/PlistBuddy", ["-c", "Print :CFBundleExecutable", join(app, "Contents/Info.plist")]).trim();
  const binaire = () => join(app, "Contents/MacOS", executable());
  const numero = () => {
    try {
      return commande("pgrep", ["-f", `^${binaire()}`]).trim().split("\n")[0];
    } catch {
      return null;
    }
  };
  /** Le service réseau en usage, par sa carte : « (1) Ethernet », puis « (Hardware Port: …, Device: en0) ». */
  const reseau = () => {
    const carte = /interface: (\S+)/.exec(commande("route", ["-n", "get", "default"]))?.[1];
    const services = commande("networksetup", ["-listnetworkserviceorder"]).matchAll(/^\(\d+\) (.+)\n\(.*Device: (\S*)\)$/gm);
    const nom = [...services].find(([, , sienne]) => sienne === carte)?.[1];
    if (!nom) throw new Error("service réseau du Mac introuvable");
    return nom;
  };
  const poste = {
    systeme: "mac",
    config: donnees,
    donnees,
    // Tout ce que l'app écrit : ses données, son journal, les caches de ses pages.
    dossiers: [donnees, ...["Logs", "WebKit", "Caches", "HTTPStorages"].map((nom) => join(homedir(), "Library", nom, ID))],
    /** Une étape arrêtée avant sa fin a pu laisser son app. Seulement sur une machine jetable. */
    menage() {
      // Il efface les données de l'app : jamais sur le poste de quelqu'un, d'où qu'on l'appelle.
      seulementSurGitHub();
      const reste = numero();
      if (reste) commande("kill", ["-9", reste]);
      // Ni session, ni réglage d'un sujet d'avant.
      for (const dossier of new Set([poste.config, poste.donnees])) rmSync(dossier, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
    },
    async preparer() {
      mkdirSync(travail, { recursive: true });
      commande("swiftc", ["-O", "-o", outil, join(import.meta.dirname, "mac.swift")], { timeout: 180_000 });
      if (mac("autorise").trim() !== "oui") throw new Error("cette machine n'ouvre pas l'accessibilité au parcours : il ne l'ouvre pas lui-même");
    },
    /** Le système approuve-t-il ce certificat pour « localhost » ? Sans l'app. */
    approuve(serveur) {
      try {
        commande("security", ["verify-cert", "-c", serveur, "-p", "ssl", "-n", "localhost", "-L", "-q"]);
        return true;
      } catch {
        return false;
      }
    },
    approuver(autorite) {
      // Pour https seulement. Si le système demande un accord à l'écran, personne n'y répond : on
      // s'arrête là, sans toucher à la règle qui le demande.
      commande("sudo", ["-n", "security", "add-trusted-cert", "-d", "-r", "trustRoot", "-p", "ssl", "-k", "/Library/Keychains/System.keychain", autorite], { timeout: 30_000 });
    },
    poserProxy(port) {
      const nom = reseau();
      commande("sudo", ["-n", "networksetup", "-setsecurewebproxy", nom, "127.0.0.1", String(port)]);
      commande("sudo", ["-n", "networksetup", "-setsecurewebproxystate", nom, "on"]);
    },
    retirerProxy() {
      commande("sudo", ["-n", "networksetup", "-setsecurewebproxystate", reseau(), "off"]);
    },
    proxyPose: () => /HTTPSEnable : 1/.test(commande("scutil", ["--proxy"])),
    async lancer(nom, variables = {}) {
      journal = join(travail, `brut-${nom}.log`);
      commande("open", ["-n", "--stdout", journal, "--stderr", journal, ...Object.entries(variables).flatMap(([cle, valeur]) => ["--env", `${cle}=${valeur}`]), app]);
      pid = await attendre(() => {
        const lu = numero();
        return lu && Number(mac("fenetres", lu)) > 0 && lu;
      }, 60);
      if (!pid) throw new Error(`${nom} : l'app n'a pas ouvert de fenêtre en 60 s`);
      mac("devant", pid);
    },
    async quitter() {
      if (!pid) return;
      mac("quitter", pid);
      if (!(await attendre(() => !numero(), 20))) throw new Error("l'app tourne encore 20 s après la demande de quitter");
      pid = null;
    },
    /** Sans lui laisser le choix : une fenêtre du système peut retenir l'app. */
    tuer() {
      if (pid) commande("kill", ["-9", pid]);
      pid = null;
    },
    vit: () => !!pid && numero() === pid,
    /** Les processus des deux pages, dits par l'app elle-même : jamais une recherche par nom. */
    async moteurs() {
      const dits = [...poste.journal().matchAll(/coque : essai, moteurs : onglet (\d+), chat (\d+)/g)].at(-1)?.slice(1).map(Number);
      if (!dits || !dits.every((lui) => lui > 1 && lui !== Number(pid) && commande("ps", ["-o", "comm=", "-p", String(lui)]).trim().endsWith("/com.apple.WebKit.WebContent"))) return null;
      return { onglet: [dits[0]], chat: [dits[1]] };
    },
    arreterUnMoteur: (lui) => commande("kill", ["-9", String(lui)]),
    journal: () => (journal ? readFileSync(journal, "utf8") : ""),
    // Le Mac présente les deux pages, le chat et l'onglet, dans un seul arbre.
    textes: async () => mac("textes", pid),
    voit: async (_vue, nom, genre = "commande") => mac("voit", pid, genre, nom).trim() === "oui",
    async cliquer(vue, nom) {
      if (!(await attendre(() => poste.voit(vue, nom), 25))) throw new Error(`rien à presser qui s'appelle « ${nom} »`);
      mac("presser", pid, nom);
      await dormir(300);
    },
    /** À la souris, comme une main : le moteur web n'accorde l'écran qu'après un vrai geste. */
    async cliquerPourDeVrai(vue, nom) {
      if (!(await attendre(() => poste.voit(vue, nom), 25))) throw new Error(`rien à cliquer qui s'appelle « ${nom} »`);
      mac("cliquer", pid, nom);
    },
    /** Toutes les fenêtres à l'écran : « numéro|programme ». */
    fenetres: () => mac("ecran").split("\n").filter(Boolean),
    async saisir(vue, nom, texte) {
      if (!(await attendre(() => poste.voit(vue, nom, "champ"), 25))) throw new Error(`aucun champ « ${nom} »`);
      commande(outil, ["saisir", pid, nom], { input: texte });
    },
    /** La clé est-elle au trousseau ? Ses attributs seulement : sa valeur n'est jamais demandée. */
    clePresente() {
      try {
        commande("security", ["find-generic-password", "-s", SERVICE, "-a", "parc"]);
        return true;
      } catch (erreur) {
        if (/could not be found/.test(erreur.message)) return false;
        throw erreur;
      }
    },
    /** Les fenêtres du système qui demandent un mot de passe ou un accord. */
    demandes: () => mac("trousseau").split("\n").filter(Boolean),
    /** Un autre programme demande la clé : le système doit poser sa question. Rien de lu n'est gardé. */
    async provoquerUneDemande(service = SERVICE) {
      const autre = enFond("security", ["find-generic-password", "-w", "-s", service, "-a", "parc"]);
      const lue = new Promise((dit) => autre.on("exit", (code) => dit(code === 0)));
      const vue = await attendre(() => poste.demandes().length > 0, 15);
      autre.kill();
      return { vue: !!vue, lue: await lue, partie: !!(await attendre(() => poste.demandes().length === 0, 15)) };
    },
    /** La même chose avant toute app, sur un élément inventé qu'aucun programme n'a le droit de lire. */
    async essayerLeGuet() {
      const service = `${SERVICE}.temoin`;
      commande("security", ["add-generic-password", "-s", service, "-a", "parc", "-w", "temoin-invente", "-T", ""]);
      try {
        const { vue, lue, partie } = await poste.provoquerUneDemande(service);
        return vue && !lue && partie;
      } finally {
        commande("security", ["delete-generic-password", "-s", service, "-a", "parc"]);
      }
    },
    droits(fichier) {
      const { mode, uid } = statSync(fichier);
      const lu = (mode & 0o777).toString(8);
      return { bon: lu === "600" && uid === userInfo().uid, dit: `${lu}, ${uid === userInfo().uid ? "à la personne" : "à un autre"}` };
    },
    ouvrirATous(fichier) {
      const copie = `${fichier}.temoin`;
      copyFileSync(fichier, copie);
      chmodSync(copie, 0o644);
      return copie;
    },
    photo(nom) {
      commande("screencapture", ["-x", join(sortie, `${nom}.png`)]);
    },
  };
  return poste;
}
