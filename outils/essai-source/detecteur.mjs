// Parcours d'essai (branche jetable), Windows : la comparaison de l'écran avant et après un clic
// voit-elle la fenêtre où l'on choisit ce qu'on partage ? Elle est dessinée par le navigateur, dans sa
// propre fenêtre : la liste des fenêtres de Windows ne la montre pas.
//
// Joué avec Edge, avant de compiler : une minute au lieu de vingt. Edge et WebView2 partagent leur
// moteur, pas leur habillage : le témoin de l'écran, dans l'app, reste la preuve.
//
// Sur Mac, la même question pour le Dock : l'image du bas de l'écran le voit-elle ? Sans l'app, par le
// réglage de macOS qui le masque au repos.

import { appendFileSync } from "node:fs";
import http from "node:http";
import { attendre, change, dormir, seulementSurGitHub } from "./commun.mjs";

const PAGE = `<!doctype html><meta charset="utf-8"><title>Détecteur</title>
<button>Demander</button><p>rien</p>
<script>
  document.querySelector("button").onclick = () => {
    const dire = (mot) => (document.querySelector("p").textContent = mot);
    dire("en attente");
    navigator.mediaDevices.getDisplayMedia({ video: true }).then(() => dire("accordé"), (erreur) => dire(erreur.name));
  };
</script>`;

/** Le navigateur de la machine de GitHub, visible à l'écran. */
async function edge() {
  seulementSurGitHub();
  const { chromium } = await import("@playwright/test");
  const navigateur = await chromium.launch({ channel: "msedge", headless: false, args: ["--start-maximized"] });
  const page = await navigateur.newPage({ viewport: null });
  return { page, fermer: () => navigateur.close() };
}

/**
 * Rend `vrai` si la mesure tient : elle voit une fenêtre qui s'ouvre, et ne voit rien quand rien ne
 * bouge. Sans cela, toute ligne « aucune fenêtre » serait aveugle, et le lancement ne sert à rien. La
 * fenêtre de choix, elle, donne un avertissement si elle ne se voit pas dans Edge.
 */
export async function detecteur(poste, { seuil, notes, ouvrir = edge }) {
  const serveur = http.createServer(({ url }, reponse) => {
    // La politique qui ferme l'écran, comme celle de la page du PARC.
    reponse.writeHead(200, { "content-type": "text/html; charset=utf-8", ...(url === "/fermee" ? { "permissions-policy": "display-capture=()" } : {}) });
    reponse.end(PAGE);
  });
  await new Promise((dit) => serveur.listen(0, "127.0.0.1", dit));
  const adresse = `http://localhost:${serveur.address().port}`;
  const part = (avant, apres) => {
    const lue = change(avant, apres);
    return { vu: lue >= seuil, dit: `${(lue * 100).toFixed(1)} %` };
  };
  let edgeOuvert;
  try {
    const vide = await poste.ecran();
    edgeOuvert = await ouvrir();
    const { page } = edgeOuvert;
    await page.goto(`${adresse}/fermee`);
    await dormir(3000);
    const ouverte = await poste.ecran();
    await dormir(3000);
    const calme = await poste.ecran();
    const [fenetre, repos] = [part(vide, ouverte), part(ouverte, calme)];
    notes.dire(`Détecteur : ${fenetre.dit} de l'écran change quand une fenêtre s'ouvre, ${repos.dit} quand rien ne bouge ; seuil ${seuil * 100} %`);
    if (!fenetre.vu || repos.vu) return false;

    const demander = async (chemin) => {
      await page.goto(`${adresse}/${chemin}`);
      await dormir(1500);
      const avant = await poste.ecran();
      await page.getByRole("button", { name: "Demander" }).click();
      const mot = () => page.locator("p").textContent();
      // Une réponse arrive vite. « En attente » veut dire qu'on attend une personne.
      await attendre(async () => !["rien", "en attente"].includes(await mot()), 5);
      await dormir(1000);
      const rendu = { mot: await mot(), ...part(avant, await poste.ecran()) };
      try {
        poste.photo(`detecteur-${chemin}`);
      } catch (erreur) {
        notes.dire(`Image impossible : ${erreur.message}`);
      }
      return rendu;
    };
    const refuse = await demander("fermee");
    const choix = await demander("ouverte");
    notes.dire(`Détecteur : écran refusé par la politique, « ${refuse.mot} », ${refuse.dit} ; permis, « ${choix.mot} », ${choix.dit}`);
    if (refuse.mot !== "NotAllowedError" || refuse.vu) notes.dire("::warning::Détecteur : le refus ne se lit pas comme prévu. Lire les images de l'écran avant de croire une ligne « aucune fenêtre ».");
    if (choix.mot !== "en attente") notes.dire("::warning::Détecteur : Edge n'a pas ouvert la fenêtre de choix. Seul le témoin dans l'app dira si elle se voit.");
    else if (!choix.vu) notes.dire("::warning::Détecteur : la fenêtre de choix est ouverte et ne se voit pas. Les lignes « aucune fenêtre » ne vaudront rien.");
    else notes.dire("OK : le détecteur voit la fenêtre de choix, et ne voit rien quand l'écran est refusé");
    return true;
  } finally {
    await edgeOuvert?.fermer().catch(() => {});
    serveur.closeAllConnections();
    serveur.close();
  }
}

