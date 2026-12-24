// Parcours d'essai de la source (branche jetable) : un Mac jetable de GitHub.
//
// L'app est ouverte par LaunchServices, comme un double clic, et pilotée par `mac.swift`.

import { spawn } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync } from "node:fs";
import { homedir, userInfo } from "node:os";
import { join } from "node:path";
import { ID, SERVICE, attendre, commande, dormir, enFond, propre, rang, seulementSurGitHub } from "./commun.mjs";
import { ouvrir, raconter } from "./rapport.mjs";

/** Où macOS range ses rapports d'arrêt. */
const RAPPORTS = [join(homedir(), "Library/Logs/DiagnosticReports"), "/Library/Logs/DiagnosticReports"];

/** Les rapports écrits depuis cette heure. Un dossier ou un fichier fermé ne cache pas les autres. */
function rapportsDepuis(heure) {
  const rendu = [];
  for (const dossier of RAPPORTS) {
    let noms = [];
    try {
      noms = readdirSync(dossier).filter((nom) => nom.endsWith(".ips"));
    } catch {
      continue;
    }
    for (const nom of noms) {
      const chemin = join(dossier, nom);
      try {
        if (statSync(chemin).mtimeMs >= heure) rendu.push({ nom, chemin, rapport: ouvrir(readFileSync(chemin, "utf8")) });
      } catch {
        // Déplacé ou fermé entre-temps : la lecture suivante le reverra.
      }
    }
  }
  return rendu;
}

/** Arrête un programme. Déjà parti, il n'y a rien à arrêter. */
function arreter(lui) {
  try {
    commande("kill", ["-9", String(lui)]);
  } catch (erreur) {
    if (!/No such process/.test(erreur.message)) throw erreur;
  }
}

