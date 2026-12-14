// Adresse d'un lien au clavier (#245) : la souris la voit au survol (info-bulle), le
// clavier dans une bulle en bas de la fenêtre, comme la barre d'état d'un navigateur.
import { expect, focusAuClavier, ouvrirDemo, test } from "../outils";

type Suivi = Window & { ouverts: string[] };

const GRIST = "https://grist.numerique.gouv.fr/o/dnum/hK3sT9pQ/Feuille-de-route-2027";

test("au clavier, l'adresse d'un lien s'affiche en bas de la fenêtre ; Échap la masque", async ({
  page,
  depart,
  suivant,
  precedent,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
  const lien = page.getByRole("main").getByRole("link", { name: "Feuille de route 2027" });
  const bulle = page.locator(".link-status");
  await focusAuClavier(page, lien, suivant, precedent);
  await expect(bulle).toHaveText(GRIST);
  // Elle ne recouvre pas le lien.
  const [b, l] = await Promise.all([bulle.boundingBox(), lien.boundingBox()]);
  if (!b || !l) throw new Error("bulle ou lien invisible");
  expect(b.y >= l.y + l.height || b.x >= l.x + l.width || b.x + b.width <= l.x).toBe(true);
  // Échap la masque, le focus reste sur le lien.
  await page.keyboard.press("Escape");
  await expect(bulle).toBeHidden();
  await expect(lien).toBeFocused();
  // Le focus part ailleurs : la bulle ne montre plus cette adresse.
  await focusAuClavier(page, lien, suivant, precedent);
  await expect(bulle).toBeVisible();
  await page.keyboard.press(suivant);
  await expect(lien).not.toBeFocused();
  await expect(page.locator(".link-status", { hasText: GRIST })).toHaveCount(0);
});

test("au clic de la souris, pas de bulle : l'info-bulle du survol suffit", async ({ page, depart }) => {
  // Retient le lien ouvert (la démo l'ouvre par window.open), sans ouvrir d'onglet.
  await page.addInitScript(() => {
    const w = window as unknown as Suivi;
    w.ouverts = [];
    window.open = (url) => {
      w.ouverts.push(String(url));
      return null;
    };
  });
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
  const lien = page.getByRole("main").getByRole("link", { name: "Feuille de route 2027" });
  await expect(lien).toHaveAttribute("title", GRIST);
  await lien.click();
  await expect.poll(() => page.evaluate(() => (window as unknown as Suivi).ouverts)).toEqual([GRIST]);
  await expect(page.locator(".link-status")).toBeHidden();
});
