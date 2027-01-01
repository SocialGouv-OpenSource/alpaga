// Replier les images (#1774), comme dans Mattermost : la flèche sous une image ne laisse que son
// nom et sa taille, et la rouvre ; « Apparence » les replie toutes, et le choix reste après un
// rechargement.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const NOM = "plan-de-bascule.png";
const fleche = (page: Page) => page.getByRole("main").getByRole("button", { name: `Image ${NOM}`, exact: true });
const image = (page: Page) => page.getByRole("main").getByRole("button", { name: `Ouvrir ${NOM}` });

async function ouvrirSupport(page: Page) {
  await page
    .getByRole("navigation", { name: "Canaux" })
    .getByRole("button", { name: /^support-utilisateurs(,|$)/ })
    .click();
  await expect(fleche(page)).toBeVisible();
}

async function replierToutes(page: Page, oui: boolean) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Apparence", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await fenetre.getByRole("checkbox", { name: /^Replier les images/ }).setChecked(oui);
  await page.keyboard.press("Escape");
  await expect(fenetre).toHaveCount(0);
}

test("une image se replie et se rouvre au clavier, le focus reste sur sa flèche (#1774)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirSupport(page);
  await expect(image(page)).toBeVisible();
  await expect(fleche(page)).toHaveAttribute("aria-expanded", "true");

  await fleche(page).focus();
  await page.keyboard.press("Enter");
  await expect(image(page)).toHaveCount(0);
  await expect(fleche(page)).toHaveAttribute("aria-expanded", "false");
  await expect(fleche(page)).toBeFocused();
  // Le nom et la taille restent, et la flèche est toujours à l'écran.
  await expect(page.getByRole("main").locator(".msg-image-meta", { hasText: `${NOM} · 86 Ko` })).toBeVisible();
  await expect(fleche(page)).toBeInViewport();

  // Repliée, elle le reste quand on revient dans le canal.
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^café(,|$)/ }).click();
  await ouvrirSupport(page);
  await expect(image(page)).toHaveCount(0);

  await fleche(page).focus();
  await page.keyboard.press("Enter");
  await expect(image(page)).toBeVisible();
  await expect(fleche(page)).toBeFocused();
  await expect(fleche(page)).toBeInViewport();
});

test("« Replier les images » les replie toutes, aussi après un rechargement (#1774)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirSupport(page);
  await replierToutes(page, true);
  await expect(image(page)).toHaveCount(0);

  await page.reload();
  await ouvrirSupport(page);
  await expect(image(page)).toHaveCount(0);
  // Une seule s'ouvre sans toucher au réglage.
  await fleche(page).click();
  await expect(image(page)).toBeVisible();

  await replierToutes(page, false);
  await expect(image(page)).toBeVisible();
});