/** La part du bas de l'écran qui a changé. À partir de `seuil`, le Dock y est venu, ou en est parti. */
export function partDeBande(avant, apres, seuil) {
  const lue = change(avant, apres);
  return { vu: lue >= seuil, dit: `${(lue * 100).toFixed(1)} %` };
}

/** Les façons de mener la souris en bas, la plus simple d'abord (`mac.swift`). */
const FACONS = ["pousser", "insister", "materiel"];
/**
 * Mac. Rend `vrai` si le bas de l'écran change quand le Dock part, puis quand la souris le fait venir,
 * et ne change pas au repos. Sinon « le Dock n'est pas dessiné » ne voudrait rien dire.
 * Le même geste ne le fait pas venir sur toutes les machines : la première façon qui y arrive ici est
 * gardée pour les sujets (`SOURIS_FACON`).
 */
export async function detecteurDuDock(poste, { seuil, notes }) {
  const attendreLeDock = async (vu, delai = 20) => {
    const la = await attendre(() => poste.dock().vu === vu, delai);
    // Il glisse : l'image attend qu'il ait fini.
    await dormir(2000);
    return la;
  };
  poste.souris("milieu");
  if (!(await attendreLeDock(true))) return notes.dire("Détecteur du Dock : au départ, il n'est pas à l'écran") ?? false;
  const la = poste.bande();
  try {
    poste.cacherLeDock(true);
    if (!(await attendreLeDock(false))) return notes.dire("Détecteur du Dock : le réglage de macOS ne le masque pas") ?? false;
    const parti = poste.bande();
    await dormir(3000);
    const calme = poste.bande();
    const [depart, repos] = [[la, parti], [parti, calme]].map(([a, b]) => partDeBande(a, b, seuil));
    notes.dire(`Détecteur du Dock : ${depart.dit} du bas de l'écran change quand il part, ${repos.dit} au repos ; seuil ${seuil * 100} %`);
    if (!depart.vu || repos.vu) return false;
    for (const facon of FACONS) {
      const arrivee = poste.souris("bas", facon);
      await attendreLeDock(true, 8);
      const venue = partDeBande(calme, poste.bande(), seuil);
      notes.dire(`Détecteur du Dock : souris en bas, façon « ${facon} », arrivée en ${arrivee} : ${venue.dit} change, le Dock se dit en ${poste.dock().place}`);
      if (venue.vu) {
        if (process.env.GITHUB_ENV) appendFileSync(process.env.GITHUB_ENV, `SOURIS_FACON=${facon}\n`);
        process.env.SOURIS_FACON = facon;
        return true;
      }
      poste.souris("milieu");
      await attendreLeDock(false, 8);
    }
    return false;
  } finally {
    poste.souris("milieu");
    poste.cacherLeDock(false);
    if (!(await attendreLeDock(true))) throw new Error("le Dock n'est pas revenu après le détecteur");
  }
}

/**
 * Mac. Le Dock reste-t-il à moitié sorti quand on le retire juste après l'avoir mis au repos, comme la
 * coque ? Une fenêtre unie le dit sans l'app : 0 puis 5 puis 6, et 6 d'emblée. Une observation : aucun
 * verdict, et rien de ce qui casse ici n'arrête la suite.
 */
export async function observerFenetreVide(poste, { seuil, notes }) {
  for (const [nom, ordre] of [["5 puis 6, comme la coque", "5,6"], ["6 d'emblée", "6"]]) {
    let fenetre;
    try {
      poste.souris("milieu");
      fenetre = poste.fenetreVide();
      await dormir(3000);
      // Par-dessus le Dock : la fenêtre seule, à quoi tout le reste se compare.
      const sansDock = poste.bande();
      const lire = async (quand) => {
        if (!fenetre.vit()) throw new Error("la fenêtre s'est fermée");
        const ecarts = [];
        for (const attente of [2000, 3000]) {
          await dormir(attente);
          ecarts.push(partDeBande(sansDock, poste.bande(), seuil).dit);
        }
        notes.dire(`OBSERVÉ : fenêtre vide, ${nom}, ${quand} : ${ecarts.join(" puis ")} du bas de l'écran ; options ${poste.presentation()} ; le Dock se dit en ${poste.dock().place.split(" dans ")[0]} ; fenêtres : ${poste.fenetresDuDock().join(" ; ") || "aucune"}`);
      };
      fenetre.ordonner("0");
      await lire("options à 0");
      fenetre.ordonner(ordre);
      await lire("au repos");
      poste.souris("bas");
      await lire("souris en bas");
    } catch (erreur) {
      notes.dire(`::warning::Fenêtre vide, ${nom} : pas observée (${erreur.message}). Le reste se joue.`);
    } finally {
      await Promise.resolve().then(() => fenetre?.fermer()).catch(() => {});
      await Promise.resolve().then(() => poste.souris("milieu")).catch(() => {});
    }
    // Le cas suivant, et l'app ensuite, partent d'un Dock revenu.
    if (!(await attendre(() => poste.dock().vu, 10))) notes.dire("::warning::Fenêtre vide : le Dock n'est pas revenu après elle");
  }
}
