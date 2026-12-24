// Historique des modifications d'un message (#965), au bureau et au téléphone, en mode démo :
// « (modifié) » est un bouton qui ouvre les versions du message, de la plus récente à celle
// d'origine, avec leurs heures. Le même choix est dans « Plus d'actions ». La démo en a un
// dans la conversation avec Nadia Haddad ; avec `?refus-historique`, Tchap ne rend rien.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());

/** Ouvre la conversation avec Nadia Haddad ; rend sa zone. */
async function ouvrirConversation(page: Page, depart: string, mobile: boolean) {
  await ouvrirDemo(page, depart);
  // La liste des canaux : son nom s'affiche aussi sur ses messages de #général.
  const liste = page.getByRole(mobile ? "region" : "navigation", { name: "Canaux" });
  await toucher(liste.getByRole("button", { name: /^Nadia Haddad(,|$)/ }), mobile);
  return mobile ? page.getByRole("region", { name: /Nadia Haddad/ }) : page.getByRole("main", { name: /Nadia Haddad/ });
}

const fenetre = (page: Page) => page.getByRole("dialog", { name: "Historique des modifications" });
const versions = (page: Page) => fenetre(page).getByRole("listitem");

test("« (modifié) » ouvre les versions du message, de la plus récente à celle d'origine", async ({ page, depart, isMobile }) => {
  const fil = await ouvrirConversation(page, depart, isMobile);
  const message = fil.locator(".msg[data-id]").filter({ hasText: "je vous attends à l’entrée" });
  const marque = message.getByRole("button", { name: "(modifié)" });
  await expect(marque).toHaveAttribute("title", "Voir l’historique des modifications");
  // Un message jamais modifié n'a ni marque ni bouton.
  await expect(fil.getByRole("button", { name: "(modifié)" })).toHaveCount(1);

  await toucher(marque, isMobile);
  await expect(fenetre(page)).toContainText("Message de Nadia Haddad");
  await expect(versions(page)).toHaveCount(2);
  await expect(versions(page).nth(0)).toContainText("Version actuelle");
  await expect(versions(page).nth(0)).toContainText("Je suis arrivée au séminaire, je vous attends à l’entrée.");
  await expect(versions(page).nth(1)).toContainText("Message d’origine");
  await expect(versions(page).nth(1).locator(".version-text")).toHaveText("Je suis arrivée au séminaire.");
  // Chaque version a son heure, lisible par une machine.
  await expect(versions(page).locator("time[datetime]")).toHaveCount(2);

  await toucher(fenetre(page).getByRole("button", { name: "Fermer" }), isMobile);
  await expect(fenetre(page)).toBeHidden();
});

test("« Historique des modifications » est aussi dans les actions du message", async ({ page, depart, isMobile }) => {
  const fil = await ouvrirConversation(page, depart, isMobile);
  const modifie = fil.locator(".msg[data-id]").filter({ hasText: "je vous attends à l’entrée" });
  const intact = fil.locator(".msg[data-id]").filter({ hasText: "à dix minutes à pied" });

  // « Plus d'actions », comme au clavier : un menu au bureau, une feuille au téléphone.
  const actions = async (message: Locator) => {
    await message.getByRole("button", { name: "Plus d’actions" }).focus();
    await page.keyboard.press("Enter");
    const liste = isMobile
      ? page.getByRole("dialog", { name: "Actions du message" })
      : page.getByRole("menu", { name: "Actions du message" });
    await expect(liste).toBeVisible();
    return liste.getByRole(isMobile ? "button" : "menuitem", { name: "Historique des modifications" });
  };

  await expect(await actions(intact)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await toucher(await actions(modifie), isMobile);
  await expect(versions(page)).toHaveCount(2);
});

test("chaque modification ajoute une version", async ({ page, depart, isMobile }) => {
  test.skip(isMobile, "au téléphone, la modification se fait dans la zone de saisie du bas : son parcours a ses essais");
  const fil = await ouvrirConversation(page, depart, isMobile);
  await fil.getByRole("textbox", { name: /^Message dans / }).fill("Rendez-vous à 14 h");
  await page.keyboard.press("Enter");
  const message = fil.locator(".msg[data-id]").filter({ hasText: /Rendez-vous à 1\d h/ });
  await expect(message).toHaveCount(1);
  await expect(message.getByRole("button", { name: "(modifié)" })).toHaveCount(0);

  for (const texte of ["Rendez-vous à 15 h", "Rendez-vous à 16 h, salle B"]) {
    await message.getByRole("button", { name: "Plus d’actions" }).focus();
    await page.keyboard.press("Enter");
    await page.getByRole("menu", { name: "Actions du message" }).getByRole("menuitem", { name: "Modifier" }).click();
    await fil.getByRole("textbox", { name: "Modifier le message" }).fill(texte);
    await page.keyboard.press("Enter");
    await expect(message).toContainText(texte);
    // La modification finie, le focus revient à la zone de saisie du bas, à l'image suivante :
    // après le nouveau texte. L'essai qui mettait aussitôt le focus sur « Plus d'actions » se le
    // faisait reprendre, et son Entrée partait dans la zone vide.
    await expect(fil.getByRole("textbox", { name: /^Message dans / })).toBeFocused();
  }

  await message.getByRole("button", { name: "(modifié)" }).click();
  await expect(versions(page).locator(".version-text")).toHaveText([
    "Rendez-vous à 16 h, salle B",
    "Rendez-vous à 15 h",
    "Rendez-vous à 14 h",
  ]);
  await expect(versions(page).locator("strong")).toHaveText(["Version actuelle", "Modification", "Message d’origine"]);
});

test("si Tchap ne rend pas les versions, la fenêtre le dit", async ({ page, depart, isMobile }) => {
  const fil = await ouvrirConversation(page, `${depart}${depart.includes("?") ? "&" : "?"}refus-historique`, isMobile);
  await toucher(fil.getByRole("button", { name: "(modifié)" }), isMobile);
  await expect(fenetre(page).getByRole("alert")).toHaveText("Historique illisible\u00a0: Tchap ne répond pas.");
  await expect(versions(page)).toHaveCount(0);
});