/** Le poste : ce que le parcours demande à la machine. Même forme dans `poste-windows.mjs`. */
export function posteMac({ app, sortie, travail }) {
  const outil = join(travail, "mac");
  const donnees = join(homedir(), "Library", "Application Support", ID);
  let pid = null;
  let journal = null;
  let lancee = 0;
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
  /** Un élément : sa place, celle de la page qui le porte, sa valeur. */
  const cadre = (nom) => {
    const [sien, page, valeur = ""] = mac("cadre", pid, nom).split("\n");
    const lu = (ligne) => Object.fromEntries(ligne.split("|").map((n, i) => ["xywh"[i], Number(n)]));
    return { sien: lu(sien), page: lu(page), valeur };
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
      if (reste) arreter(reste);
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
    /** Pourquoi il ne l'approuve pas, dans ses mots. */
    refus(serveur) {
      try {
        return propre(commande("security", ["verify-cert", "-c", serveur, "-p", "ssl", "-n", "localhost", "-L"]));
      } catch (erreur) {
        return erreur.message;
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
      lancee = Date.now();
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
      if (pid) arreter(pid);
      pid = null;
    },
    vit: () => !!pid && numero() === pid,
    /** Partie d'elle-même, sans que le parcours l'ait demandé. */
    disparue: () => !!pid && numero() !== pid,
    /** Pourquoi : le rapport d'arrêt de macOS, gardé avec les images, et ce qu'il dit. */
    async fin() {
      const recents = () => rapportsDepuis(lancee);
      const sien = await attendre(() => recents().find(({ rapport }) => String(rapport?.pid) === String(pid)), 60, 2000);
      const lignes = [];
      for (const { nom, chemin, rapport } of recents()) {
        copyFileSync(chemin, join(sortie, nom));
        // Un programme de WebKit tombé en premier serait la cause : sa raison compte autant.
        if (nom !== sien?.nom) lignes.push(`autre rapport du même moment : ${rapport?.procName ?? nom}`, ...(rapport ? raconter(rapport, 8) : []));
      }
      if (sien) return [`rapport : ${sien.nom}`, ...raconter(sien.rapport), ...lignes];
      // Sans rapport, elle n'est pas tombée : elle a été arrêtée, ou elle a quitté. Le système le note.
      const debut = Math.ceil((Date.now() - lancee) / 60_000) + 1;
      const dit = commande("log", ["show", "--last", `${debut}m`, "--style", "compact", "--predicate", `process IN {"runningboardd", "launchd", "tccd", "ReportCrash"} AND (eventMessage CONTAINS "${ID}" OR eventMessage CONTAINS "[${pid}]" OR eventMessage CONTAINS ":${pid}")`], { maxBuffer: 64 * 1024 * 1024, timeout: 120_000 });
      return ["aucun rapport d'arrêt en 60 s ; dernières lignes du système :", ...dit.trim().split("\n").slice(-25).map((ligne) => `  ${ligne.slice(0, 300)}`), ...lignes];
    },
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
    /** Toujours la vraie souris : la même forme que sous Windows. */
    pointer: async (vue, nom) => {
      const la = async () => (await poste.voit(vue, nom)) || (await poste.voit(vue, nom, "champ"));
      if (!(await attendre(la, 25))) throw new Error(`rien à cliquer qui s'appelle « ${nom} »`);
      mac("cliquer", pid, nom, "libre");
      await dormir(500);
    },
    /** Ramène la fenêtre au-dessus du Dock : sur une machine de GitHub, le bas de la page est dessous. */
    tenir: () => mac("tenir", pid).trim(),
    /** Ce que porte ce champ de la page de l'onglet. */
    ecrit: async (nom) => cadre(nom).valeur,
    /**
     * Les tailles et les places à l'écran, en points : l'onglet dans la barre, un bouton de sa page, et
     * la page elle-même, si elle est devant.
     */
    async mesures(onglet, bouton) {
      const [barre, dansLaPage] = [cadre(onglet), await poste.voit("onglet", bouton) ? cadre(bouton) : null];
      return {
        chat: { taille: barre.sien.h, bas: barre.sien.y + barre.sien.h - barre.page.y },
        page: dansLaPage && {
          taille: dansLaPage.sien.h,
          haut: dansLaPage.page.y - barre.page.y,
          bas: barre.page.y + barre.page.h - dansLaPage.page.y - dansLaPage.page.h,
          deborde: dansLaPage.sien.x + dansLaPage.sien.w > dansLaPage.page.x + dansLaPage.page.w + 1,
        },
      };
    },
    /** Ce que l'app devant demande au système : 1 Dock masqué au repos, 2 Dock masqué, 4 menus au repos. */
    presentation: () => Number(mac("presentation")),
    /** Le Dock est-il à l'écran ? Lu chez lui, par l'accessibilité. */
    dock() {
      const [vu, place] = mac("dock").trim().split("|");
      return { vu: vu === "oui", place };
    },
    /** Les fenêtres du Dock, selon le serveur de fenêtres : leur cadre, et si elles sont à l'écran. */
    fenetresDuDock: () => mac("dock-fenetres").split("\n").filter(Boolean),
    /** Ce qui est dessiné tout en bas de l'écran, sur 64 points. Le curseur n'y est pas. */
    bande() {
      const [, largeur, hauteur] = /dans \(\S+ \S+ ([\d.]+), ([\d.]+)\)/.exec(poste.dock().place).map(Number);
      const [png, bmp] = ["png", "bmp"].map((genre) => join(travail, `bande.${genre}`));
      commande("screencapture", ["-x", `-R0,${hauteur - 64},${largeur},64`, png]);
      commande("sips", ["-s", "format", "bmp", png, "--out", bmp]);
      return readFileSync(bmp);
    },
    /** Le réglage de macOS « masquer le Dock au repos ». Seulement sur une machine jetable. */
    cacherLeDock(oui) {
      seulementSurGitHub();
      commande("defaults", ["write", "com.apple.dock", "autohide", "-bool", String(oui)]);
      commande("killall", ["Dock"]);
    },
    /** La fenêtre unie de `fenetre-vide.swift`. Seulement sur une machine jetable. */
    fenetreVide() {
      seulementSurGitHub();
      const programme = join(travail, "fenetre-vide");
      commande("swiftc", ["-O", "-o", programme, join(import.meta.dirname, "fenetre-vide.swift")], { timeout: 120_000 });
      const lancee = spawn(programme, [], { stdio: ["pipe", "ignore", "ignore"] });
      // Fermée d'elle-même : l'ordre suivant ne doit pas arrêter le parcours.
      for (const lui of [lancee, lancee.stdin]) lui.on("error", () => {});
      return {
        vit: () => lancee.exitCode === null && lancee.signalCode === null,
        ordonner: (ordre) => void lancee.stdin.write(`${ordre}\n`),
        async fermer() {
          lancee.stdin.end();
          if (!(await attendre(() => lancee.exitCode !== null || lancee.signalCode !== null, 5))) lancee.kill("SIGKILL");
        },
      };
    },
    /** `facon` : celle que `detecteurDuDock` a prouvée sur cette machine, sinon la première. Rend où elle est arrivée. */
    souris: (ou, facon = process.env.SOURIS_FACON || "pousser") => mac("souris", ou, facon).trim(),
    touche: (laquelle) => void mac("touche", pid, laquelle),
    /** Toutes les fenêtres à l'écran : « numéro|programme|calque|taille ». */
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
    /**
     * Met au trousseau, à la place de la clé, un élément inventé et rangé par un autre programme : c'est
     * le cas d'une clé gardée par une autre version de l'app. La lire ferait paraître une fenêtre.
     */
    remplacerLaCle() {
      seulementSurGitHub();
      commande("security", ["delete-generic-password", "-s", SERVICE, "-a", "parc"]);
      commande("security", ["add-generic-password", "-s", SERVICE, "-a", "parc", "-w", "invente"]);
    },
    /**
     * Un autre programme demande la clé : le système doit poser sa question. Rend les programmes qui
     * ont alors ouvert une fenêtre. Personne n'y clique, et arrêter le demandeur ne la ferme pas :
     * elle couvre l'écran jusqu'à la fin, donc rien ne se joue après. Rien de lu n'est gardé.
     */
    async provoquerUneDemande() {
      const avant = new Set(poste.fenetres().map(rang));
      const neuves = () => poste.fenetres().filter((fenetre) => !avant.has(rang(fenetre)));
      const autre = enFond("security", ["find-generic-password", "-w", "-s", SERVICE, "-a", "parc"]);
      const lue = new Promise((dit) => autre.on("exit", (code) => dit(code === 0)));
      await attendre(() => neuves().length > 0, 15);
      // Une fenêtre qui ne fait que passer n'est pas la question.
      await dormir(2000);
      const restees = neuves();
      autre.kill();
      return { neuves: restees, lue: await lue };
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
