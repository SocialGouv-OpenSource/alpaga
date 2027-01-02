// Citer un canal avec « # » au téléphone (#1812), en mode démo : la liste au-dessus de la zone de
// saisie, le choix au doigt sans perdre le clavier, et la pastille du message, qui ouvre le canal.
import { expect, immobile, ouvrirDemo, test } from "../outils";

test("« # » et une lettre proposent les canaux ; un canal touché part en lien (#1812)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^équipe-produit(,|$)/ }).tap();
  const canal = page.getByRole("region", { name: "#équipe-produit", exact: true });
  const saisie = canal.getByRole("textbox", { name: /^Message dans / });
  await expect(saisie).toBeVisible();
  await immobile(page);
  await saisie.tap();
  await page.keyboard.type("Voir #gen");

  const liste = page.getByRole("listbox", { name: "Canaux à citer" });
  const general = liste.getByRole("option", { name: /^général$/ });
  await expect(general).toBeVisible();
  // Chaque canal se touche au doigt, et la liste tient dans l'écran.
  for (const option of await liste.getByRole("option").all()) {
    const boite = (await option.boundingBox())!;
    expect(boite.height, (await option.textContent()) ?? "").toBeGreaterThanOrEqual(44);
    expect(boite.x + boite.width).toBeLessThanOrEqual(page.viewportSize()!.width);
  }
  await general.tap();
  await expect(liste).toBeHidden();
  await expect(saisie).toHaveValue("Voir #général ");
  await expect(saisie).toBeFocused();

  await canal.getByRole("button", { name: "Envoyer", exact: true }).tap();
  await expect(saisie).toHaveValue("");
  const envoye = canal.locator(".msg[data-id]").last();
  await expect(envoye.locator(".md")).toHaveText("Voir #général");
  await envoye.locator("a.pill.room").tap();
  await expect(page.getByRole("region", { name: "#général", exact: true })).toBeVisible();
});
