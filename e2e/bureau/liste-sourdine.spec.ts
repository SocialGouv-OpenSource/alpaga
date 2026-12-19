// Canal en sourdine dans la liste des salons (#391), comme dans Mattermost : la rangée reste
// en retrait, sans gras, sans nombre ni point ; seule une mention s'y montrerait, en rouge.
import { expect, ouvrirDemo, test } from "../outils";

test("notifications coupées : la rangée passe en retrait, sans pastille, et son nom le dit", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canaux = page.getByRole("navigation", { name: "Canaux" });
  await canaux.getByRole("button", { name: /^support-utilisateurs, 2 non lus$/ }).click();
  await page.getByRole("main").getByRole("button", { name: "#support-utilisateurs", exact: true }).click();
  await page.getByRole("menuitemradio", { name: "Aucune" }).click();
  await canaux.getByRole("button", { name: /^général$/ }).click();
  const rangee = canaux.getByRole("button", { name: "support-utilisateurs, notifications coupées", exact: true });
  await expect(rangee).toBeVisible();
  await expect(rangee).toHaveClass(/\bread\b/);
  await expect(rangee).not.toHaveClass(/\bunread\b/);
  await expect(rangee.locator(".badge, .srow-dot")).toHaveCount(0);
  await expect(rangee.locator(".srow-mute")).toBeVisible();
  expect(await rangee.evaluate((e) => getComputedStyle(e).fontWeight)).toBe("400");
});
