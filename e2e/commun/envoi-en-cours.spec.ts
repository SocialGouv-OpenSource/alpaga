// « Envoi en cours… » (#1631), en mode démo, sur le bureau (Chromium, WebKit) et le téléphone
// (iPhone, Android). Avec `?envoi-lent`, un message met deux secondes à entrer dans la
// conversation, comme derrière un autre qui attend son aperçu : la zone de saisie est déjà
// vide, et une ligne le dit, sans déplacer la zone de saisie. Avec `?refus-envoi`, il est refusé.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Ouvre #général avec `parametre` dans l'adresse. */
async function general(page: Page, depart: string, parametre: string, mobile: boolean) {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}${parametre}`);
  const canal = page.getByRole("button", { name: /^général(,|$)/ });
  await (mobile ? canal.tap() : canal.click());
  const zone = page.getByRole(mobile ? "region" : "main", { name: "#général" });
  const saisie = zone.getByRole("textbox", { name: "Message dans #général" });
  const envoyer = async (texte: string) => {
    await saisie.fill(texte);
    if (mobile) await zone.getByRole("button", { name: "Envoyer" }).tap();
    else await saisie.press("Enter");
    await expect(saisie).toHaveValue("");
  };
  return { zone, saisie, ligne: zone.locator(".typing-line"), envoyer };
}

test("un message qui attend se dit, puis la ligne part quand il est dans la conversation", async ({
  page,
  depart,
  isMobile,
}) => {
  const { zone, saisie, ligne, envoyer } = await general(page, depart, "envoi-lent", isMobile);

  await envoyer("Premier message");
  await expect(ligne).toHaveText("Envoi en cours…");
  await expect(ligne).toBeVisible();
  const avecLigne = await saisie.boundingBox();
  await envoyer("Second message");
  await expect(ligne).toHaveText("Envoi de 2\u00a0messages…");

  const messages = zone.locator(".msg[data-id]");
  await expect(messages.last()).toContainText("Second message");
  await expect(messages.nth(-2)).toContainText("Premier message");
  await expect(ligne).toHaveCount(0);
  expect(await saisie.boundingBox()).toEqual(avecLigne);
});

test("un message refusé revient devant ce qui se tape, et le curseur reste à sa place", async ({
  page,
  depart,
  isMobile,
}) => {
  const { saisie, ligne, envoyer } = await general(page, depart, "refus-envoi", isMobile);
  await envoyer("Refusé");
  await saisie.fill("abcdef");
  await saisie.evaluate((champ: HTMLTextAreaElement) => champ.setSelectionRange(3, 3));
  await expect(saisie).toHaveValue("Refusé\n\nabcdef");
  await expect(ligne).toHaveCount(0);
  await page.keyboard.type("X");
  await expect(saisie).toHaveValue("Refusé\n\nabcXdef");
});
