// Images jointes dans la démo : des PNG faits à la volée, qu'aucun fichier du dépôt ne porte.
import type { Locator } from "@playwright/test";
import { expect } from "./outils";

/**
 * Joint des images PNG par le champ du trombone : la première rouge, les autres bleues. Un
 * cadre blanc en suit le bord : coupée, l'image le montre.
 */
export async function joindreImages(zone: Locator, noms: string[], { largeur = 320, hauteur = 200 } = {}) {
  await zone.locator('input[type="file"]').evaluate(
    async (champ: HTMLInputElement, { liste, largeur, hauteur }) => {
      const transfert = new DataTransfer();
      for (const [i, nom] of liste.entries()) {
        const toile = document.createElement("canvas");
        toile.width = largeur;
        toile.height = hauteur;
        const dessin = toile.getContext("2d");
        if (!dessin) throw new Error("pas de toile");
        dessin.fillStyle = "#ffffff";
        dessin.fillRect(0, 0, largeur, hauteur);
        const bord = Math.round(Math.min(largeur, hauteur) / 20);
        dessin.fillStyle = i ? "#3060c0" : "#c03030";
        dessin.fillRect(bord, bord, largeur - 2 * bord, hauteur - 2 * bord);
        const png = await new Promise<Blob>((ok) => toile.toBlob((b) => ok(b as Blob), "image/png"));
        transfert.items.add(new File([png], nom, { type: "image/png" }));
      }
      champ.files = transfert.files;
      champ.dispatchEvent(new Event("change", { bubbles: true }));
    },
    { liste: noms, largeur, hauteur },
  );
  // Les fichiers n'entrent dans la zone de saisie qu'après leur lecture (`attachFiles`). Une
  // Entrée pressée avant ne trouve rien à envoyer, et l'essai attendait 30 s une image jamais
  // partie (#1034) : on attend donc de les y voir.
  for (const nom of noms) await expect(zone.getByRole("button", { name: `Retirer ${nom}` })).toBeVisible();
}
