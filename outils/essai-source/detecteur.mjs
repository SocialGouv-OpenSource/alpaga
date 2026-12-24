// Parcours d'essai (branche jetable), Windows : la comparaison de l'écran avant et après un clic
// voit-elle la fenêtre où l'on choisit ce qu'on partage ? Elle est dessinée par le navigateur, dans sa
// propre fenêtre : la liste des fenêtres de Windows ne la montre pas.
//
// Joué avec Edge, avant de compiler : une minute au lieu de vingt. Edge et WebView2 partagent leur
// moteur, pas leur habillage : le témoin de l'écran, dans l'app, reste la preuve.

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
