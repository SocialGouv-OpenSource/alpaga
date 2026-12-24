// Le déroulé, séparé du poste : il se joue aussi contre une fausse app, avant tout lancement.

import { existsSync } from "node:fs";
import { ID, attendre, dormir, propre } from "./commun.mjs";
import { lectures } from "./lectures.mjs";

const duMicro = (options) => String(options).match(/--[a-z-]*(?:fake|sandbox)\S*/g)?.join(" ") ?? "options du micro absentes";

/** Ce que la personne attend : de la fin de la phrase, vue par la page, au texte, puis à la réponse définitive. */
export function attentes(dits) {
  const rendues = [];
  let depart = null;
  for (const [t, dit] of dits) {
    if (/^Lecture de la phrase/.test(dit)) depart ??= t;
    else if (depart !== null && /[Ee]ntendu « .* »|pas entendu d’ordre/.test(dit)) {
      const verifie = /Je vérifie/.test(dit);
      rendues.push(`attente : ${((t - depart) / 1000).toFixed(2)} s de la phrase finie à « ${dit.slice(0, 60)} »${verifie ? ", seconde lecture en cours" : ""}`);
      if (!verifie) depart = null;
    }
  }
  return rendues;
}

/** Ce que l'app a calculé entre deux relevés, rapporté aux lectures finies entre-temps. */
export function charge(avant, apres, lectures) {
  const [duree, app, pages, lu] = [(apres.heure - avant.heure) / 1000, apres.app - avant.app, apres.pages - avant.pages, lectures.reduce((somme, { ms }) => somme + ms, 0) / 1000];
  return `calcul : en ${duree.toFixed(1)} s, l'app ${app.toFixed(1)} s et ses pages ${pages.toFixed(1)} s de processeur, pour ${lu.toFixed(1)} s de lectures, soit environ ${(app / lu).toFixed(1)} fils occupés pendant une lecture`;
}

export async function jouer(poste, { voir, dire }) {
  const { la, lequel, montre, enCeMoment } = lectures(poste);
  const journal = () => propre(poste.journal());
  const LUE = /voix : phrase de ([\d.]+) s lue en (\d+) ms, entrée de (\d+) s, (\d+) caractères( \(seconde lecture\))?/g;
  const lues = () => [...journal().matchAll(LUE)].map(([, son, ms, entree, signes, seconde]) => ({ son, ms: Number(ms), entree, signes: Number(signes), seconde: !!seconde }));
  let page = null;
  // Gardés ici aussi : sous Windows, couper le micro recharge la page, et son relevé part avec elle.
  let gardes = [];
  const dits = async () => (gardes = (await page.evaluate(() => window.__dits)) ?? gardes);
  try {
    await poste.lancer("voix", { NO_COLOR: "1" });
    voir("l'app démarre et montre sa page", true);
    dire(`la coque : ${duMicro(await poste.options("chat"))}`);
    await poste.cliquer("chat", "Mode démo");
    if (!(await la("chat", "~^Mon compte", { secondes: 30 }))) throw new Error("la démo ne s'affiche pas");
    if ((await lequel("chat", ["~^Chat($|[ :,])", "~^Mon compte"])) !== "~^Mon compte") await poste.cliquer("chat", "~^Chat($|[ :,])");
    await poste.cliquer("chat", "~^Mon compte");
    await poste.cliquer("chat", "Apparence");
    if (!(await montre("Regrouper les non-lus en tête"))) throw new Error("les réglages ne s'affichent pas");
    await poste.cliquer("chat", "~(?i)^ouvrir le parc$");
    if (!(await la("onglet", "Parler", { secondes: 40 }))) throw new Error("la page du PARC n'a pas de bouton « Parler »");
    page = await poste.page("onglet");
    dire(`l'onglet : ${duMicro(await poste.options("onglet"))}`);
    voir("les produits sont ceux de la démonstration", (await page.evaluate(() => document.body.innerText)).includes("Données de démonstration"));
    await page.evaluate(() => {
      window.__dits = [];
      const etat = document.getElementById("etat");
      const depart = Date.now();
      new MutationObserver(() => window.__dits.push([Date.now() - depart, etat.textContent.replace(/\s+/g, " ").trim()])).observe(etat, { childList: true, subtree: true, characterData: true });
    });
    await poste.cliquerPourDeVrai("onglet", "Parler");
    voir("le micro s'ouvre, le modèle chargé", await la("onglet", "Micro ouvert, couper", { secondes: 120 }));
    // Un relevé manqué ne juge rien : l'essai continue sans lui.
    const relever = () => {
      try {
        return poste.calcul();
      } catch (erreur) {
        dire(`calcul non relevé : ${erreur.message}`);
        return null;
      }
    };
    const avant = relever();
    const lue = await attendre(() => lues().length > 0, 120);
    // Encore quelques phrases : la première paie la mise en route.
    if (lue) await attendre(() => lues().filter(({ seconde }) => !seconde).length >= 3, 60);
    const apres = relever();
    const toutes = lues();
    if (avant && apres && toutes.length) dire(charge(avant, apres, toutes));
    toutes.forEach((l) => dire(`phrase de ${l.son} s lue en ${l.ms} ms, entrée de ${l.entree} s, ${l.signes} caractères${l.seconde ? ", seconde lecture" : ""}`));
    voir("une phrase est lue, et son texte n'est pas vide", toutes.some(({ signes, seconde }) => signes > 0 && !seconde));
    voir("la première lecture prend l'entrée de 13 s, la seconde celle de 30 s", toutes.length > 0 && toutes.every(({ entree, seconde }) => entree === (seconde ? "30" : "13")));
    voir("la page montre le texte entendu", await attendre(async () => (await dits()).some(([, dit]) => /[Ee]ntendu « .+ »/.test(dit)), 5));
    await dits();
    if (await la("onglet", "Micro ouvert, couper", { secondes: 2 })) {
      await poste.cliquerPourDeVrai("onglet", "Micro ouvert, couper");
      voir("le bouton coupe le micro", await la("onglet", "Parler", { secondes: 15 }));
    }
    await dormir(5000);
    voir("l'app est encore en vie, et sa page répond", poste.vit() && (await la("chat", "~^(Chat($|[ :,])|Mon compte)", { secondes: 10 })));
  } catch (erreur) {
    voir(erreur.message, false);
    dire(`à l'écran : ${(await enCeMoment().catch(() => "illisible")).slice(0, 1200)}`);
  }
  if (page) await dits().catch(() => {});
  const tous = gardes;
  tous.forEach(([t, dit]) => dire(`la page, ${(t / 1000).toFixed(2)} s « ${dit} »`));
  attentes(tous).forEach((attente) => dire(attente));
  try {
    if (poste.disparue()) dire((await poste.fin()).join(" "));
    else {
      await poste.quitter();
      voir("l'app se ferme quand on le lui demande", true);
    }
  } catch (erreur) {
    voir(erreur.message, false);
  }
  poste.tuer();
  console.log("--- journal de l'app, coque et voix");
  console.log(poste.journal().split("\n").filter((ligne) => /coque : |voix : |panicked/.test(ligne)).map((ligne) => ligne.trim()).join("\n"));
  dire(`identifiant ${ID}, dossiers ${[poste.config, poste.donnees].every((dossier) => existsSync(dossier)) ? "à elle" : "absents"}`);
}
