// Contraste renforcé (#956) : avec « Augmenter le contraste » (Mac, iPhone), les textes
// atténués passent à 7:1 au moins, les traits et les bords à 3:1 au moins, dans les deux
// thèmes. Sans le réglage, rien ne change.
import type { Locator } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Contraste entre la couleur `devant` d'un élément (texte, bord, fond d'un trait) et le fond opaque le plus proche. */
function contraste(el: Locator, devant: string, pseudo?: "::before") {
  return el.evaluate(
    (e, [propriete, ps]) => {
      const rgb = (c: string) => (c.match(/[\d.]+/g) ?? []).map(Number);
      const lum = ([r, g, b]: number[]) => {
        const f = (v: number) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
        return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
      };
      let fond = [255, 255, 255];
      for (let p: Element | null = e; p; p = p.parentElement) {
        const c = rgb(getComputedStyle(p).backgroundColor);
        if (c.length === 3 || c[3] === 1) {
          fond = c.slice(0, 3);
          break;
        }
      }
      const [a, b] = [lum(rgb(getComputedStyle(e, ps ?? null).getPropertyValue(propriete as string))), lum(fond)];
      return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
    },
    [devant, pseudo],
  );
}

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
    test.use({ colorScheme: theme, contrast: "more" });

    test("textes atténués à 7:1, traits et bords à 3:1", async ({ page, depart }) => {
      await ouvrirDemo(page, depart);
      const zone = page.getByRole("main");
      const colonne = page.getByRole("navigation", { name: "Canaux" });

      expect(await contraste(zone.locator(".msg-time").first(), "color"), "heure d'un message").toBeGreaterThanOrEqual(7);
      expect(await contraste(zone.locator(".intro p"), "color"), "description du canal").toBeGreaterThanOrEqual(7);
      expect(await contraste(colonne.locator(".srow.read").first(), "color"), "canal lu").toBeGreaterThanOrEqual(7);
      expect(await contraste(zone.locator(".composer"), "border-top-color"), "bord de la zone de saisie").toBeGreaterThanOrEqual(
        4.5,
      );
      expect(await contraste(zone.locator(".day"), "background-color", "::before"), "trait du jour").toBeGreaterThanOrEqual(3);
    });

    test("sans le réglage, les couleurs habituelles", async ({ page, depart }) => {
      await page.emulateMedia({ contrast: "no-preference" });
      await ouvrirDemo(page, depart);
      expect(await contraste(page.getByRole("main").locator(".msg-time").first(), "color")).toBeLessThan(7);
    });
  });
}
