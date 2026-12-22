// Jour collé en haut de la conversation (#954), comme dans Mattermost : en remontant dans
// un canal, le séparateur du jour reste visible en haut de la liste, et ce qui prend le
// focus au clavier s'arrête dessous, jamais caché par lui (WCAG 2.4.11).
import { expect, ouvrirDemo, test } from "../outils";

// Une fenêtre basse : la conversation défile, le séparateur sortirait de l'écran.
test.use({ viewport: { width: 1280, height: 480 } });

test("le jour reste en haut de la liste, et le message choisi au clavier s'arrête dessous", async ({
  page,
  depart,
  precedent,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  const canal = page.getByRole("main", { name: "#migration-tchap" });
  const liste = canal.locator(".scroller");
  const jour = canal.getByRole("separator").filter({ hasText: /^Aujourd/ });
  await expect(jour).toBeVisible();
  expect(await liste.evaluate((el) => el.scrollHeight > el.clientHeight + 100), "la conversation défile").toBe(true);

  // Ouvert en bas : sans être collé, le jour serait au-dessus de la zone visible.
  const haut = async () => (await liste.boundingBox())!.y;
  await expect.poll(async () => Math.abs((await jour.boundingBox())!.y - (await haut()))).toBeLessThan(1.5);
  // Et il passe devant les messages, qui défilent dessous.
  const devant = await jour.evaluate((el) => {
    const r = el.getBoundingClientRect();
    return !!document.elementFromPoint(r.left + 30, r.top + r.height / 2)?.closest(".day");
  });
  expect(devant).toBe(true);

  // Au clavier : du dernier message jusqu'au premier. Chacun s'affiche sous le jour.
  await canal.getByRole("textbox", { name: "Message dans #migration-tchap" }).press(precedent);
  for (let i = 0; i < 12; i++) {
    const message = page.locator(".msg:focus");
    await expect(message).toHaveCount(1);
    const bas = (await jour.boundingBox())!;
    const boite = (await message.boundingBox())!;
    expect(boite.y, `message ${i + 1} depuis la fin`).toBeGreaterThanOrEqual(bas.y + bas.height - 1);
    await page.keyboard.press("ArrowUp");
  }
});
