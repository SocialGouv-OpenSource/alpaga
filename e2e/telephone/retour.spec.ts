// Retour en arrière du téléphone (#1905) : une couche rouverte aussitôt fermée garde son entrée
// dans l'historique. Le recul d'une fermeture n'arrive qu'un peu plus tard : les gestes sont joués
// dans la page, sans lui laisser le temps d'arriver, ce que Playwright ne peut pas faire du dehors.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const tiroir = (page: Page) => page.getByRole("dialog", { name: "Équipes" });
const bouton = (page: Page) => page.getByRole("button", { name: /^Équipes/ });

/** Ouvre, ferme et rouvre le tiroir des équipes avant que le premier recul arrive, puis l'attend. */
async function rouvrirAussitot(page: Page) {
  const etats = await bouton(page).evaluate(async (ouvrir: HTMLButtonElement) => {
    const ouvert = async () => {
      // L'affichage suit sans attendre, le recul non : lui demande un vrai tour de la page.
      for (let i = 0; i < 200; i++) await null;
      return ouvrir.getAttribute("aria-expanded");
    };
    const vus: (string | null)[] = [];
    ouvrir.click();
    vus.push(await ouvert());
    document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    vus.push(await ouvert());
    const recul = new Promise((arrive) => window.addEventListener("popstate", arrive, { once: true }));
    ouvrir.click();
    vus.push(await ouvert());
    await recul;
    return vus;
  });
  expect(etats, "ouvert, fermé, rouvert").toEqual(["true", "false", "true"]);
  expect(await page.evaluate(() => history.state), "le tiroir rouvert a son entrée").toEqual({ alpaga: 1 });
}

test("tiroir des équipes rouvert aussitôt fermé : le retour du système le ferme, sans quitter l'app (#1905)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await rouvrirAussitot(page);
  await expect(tiroir(page)).toBeVisible();
  await page.goBack();
  await expect(tiroir(page)).toBeHidden();
  await expect(bouton(page)).toBeVisible();
});

test("tiroir des équipes rouvert aussitôt fermé : refermé à l'écran, le retour suivant n'est pas perdu (#1905)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await rouvrirAussitot(page);
  await page.keyboard.press("Escape");
  await expect(tiroir(page)).toBeHidden();
  await expect.poll(() => page.evaluate(() => history.state)).toBeNull();
  // Une couche de plus : le premier retour la ferme.
  await page.getByRole("button", { name: "général", exact: true }).tap();
  const canal = page.getByRole("region", { name: "#général" });
  await expect(canal).toBeVisible();
  await page.goBack();
  await expect(canal).toBeHidden();
  await expect(bouton(page)).toBeVisible();
});
