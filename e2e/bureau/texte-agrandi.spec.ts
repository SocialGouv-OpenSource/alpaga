// Bureau, texte grossi ou fenêtre étroite (#1461, RGAA 10.4 et 10.11) : les boutons des
// fenêtres et les sous-titres des volets se lisent en entier. Le zoom de l’app divise la
// largeur de la page : une fenêtre de 1280 × 800 à 200 % en compte 640 × 400.
import type { Page } from "@playwright/test";
import { coupe, expect, ouvrirDemo, test } from "../outils";

/** Les boutons de la fenêtre ouverte qui en sortent, même en partie. */
const sortis = (page: Page) =>
  page.getByRole("dialog").evaluate((fenetre) => {
    const f = fenetre.getBoundingClientRect();
    return [...fenetre.querySelectorAll("button")]
      .filter((b) => {
        const r = b.getBoundingClientRect();
        return r.width > 0 && (r.left < f.left || r.right > f.right);
      })
      .map((b) => b.getAttribute("aria-label") ?? b.textContent);
  });

test("à 320 px, les boutons de « Notifications » tiennent dans la fenêtre", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: /^Mon compte/ }).first().click();
  await page.getByRole("menuitem", { name: /^Notifications/ }).click();
  await expect(page.getByRole("dialog", { name: "Notifications" })).toBeVisible();
  await page.setViewportSize({ width: 320, height: 640 });
  await expect.poll(() => sortis(page)).toEqual([]);
});

test("à 320 px, « Programmer » tient dans la fenêtre du rappel", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const message = page.locator("main .msg[data-id]").last();
  await message.hover();
  await message.getByRole("button", { name: "Plus d’actions" }).click();
  await page.getByRole("menuitem", { name: "Me le rappeler…" }).click();
  const fenetre = page.getByRole("dialog", { name: "Me le rappeler" });
  // Entrée dans le champ vaut « Programmer », et le refus tient aussi dans la fenêtre (#1985).
  const heure = fenetre.getByLabel("Une autre heure");
  await heure.fill("2020-01-01T09:00");
  await heure.press("Enter");
  await expect(fenetre.getByRole("alert")).toHaveText("Choisissez une heure à venir.");
  await page.setViewportSize({ width: 320, height: 640 });
  await expect.poll(() => sortis(page)).toEqual([]);
});

for (const [volet, phrase] of [
  ["Enregistrés", /^Visibles de vous seul/],
  ["Brouillons", /^Messages commencés/],
] as const)
  test(`à 200 %, le sous-titre du volet « ${volet} » se lit en entier`, async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: new RegExp(`^${volet}`) }).click();
    await page.setViewportSize({ width: 640, height: 400 });
    const entete = page.locator("aside .rhs-head");
    const phraseEntiere = entete.getByText(phrase);
    await expect(phraseEntiere).toBeVisible();
    // D’abord la nouvelle largeur (sinon le poll réussirait tout de suite sur l’ancienne, où la
    // phrase tient sur une ligne). Puis les deux cadres d’un coup : séparés, ils tomberaient de part
    // et d’autre du reflux et compareraient deux mises en page (#1564). Le sous-titre tient en
    // entier, et dans l’en-tête, qui a grandi avec lui.
    await expect
      .poll(() =>
        phraseEntiere.evaluate((e) => {
          const bas = e.closest(".rhs-head")!.getBoundingClientRect().bottom;
          return (
            innerWidth === 640 &&
            e.scrollWidth <= e.clientWidth &&
            e.scrollHeight <= e.clientHeight &&
            e.getBoundingClientRect().bottom <= bas
          );
        }),
      )
      .toBe(true);
  });

for (const [volet, phrase] of [
  ["Enregistrés", /^Visibles de vous seul/],
  ["Brouillons", /^Messages commencés/],
] as const)
  test(`texte espacé, le sous-titre du volet « ${volet} » se lit en entier (#1552, RGAA 10.12)`, async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: new RegExp(`^${volet}`) }).click();
    const phraseEntiere = page.locator("aside .rhs-head").getByText(phrase);
    await expect(phraseEntiere).toBeVisible();
    await page.addStyleTag({
      content: "* { line-height: 1.5 !important; letter-spacing: 0.12em !important; word-spacing: 0.16em !important }",
    });
    await expect.poll(() => coupe(phraseEntiere)).toBe(false);
  });

test("à 320 px, le nom de chaque thème se lit en entier (#1552)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: /^Mon compte/ }).first().click();
  await page.getByRole("menuitem", { name: /^Apparence/ }).click();
  const themes = page.getByRole("dialog", { name: "Apparence" }).locator(".theme-option-name");
  await expect(themes.first()).toBeVisible();
  await page.setViewportSize({ width: 320, height: 640 });
  for (const theme of await themes.all()) await expect.poll(() => coupe(theme), (await theme.textContent()) ?? "").toBe(false);
});

test("à 320 px, « Aller à… » : chaque nom de canal se lit en entier (#1552)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.keyboard.press("ControlOrMeta+k");
  const noms = page.getByRole("option").locator("> .ellipsis");
  await expect(noms.first()).toBeVisible();
  await page.setViewportSize({ width: 320, height: 640 });
  for (const nom of await noms.all()) {
    await nom.scrollIntoViewIfNeeded();
    await expect.poll(() => coupe(nom), (await nom.textContent()) ?? "").toBe(false);
  }
});
