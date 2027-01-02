// La fiche d'une personne au téléphone (#531), en mode démo : ses canaux en commun (#1815),
// dans la feuille du bas ; toucher l'un d'eux ferme la feuille et l'ouvre.
import { expect, ouvrirDemo, test } from "../outils";

test("toucher un canal en commun ferme la fiche et l'ouvre (#1815)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^général(,|$)/ })
    .tap();
  const canal = page.getByRole("region", { name: "#général" });
  await canal.getByRole("button", { name: "Karim Benali", exact: true }).first().tap();
  const feuille = page.getByRole("dialog", { name: "Fiche de la personne" });
  const liste = feuille.getByRole("list").getByRole("button");
  await expect(liste.first()).toBeVisible();
  await expect(feuille.getByRole("heading", { level: 3 })).toHaveText(`Canaux en commun (${await liste.count()})`);

  const autre = liste.filter({ hasNotText: "général" }).first();
  const nom = await autre.locator(".person-card-channel-name").innerText();
  expect((await autre.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await autre.tap();
  await expect(feuille).toBeHidden();
  await expect(page.getByRole("region", { name: `#${nom}` })).toBeVisible();
});
