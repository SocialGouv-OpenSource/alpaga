// « … écrit… » sous la zone de saisie d'un canal (#605), en mode démo. Avec `?ecrit=N`, N
// collègues écrivent dans le canal « général » : la ligne les nomme jusqu'à trois, sans
// déplacer la zone de saisie, et ne vaut ni pour un autre canal ni pour un fil (#939).
// Ce que les autres voient quand l'utilisateur écrit, et le réglage « Signaler quand
// j'écris », ne se voient pas dans la démo : ils restent en recette.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const avec = (depart: string, parametre: string) => `${depart}${depart.includes("?") ? "&" : "?"}${parametre}`;
const ligne = (page: Page) => page.locator(".typing-line");
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });

async function ouvrirCanal(page: Page, nom: string) {
  await page
    .getByRole("navigation", { name: "Canaux" })
    .getByRole("button", { name: new RegExp(`^${nom}(,|$)`) })
    .click();
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(nom) })).toBeVisible();
}

for (const [nombre, texte] of [
  [1, "Karim Benali écrit…"],
  [2, "Karim Benali et Sophie Martin écrivent…"],
  [3, "Karim Benali, Sophie Martin et Thomas Girard écrivent…"],
  [4, "Plusieurs personnes écrivent…"],
] as const) {
  test(`${nombre} personne${nombre > 1 ? "s" : ""} : « ${texte} »`, async ({ page, depart }) => {
    await ouvrirDemo(page, avec(depart, `ecrit=${nombre}`));
    await expect(ligne(page)).toHaveText(texte);
    await expect(ligne(page)).toBeVisible();
  });
}

test("personne n'écrit : pas de ligne", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(saisie(page)).toBeVisible();
  await expect(ligne(page)).toHaveCount(0);
});

test("la ligne est celle du canal où l'on écrit : ni un autre canal ni un fil ne la montrent, et la zone de saisie ne bouge pas", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avec(depart, "ecrit=1"));
  await expect(ligne(page)).toHaveText("Karim Benali écrit…");
  const avecLigne = await saisie(page).boundingBox();

  // Dans un fil du même canal : la ligne reste sous la zone de saisie du canal, pas sous celle du fil.
  const racine = page.getByRole("main").locator(".msg[data-id]").filter({ hasText: "séminaire de direction" }).first();
  await racine.getByRole("button", { name: "Répondre dans le fil" }).focus();
  await page.keyboard.press("Enter");
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await expect(fil.getByRole("textbox", { name: "Répondre dans le fil" })).toBeFocused();
  await expect(fil.locator(".typing-line")).toHaveCount(0);
  await expect(page.getByRole("main").locator(".typing-line")).toHaveText("Karim Benali écrit…");
  await fil.getByRole("button", { name: "Fermer le panneau" }).click();
  await expect(fil).toBeHidden();

  // Un autre canal, où personne n'écrit : pas de ligne, et la zone de saisie est à la même place.
  await ouvrirCanal(page, "café");
  await expect(saisie(page)).toHaveAccessibleName("Message dans #café");
  await expect(ligne(page)).toHaveCount(0);
  expect(await saisie(page).boundingBox()).toEqual(avecLigne);

  await ouvrirCanal(page, "général");
  await expect(ligne(page)).toHaveText("Karim Benali écrit…");
});
