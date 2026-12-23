// Visio en un clic (#840), en mode démo : la commande /visio et le bouton « Lancer une réunion Visio »
// posent dans la conversation le lien d'une nouvelle salle Visio, trois lettres, quatre, trois.
// Le lien vaut clé d'accès : son tirage vient de crypto.getRandomValues, ce que l'essai vérifie
// en imposant les octets tirés.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const LIEN = /https:\/\/visio\.numerique\.gouv\.fr\/[a-z]{3}-[a-z]{4}-[a-z]{3}/;
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const dernier = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();

/** Le lien de salle Visio du dernier message de la conversation. */
async function lienPose(page: Page) {
  await expect(dernier(page)).toContainText("Visio");
  await expect(dernier(page)).toContainText(LIEN);
  return LIEN.exec((await dernier(page).textContent()) ?? "")?.[0] ?? "";
}

test("/visio pose le lien d'une nouvelle salle, tirée par le générateur du système (#840)", async ({ page, depart }) => {
  // Le générateur du système, imposé : les octets 0, 1, 2… donnent les lettres a, b, c…
  await page.addInitScript(() => {
    crypto.getRandomValues = ((array: Uint8Array) => {
      array.forEach((_, index) => (array[index] = index));
      return array;
    }) as unknown as typeof crypto.getRandomValues;
  });
  await ouvrirDemo(page, depart);
  // Entrée choisit la commande dans la liste, puis l'envoie.
  await saisie(page).fill("/visio");
  await saisie(page).press("Enter");
  await expect(saisie(page)).toHaveValue("/visio ");
  await saisie(page).press("Enter");
  expect(await lienPose(page)).toBe("https://visio.numerique.gouv.fr/abc-defg-hij");
  await expect(saisie(page)).toHaveValue("");
});

test("« Lancer une réunion Visio », dans la fenêtre « Réunion Visio du canal » : un lien au bon format, différent à chaque fois (#840)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const liens: string[] = [];
  for (let tour = 0; tour < 2; tour++) {
    await page.getByRole("main").getByRole("button", { name: "Réunion Visio", exact: true }).click();
    const fenetre = page.getByRole("dialog", { name: "Réunion Visio du canal" });
    const lancer = fenetre.getByRole("button", { name: "Lancer une réunion Visio" });
    await expect(lancer).toBeFocused();
    await lancer.click();
    await expect(fenetre).toBeHidden();
    await expect(page.getByRole("main").locator(".msg[data-id]").filter({ hasText: LIEN })).toHaveCount(tour + 1);
    liens.push(await lienPose(page));
  }
  expect(liens[0]).toMatch(LIEN);
  expect(liens[1]).not.toBe(liens[0]);
});
