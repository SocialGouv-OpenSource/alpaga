// « Envoi en cours… » (#1631), en mode démo, sur le bureau (Chromium, WebKit) et le téléphone
// (iPhone, Android). Avec `?envoi-lent`, un message met deux secondes à entrer dans la
// conversation, comme derrière un autre qui attend son aperçu : la zone de saisie est déjà
// vide, et une ligne le dit, sans déplacer la zone de saisie.
import { expect, ouvrirDemo, test } from "../outils";

test("un message qui attend se dit, puis la ligne part quand il est dans la conversation", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}envoi-lent`);
  const canal = page.getByRole("button", { name: /^général(,|$)/ });
  await (isMobile ? canal.tap() : canal.click());
  const zone = page.getByRole(isMobile ? "region" : "main", { name: "#général" });
  const saisie = zone.getByRole("textbox", { name: "Message dans #général" });
  const ligne = zone.locator(".typing-line");
  const envoyer = async (texte: string) => {
    await saisie.fill(texte);
    if (isMobile) await zone.getByRole("button", { name: "Envoyer" }).tap();
    else await saisie.press("Enter");
    await expect(saisie).toHaveValue("");
  };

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
