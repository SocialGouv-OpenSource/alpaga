// Aperçu d'un lien écrit dans la zone de saisie (#16, #628), en mode démo. Avec `?apercus`,
// la démo rend un aperçu inventé pour tout lien, comme si le moteur avait lu la page : la carte
// se pose au-dessus de la zone de saisie 800 ms après la dernière frappe (`PREVIEW_DELAY`),
// le × la retire, « Remettre l'aperçu » la rend, et elle part avec le message (#939).
// La lecture d'une vraie page par le moteur a ses essais en Rust (`opengraph.rs`).
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const avec = (depart: string) => `${depart}${depart.includes("?") ? "&" : "?"}apercus`;
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const carte = (page: Page) => page.getByLabel("Aperçu joint au message");
const retirer = (page: Page) => page.getByRole("button", { name: "Retirer l’aperçu de exemple.gouv.fr" });
const remettre = (page: Page) => page.getByRole("button", { name: "Remettre l’aperçu de exemple.gouv.fr" });
const envoye = (page: Page, texte: string) =>
  page.getByRole("main").locator(".msg[data-id]").filter({ hasText: texte }).last();
const LIEN = "https://exemple.gouv.fr/plan";

async function apparence(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Apparence" }).click();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await expect(fenetre).toBeVisible();
  return fenetre;
}

test("un lien écrit reçoit son aperçu ; retiré puis remis, il part avec le message", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart));
  await expect(carte(page)).toHaveCount(0);
  await saisie(page).fill(`Le plan est en ligne : ${LIEN}`);

  await expect(carte(page)).toContainText("Plan de migration vers Tchap");
  await expect(carte(page)).toContainText("Calendrier, étapes et questions fréquentes.");
  await expect(carte(page)).toContainText("exemple.gouv.fr");

  // Le × retire la carte et rend le focus à la zone de saisie ; le texte ne change pas.
  await retirer(page).click();
  await expect(carte(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();
  await expect(saisie(page)).toHaveValue(`Le plan est en ligne : ${LIEN}`);

  // Tant que le lien est dans le texte, on peut se raviser.
  await remettre(page).click();
  await expect(carte(page)).toContainText("Plan de migration vers Tchap");
  await expect(remettre(page)).toHaveCount(0);
  await expect(saisie(page)).toBeFocused();

  await saisie(page).press("Enter");
  const message = envoye(page, "Le plan est en ligne");
  await expect(message.locator(".link-card")).toContainText("Plan de migration vers Tchap");
  await expect(
    message.getByRole("button", { name: "Ouvrir Plan de migration vers Tchap (exemple.gouv.fr)" }),
  ).toBeVisible();
  // La zone de saisie est vide, sans carte ni proposition de la remettre.
  await expect(saisie(page)).toHaveValue("");
  await expect(carte(page)).toHaveCount(0);
  await expect(remettre(page)).toHaveCount(0);
});

test("aperçu retiré : le message part sans lui", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart));
  await saisie(page).fill(`Sans aperçu : ${LIEN}`);
  await retirer(page).click();
  await expect(remettre(page)).toBeVisible();
  await saisie(page).press("Enter");

  const message = envoye(page, "Sans aperçu");
  await expect(message.getByRole("link", { name: LIEN })).toBeVisible();
  await expect(message.locator(".link-card")).toHaveCount(0);
  await expect(remettre(page)).toHaveCount(0);
});

test("le lien effacé du texte emporte sa carte, et « Remettre l'aperçu » avec lui", async ({ page, depart }) => {
  await ouvrirDemo(page, avec(depart));
  await saisie(page).fill(`À lire : ${LIEN}`);
  await expect(carte(page)).toBeVisible();
  await saisie(page).fill("À lire plus tard");
  await expect(carte(page)).toHaveCount(0);

  await saisie(page).fill(`À lire : ${LIEN}`);
  await retirer(page).click();
  await expect(remettre(page)).toBeVisible();
  await saisie(page).fill("À lire plus tard");
  await expect(remettre(page)).toHaveCount(0);
});

test("« Aperçus de liens » décoché dans « Apparence » : la carte s'en va, et le réglage est gardé", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avec(depart));
  await saisie(page).fill(`Le plan : ${LIEN}`);
  await expect(carte(page)).toBeVisible();

  let fenetre = await apparence(page);
  const laCase = () => fenetre.getByRole("checkbox", { name: /^Aperçus de liens/ });
  await expect(laCase()).toBeChecked();
  await laCase().uncheck();
  await fenetre.getByRole("button", { name: "Terminé" }).click();
  await expect(fenetre).toHaveCount(0);
  // Coupés : la carte déjà posée s'en va, sans proposition de la remettre, et le message part sans elle.
  await expect(carte(page)).toHaveCount(0);
  await expect(remettre(page)).toHaveCount(0);
  await expect(saisie(page)).toHaveValue(`Le plan : ${LIEN}`);
  await saisie(page).press("Enter");
  await expect(envoye(page, "Le plan :").locator(".link-card")).toHaveCount(0);

  // Le réglage reste sur l'appareil : il est encore décoché après un rechargement.
  await page.reload();
  await expect(saisie(page)).toBeVisible();
  fenetre = await apparence(page);
  await expect(laCase()).not.toBeChecked();
  // Recoché, un lien écrit retrouve son aperçu.
  await laCase().check();
  await fenetre.getByRole("button", { name: "Terminé" }).click();
  await saisie(page).fill(`De nouveau : ${LIEN}`);
  await expect(carte(page)).toContainText("Plan de migration vers Tchap");
});

test("coupés, Alpaga ne lit aucune page : le délai passé, un lien écrit n'a toujours pas d'aperçu", async ({
  page,
  depart,
}) => {
  // L'horloge de la page est avancée d'un coup, au lieu d'attendre : rien ne dépend de la machine.
  await page.clock.install();
  await ouvrirDemo(page, avec(depart));
  const fenetre = await apparence(page);
  await fenetre.getByRole("checkbox", { name: /^Aperçus de liens/ }).uncheck();
  await fenetre.getByRole("button", { name: "Terminé" }).click();
  await expect(fenetre).toHaveCount(0);

  await saisie(page).fill(`Sans lecture : ${LIEN}`);
  await page.clock.fastForward(5000);
  // Le message part, puis revient dans le canal : un aperçu lu entre-temps serait parti avec lui.
  await saisie(page).press("Enter");
  await expect(envoye(page, "Sans lecture").getByRole("link", { name: LIEN })).toBeVisible();
  await expect(envoye(page, "Sans lecture").locator(".link-card")).toHaveCount(0);
  await expect(carte(page)).toHaveCount(0);
});
