// Densité des messages (#793), comme « Compact » dans Mattermost : dans « Apparence », une
// ligne par message, l'heure au début à la place de l'avatar. Le choix reste après un
// rechargement, et un lecteur d'écran entend toujours l'auteur, l'heure et le texte.
import type { Page } from "@playwright/test";
import { contrastesFaibles, expect, ouvrirDemo, test } from "../outils";

const premier = (page: Page) => page.getByRole("main").locator(".msg:not(.grouped)[data-id]").first();

async function choisir(page: Page, densite: "Standard" | "Compact") {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Apparence", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  const groupe = fenetre.getByRole("group", { name: "Densité des messages" });
  await groupe.getByRole("radio", { name: new RegExp(`^${densite}`) }).check();
  await page.keyboard.press("Escape");
  await expect(fenetre).toHaveCount(0);
}

test("compact : l'heure à la place de l'avatar, un message plus bas ; gardé au rechargement", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const message = premier(page);
  await expect(message.locator(".person-avatar")).toHaveCount(1);
  const standard = (await message.boundingBox())!.height;

  await choisir(page, "Compact");
  await expect(message).toHaveClass(/\bcompact\b/);
  await expect(message.locator(".person-avatar")).toHaveCount(0);
  const heure = message.locator(".msg-gutter time");
  await expect(heure).toBeVisible();
  // L'heure, avant le nom, sur la même ligne que lui et que le texte.
  const h = (await heure.boundingBox())!;
  const nom = (await message.locator(".msg-name").boundingBox())!;
  expect(h.x + h.width).toBeLessThan(nom.x);
  expect(Math.abs(h.y + h.height / 2 - (nom.y + nom.height / 2))).toBeLessThan(4);
  expect((await message.boundingBox())!.height).toBeLessThan(standard * 0.7);
  // Le lecteur d'écran : l'auteur, l'heure, puis le texte.
  const nomAccessible = await message.evaluate((el) =>
    (el.getAttribute("aria-labelledby") ?? "")
      .split(" ")
      .map((id) => document.getElementById(id)?.textContent?.trim())
      .join(" | "),
  );
  expect(nomAccessible).toMatch(/^[^|]+ \| \d{2}:\d{2} \| .+/);
  expect(await contrastesFaibles(page, "main .msg.compact .msg-gutter")).toEqual([]);

  await page.reload();
  await expect(premier(page)).toHaveClass(/\bcompact\b/);
  await choisir(page, "Standard");
  await expect(premier(page)).not.toHaveClass(/\bcompact\b/);
  await expect(premier(page).locator(".person-avatar")).toHaveCount(1);
});
