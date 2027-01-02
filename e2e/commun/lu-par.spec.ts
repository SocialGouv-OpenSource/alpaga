// Pastilles « Lu par » (#1683) : quand ceux qui lisent passent à un message plus bas, leur
// pastille y tombe. Démo ouverte avec `?lectures` : après chaque envoi, tous lisent jusqu'en bas.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

async function ouvrirGeneral(page: Page, isMobile: boolean) {
  const canal = page.getByRole("button", { name: /^général(,|$)/ });
  await (isMobile ? canal.tap() : canal.click());
  const zone = page.getByRole(isMobile ? "region" : "main", { name: "#général" });
  await expect(zone).toBeVisible();
  return zone;
}

/** Note chaque animation lancée sur une pastille : d'où elle part, et combien de temps elle dure en tout. */
const noterLesChutes = (page: Page) =>
  page.addInitScript(() => {
    const chutes: { depart: string; fin: number }[] = [];
    Object.assign(window, { chutes });
    const animer = Element.prototype.animate;
    Element.prototype.animate = function (etapes, options) {
      const animation = animer.call(this, etapes, options);
      if (this.matches(".readers .avatar")) {
        const depart = (animation.effect as KeyframeEffect).getKeyframes()[0].transform as string;
        chutes.push({ depart, fin: Number(animation.effect!.getComputedTiming().endTime) });
      }
      return animation;
    };
  });
const chutes = (page: Page) => page.evaluate(() => (window as unknown as { chutes: { depart: string; fin: number }[] }).chutes);

async function envoyer(page: Page, depart: string, isMobile: boolean) {
  await noterLesChutes(page);
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}lectures`);
  const zone = await ouvrirGeneral(page, isMobile);
  const saisie = zone.getByRole("textbox", { name: /^Message dans / });
  await saisie.fill("Qui a lu ?");
  if (isMobile) await zone.getByRole("button", { name: "Envoyer", exact: true }).tap();
  else await saisie.press("Enter");
  const message = zone.locator(".msg[data-id]").filter({ hasText: "Qui a lu ?" });
  await expect(message.getByRole("button", { name: /^Lu par / })).toBeVisible();
  return message;
}

test("les pastilles tombent sur le nouveau message, en moins d'une demi-seconde", async ({ page, depart, isMobile }) => {
  const message = await envoyer(page, depart, isMobile);
  const vues = await chutes(page);
  expect(vues).toHaveLength(isMobile ? 1 : 3);
  for (const { depart: d, fin } of vues) {
    expect(d).toMatch(/^translateY\(-\d/);
    expect(fin).toBeLessThan(500);
  }
  // Arrivées : à leur place, comme si rien n'avait bougé.
  await expect.poll(() => message.locator(".readers").evaluate((e) => e.getAnimations({ subtree: true }).length)).toBe(0);
});

test.describe("animations réduites (RGAA 13.8)", () => {
  test.use({ reducedMotion: "reduce" });
  test("les pastilles changent de message sans tomber", async ({ page, depart, isMobile }) => {
    await envoyer(page, depart, isMobile);
    expect(await chutes(page)).toEqual([]);
  });
});
