// Petite fenêtre (#160, #173) : sous 600 px de large, la liste des canaux se range dans un
// tiroir, que le bouton « Liste des canaux » (☰) ouvre par-dessus le canal. Il se referme
// avec Échap, d'un clic à côté, ou dès qu'on choisit un canal (#988). `accessibilite.spec.ts`
// vérifie seulement que rien ne déborde à 320 px.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const bouton = (page: Page) => page.getByRole("button", { name: "Liste des canaux", exact: true });
const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });

test.describe("fenêtre de 560 px", () => {
  test.use({ viewport: { width: 560, height: 800 } });

  test("☰ ouvre la liste des canaux en tiroir ; Échap et un clic à côté la referment (#988)", async ({
    page,
    depart,
  }) => {
    await ouvrirDemo(page, depart);
    // Au départ : la liste est rangée, le canal occupe la fenêtre.
    await expect(canaux(page)).toBeHidden();
    await expect(bouton(page)).toHaveAttribute("aria-expanded", "false");
    await expect(saisie(page)).toBeVisible();

    await bouton(page).click();
    await expect(bouton(page)).toHaveAttribute("aria-expanded", "true");
    await expect(canaux(page)).toBeVisible();
    // Le focus entre dans le tiroir, sur le canal ouvert ; le canal dessous ne s'atteint plus.
    await expect(canaux(page).getByRole("button", { name: "général", exact: true })).toBeFocused();
    await expect(page.locator("main")).toHaveAttribute("inert");

    // Échap : le tiroir se referme, et le focus revient au bouton qui l'a ouvert.
    await page.keyboard.press("Escape");
    await expect(canaux(page)).toBeHidden();
    await expect(bouton(page)).toHaveAttribute("aria-expanded", "false");
    await expect(bouton(page)).toBeFocused();
    await expect(page.locator("main")).not.toHaveAttribute("inert");

    // Un clic à côté, sur le canal resté visible à droite du tiroir.
    await bouton(page).click();
    await expect(canaux(page)).toBeVisible();
    const tiroir = await canaux(page).boundingBox();
    expect(tiroir).not.toBeNull();
    await page.mouse.click((tiroir?.x ?? 0) + (tiroir?.width ?? 0) + 40, 400);
    await expect(canaux(page)).toBeHidden();
    await expect(bouton(page)).toHaveAttribute("aria-expanded", "false");
  });

  test("choisir un canal dans le tiroir l'ouvre et referme le tiroir, prêt à écrire (#988)", async ({
    page,
    depart,
  }) => {
    await ouvrirDemo(page, depart);
    await bouton(page).click();
    await canaux(page).getByRole("button", { name: "café", exact: true }).click();
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("#café");
    await expect(canaux(page)).toBeHidden();
    await expect(bouton(page)).toHaveAttribute("aria-expanded", "false");
    await expect(saisie(page)).toBeFocused();
  });
});

test("fenêtre ordinaire : la liste des canaux est à l'écran, sans bouton ☰ (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(canaux(page)).toBeVisible();
  await expect(bouton(page)).toBeHidden();
});
