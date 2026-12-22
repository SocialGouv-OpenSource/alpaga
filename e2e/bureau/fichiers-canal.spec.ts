// « Fichiers du canal » (#671, #941) : les images et documents partagés, les plus récents
// d'abord, dans le panneau de droite. Depuis le menu du canal, ou au clic droit dans la liste.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const panneauFichiers = (page: Page) => page.getByRole("complementary", { name: "Fichiers" });

async function ouvrirSupport(page: Page) {
  await canaux(page).getByRole("button", { name: /^support-utilisateurs(,|$)/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: /support-utilisateurs/ })).toBeVisible();
}

test("« Fichiers du canal » : les plus récents d'abord, jusqu'où la recherche est allée, et les filtres (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirSupport(page);
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Fichiers du canal" }).click();
  const panneau = panneauFichiers(page);
  await expect(panneau).toContainText("support-utilisateurs");
  const fichiers = panneau.locator(".files-list li");
  await expect(fichiers).toHaveCount(4);
  await expect(fichiers.locator(".file-row-name")).toHaveText([
    "suivi-canaux.xlsm",
    "export-canaux.csv",
    "fiche-premiers-pas.pdf",
    "plan-de-bascule.png",
  ]);
  // Chaque fichier dit sa taille et qui l'a envoyé.
  await expect(fichiers.nth(1)).toContainText("18 Ko · Sophie Martin");
  // Le panneau dit jusqu'où il a cherché : ici, tout l'historique, donc rien à chercher plus loin.
  await expect(panneau.locator(".files-foot")).toHaveText("Tout l’historique du canal a été parcouru.");
  await expect(panneau.getByRole("button", { name: "Chercher plus loin" })).toHaveCount(0);

  const filtres = panneau.getByRole("group", { name: "Afficher" });
  await expect(filtres.getByRole("button", { name: "Tout" })).toHaveAttribute("aria-pressed", "true");
  await filtres.getByRole("button", { name: "Images" }).click();
  await expect(filtres.getByRole("button", { name: "Images" })).toHaveAttribute("aria-pressed", "true");
  await expect(fichiers.locator(".file-row-name")).toHaveText(["plan-de-bascule.png"]);
  await filtres.getByRole("button", { name: "Documents" }).click();
  await expect(fichiers).toHaveCount(3);
  await expect(fichiers.filter({ hasText: "plan-de-bascule.png" })).toHaveCount(0);
});

test("une image s'ouvre en grand depuis le panneau ; un document n'a que « Télécharger » (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirSupport(page);
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Fichiers du canal" }).click();
  const panneau = panneauFichiers(page);
  const document = panneau.locator(".files-list li").filter({ hasText: "fiche-premiers-pas.pdf" });
  await expect(document.getByRole("button")).toHaveCount(1);
  await expect(document.getByRole("button", { name: "Télécharger fiche-premiers-pas.pdf" })).toBeVisible();
  const image = panneau.locator(".files-list li").filter({ hasText: "plan-de-bascule.png" });
  await expect(image.getByRole("button", { name: "Télécharger plan-de-bascule.png" })).toBeVisible();
  await image.getByRole("button", { name: "Voir plan-de-bascule.png" }).click();
  const visionneuse = page.getByRole("dialog", { name: /plan-de-bascule\.png/ });
  await expect(visionneuse).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(visionneuse).toBeHidden();
  await expect(panneau).toBeVisible();
});

test("canal sans fichier : le panneau le dit, filtre par filtre (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Fichiers du canal" }).click();
  const panneau = panneauFichiers(page);
  await expect(panneau).toContainText("Aucun fichier trouvé dans ce canal.");
  await expect(panneau.locator(".files-list")).toHaveCount(0);
  await panneau.getByRole("button", { name: "Images" }).click();
  await expect(panneau).toContainText("Aucune image trouvée dans ce canal.");
  await panneau.getByRole("button", { name: "Documents" }).click();
  await expect(panneau).toContainText("Aucun document trouvé dans ce canal.");
});

test("« Fichiers… » au clic droit sur un canal de la liste : ses fichiers, pas ceux du canal ouvert (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/général/);
  await canaux(page).getByRole("button", { name: /^support-utilisateurs(,|$)/ }).click({ button: "right" });
  await page.getByRole("menu", { name: "Canal support-utilisateurs" }).getByRole("menuitem", { name: "Fichiers…" }).click();
  const panneau = panneauFichiers(page);
  await expect(panneau).toContainText("support-utilisateurs");
  await expect(panneau.locator(".files-list li")).toHaveCount(4);
});
