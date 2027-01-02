// « @room » dans un grand canal au téléphone (#1827), en mode démo : la confirmation se touche au
// doigt, « Annuler » garde le texte, « Envoyer » l'envoie.
import { expect, immobile, ouvrirDemo, test } from "../outils";

test("« @room » dans un grand canal : la confirmation, puis l'envoi (#1827)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^général(,|$)/ }).tap();
  const canal = page.getByRole("region", { name: "#général", exact: true });
  const saisie = canal.getByRole("textbox", { name: "Message dans #général" });
  await expect(saisie).toBeVisible();
  await immobile(page);
  await saisie.fill("@room point à 10 h");
  const envoyer = canal.getByRole("button", { name: "Envoyer", exact: true });
  const question = page.getByRole("alertdialog", { name: /^Prévenir les 186 membres de #général\s\?$/ });

  await envoyer.tap();
  await question.getByRole("button", { name: "Annuler" }).tap();
  await expect(question).toBeHidden();
  await expect(saisie).toHaveValue("@room point à 10 h");

  await envoyer.tap();
  await question.getByRole("button", { name: "Envoyer", exact: true }).tap();
  await expect(question).toBeHidden();
  await expect(saisie).toHaveValue("");
  await expect(canal.locator(".msg[data-id]").last().locator(".md")).toHaveText("@room point à 10 h");
});
