// Contraste élevé de Windows (#955) : les couleurs forcées effacent fonds et ombres. Ce qui
// est ouvert, choisi ou masqué doit rester visible, avec les couleurs du système. Sous
// Windows, l'app tourne dans WebView2, donc Chromium : c'est le seul moteur essayé.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

test.use({ forcedColors: "active" });
test.skip(({ browserName }) => browserName !== "chromium", "Windows : WebView2, donc Chromium");

/** Valeur calculée d'une propriété, sur l'élément ou sur l'un de ses pseudo-éléments. */
function style(el: Locator, propriete: string, pseudo?: "::before") {
  return el.evaluate((e, [p, ps]) => getComputedStyle(e, ps ?? null).getPropertyValue(p as string), [propriete, pseudo]);
}

/** La couleur Highlight du thème de contraste en cours, telle que la page la calcule. */
async function couleurDuChoix(page: Page) {
  return page.evaluate(() => {
    const essai = document.createElement("span");
    essai.style.color = "Highlight";
    document.body.append(essai);
    const couleur = getComputedStyle(essai).color;
    essai.remove();
    return couleur;
  });
}

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "fond blanc" : "fond noir", () => {
    test.use({ colorScheme: theme });

    test("canal et équipe ouverts, pastilles des mentions et des autres non-lus", async ({ page, depart }) => {
      await ouvrirDemo(page, depart);
      const choix = await couleurDuChoix(page);
      const canaux = page.getByRole("navigation", { name: "Canaux" });

      const ouvert = canaux.locator(".srow.active");
      await expect(ouvert).toHaveCount(1);
      expect(await style(ouvert, "background-color", "::before")).toBe(choix);
      await expect(ouvert).toHaveCSS("color", choix);

      const equipe = page.locator(".rail-team[aria-pressed='true']");
      await expect(equipe).toHaveCSS("outline-style", "solid");
      await expect(equipe).toHaveCSS("outline-color", choix);

      // Rouge et gris se confondent : la mention est pleine, l'autre cerclée.
      const mention = canaux.locator(".badge:not(.neutral)").first();
      const autre = canaux.locator(".badge.neutral").first();
      expect(await style(mention, "background-color")).not.toBe(await style(autre, "background-color"));
      await expect(autre).toHaveCSS("box-shadow", /inset/);
    });

    test("message qui me mentionne, option choisie d'une liste", async ({ page, depart }) => {
      await ouvrirDemo(page, depart);
      const choix = await couleurDuChoix(page);
      const zone = page.getByRole("main");

      const mentionne = zone.locator(".msg.highlight").first();
      await expect(mentionne).toHaveCSS("border-left-style", "solid");
      await expect(mentionne).toHaveCSS("border-left-color", choix);

      await zone.getByRole("textbox", { name: /^Message dans / }).pressSequentially("@m");
      const option = page.getByRole("option", { selected: true });
      await expect(option).toBeVisible();
      await expect(option).toHaveCSS("outline-style", "solid");
      await expect(option).toHaveCSS("outline-color", choix);
    });

    test("modèle désigné au clavier dans les réglages de la Synthèse", async ({ page, depart }) => {
      await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}synthese`);
      const choix = await couleurDuChoix(page);
      await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Synthèse/ }).click();
      await page.getByRole("main", { name: "Synthèse" }).getByRole("button", { name: "Réglages" }).click();
      const fenetre = page.getByRole("dialog", { name: "Synthèse…" });
      await fenetre.getByRole("button", { name: "Vérifier" }).click();
      await fenetre.getByRole("combobox", { name: "Modèle" }).press("ArrowDown");
      const option = fenetre.getByRole("option", { selected: true });
      await expect(option).toBeVisible();
      await expect(option).toHaveCSS("outline-style", "solid");
      await expect(option).toHaveCSS("outline-color", choix);
    });

    test("texte masqué : il reste masqué jusqu'au clic", async ({ page, depart }) => {
      await ouvrirDemo(page, depart);
      await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
      const masque = page.getByRole("main", { name: "#migration-tchap" }).locator(".spoiler:not(.shown) .spoiler-text");
      await expect(masque).toHaveCount(1);
      await expect(masque).toHaveCSS("color", "rgba(0, 0, 0, 0)");
      expect(await style(masque, "background-color")).not.toBe("rgba(0, 0, 0, 0)");
    });
  });
}
