// La liste des raccourcis clavier (#651), dans une vraie page (#945) : ⌘ / sur Mac, Ctrl /
// ailleurs, et « Raccourcis clavier » dans le menu du compte. Elle donne les touches du
// système que la page voit, celui où l'app tourne.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Le système vu par la page : c'est lui qui choisit les touches. */
const surMac = (page: Page) => page.evaluate(() => /Mac/.test(navigator.platform));
const liste = (page: Page) => page.getByRole("dialog", { name: "Raccourcis clavier" });
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
/** Les touches données pour une action de la liste ; leurs espaces sont insécables. */
const touches = async (page: Page, action: string) =>
  (await liste(page).locator(".shortcut").filter({ hasText: action }).locator("kbd").allTextContents()).map((t) =>
    t.replace(/\u00a0/g, " "),
  );

test("⌘ / ouvre la liste des raccourcis, et la referme (#945)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(saisie(page)).toBeFocused();
  const MAC = await surMac(page);
  const raccourci = MAC ? "Meta+/" : "Control+/";
  await page.keyboard.press(raccourci);
  await expect(liste(page)).toBeVisible();
  await expect(liste(page)).toContainText(MAC ? "Sur Mac" : "Sous Windows et Linux");
  await expect(liste(page).getByRole("heading", { level: 3 })).toHaveText(["Se déplacer", "Écrire", "Lire", "Image en grand", "Alpaga"]);

  // Les touches sont celles du système : ⌘ sur Mac, Ctrl ailleurs.
  expect(await touches(page, "Cette liste des raccourcis")).toEqual([MAC ? "⌘ /" : "Ctrl /"]);
  expect(await touches(page, "Canal ouvert avant, canal ouvert après")).toEqual(MAC ? ["⌘ [", "⌘ ]"] : ["Alt ←", "Alt →"]);
  expect(await touches(page, "Envoyer le message")).toEqual(["Entrée"]);
  // L'image en grand y est (#884) : les voisines, le défilement une fois zoomée, le zoom, la taille d'origine.
  expect(await touches(page, "Image précédente, suivante")).toEqual(["←", "→"]);
  expect(await touches(page, "Zoomée, la faire défiler")).toEqual(["←", "→", "↑", "↓"]);
  expect(await touches(page, "Zoomer, dézoomer")).toEqual(["+", "−"]);
  expect(await touches(page, "Taille d’origine")).toEqual(["0"]);
  // Chaque raccourci a ses touches et ce qu'il fait.
  const lignes = liste(page).locator(".shortcut");
  expect(await lignes.count()).toBeGreaterThan(20);
  expect(await lignes.evaluateAll((toutes) => toutes.filter((l) => !l.querySelector("dt kbd") || !l.querySelector("dd")?.textContent))).toEqual([]);

  // Le même raccourci la referme ; rien n'a été tapé dans la zone de saisie.
  await page.keyboard.press(raccourci);
  await expect(liste(page)).toBeHidden();
  await expect(saisie(page)).toHaveText("");

  // Échap la ferme aussi.
  await page.keyboard.press(raccourci);
  await expect(liste(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(liste(page)).toBeHidden();
});

test("« Raccourcis clavier », dans le menu du compte, ouvre la même liste (#945)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Raccourcis clavier" }).click();
  await expect(liste(page)).toBeVisible();
  expect(await touches(page, "Cette liste des raccourcis")).toEqual([(await surMac(page)) ? "⌘ /" : "Ctrl /"]);
  await liste(page).getByRole("button", { name: "Fermer" }).click();
  await expect(liste(page)).toBeHidden();
});
