// Zone de saisie au bureau, texte grossi ou fenêtre étroite (#1460, RGAA 10.4 et 10.11) : la
// barre passe à la ligne, et aucun de ses boutons ne sort du cadre. Le zoom de l’app divise la
// largeur de la page : une fenêtre de 1280 px à 200 % en compte 640.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Les boutons de la barre qui sortent du cadre de la saisie, même en partie. */
const sortis = (saisie: Locator) =>
  saisie.evaluate((cadre) => {
    const c = cadre.getBoundingClientRect();
    return [...cadre.querySelectorAll("button")]
      .filter((b) => {
        const r = b.getBoundingClientRect();
        return r.width > 0 && (r.left < c.left || r.right > c.right || r.top < c.top || r.bottom > c.bottom);
      })
      .map((b) => b.getAttribute("aria-label") ?? b.textContent);
  });

const LARGEURS = [1280, 1024, 940, 853, 800, 731, 640, 512, 427, 320];

async function verifier(page: Page, saisie: Locator, dernier: string) {
  for (const width of LARGEURS) {
    await page.setViewportSize({ width, height: 640 });
    await expect(saisie.getByRole("button", { name: dernier, exact: true })).toBeVisible();
    await expect.poll(() => sortis(saisie), { message: `à ${width} px` }).toEqual([]);
  }
}

test("canal : tous les boutons restent dans le cadre, de 1280 à 320 px", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const saisie = page.locator("main .composer");
  await verifier(page, saisie, "Envoyer");
});

test("canal : à 200 %, « Envoyer » s’atteint sans décaler l’app", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.setViewportSize({ width: 640, height: 400 });
  const cadre = page.locator("main .composer");
  await cadre.getByRole("textbox").fill("Bonjour");
  const envoyer = cadre.getByRole("button", { name: "Envoyer", exact: true });
  await envoyer.focus();
  await expect(envoyer).toBeInViewport({ ratio: 1 });
  expect(await page.locator(".app").evaluate((app) => app.scrollLeft)).toBe(0);
});

test("modification d’un message : Annuler et Enregistrer restent dans le cadre", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const saisie = page.locator("main .composer").getByRole("textbox");
  await saisie.fill("Un message à reprendre");
  await saisie.press("Enter");
  await expect(page.locator("main .msg", { hasText: "Un message à reprendre" })).toBeVisible();
  await saisie.press("ArrowUp");
  const modification = page.locator("main .msg-edit .composer");
  await expect(modification).toBeVisible();
  await verifier(page, modification, "Enregistrer");
});
