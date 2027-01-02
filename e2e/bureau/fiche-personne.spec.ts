// La fiche d'une personne (#503), dans une vraie page (#945) : un clic sur le nom ou la photo
// de l'auteur d'un message l'ouvre, avec son adresse e-mail à copier et « Envoyer un
// message ». « Ignorer cette personne… » a son essai dans `ignorer.spec.ts`.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const titre = (page: Page) => page.getByRole("heading", { level: 1 });
const fiche = (page: Page, nom: string) => page.getByRole("dialog", { name: nom });
const nomDansLeCanal = (page: Page, nom: string) =>
  page.getByRole("main").getByRole("button", { name: nom, exact: true }).first();

test("le nom de l'auteur ouvre sa fiche : adresse e-mail copiée, Échap rend le focus au nom (#945)", async ({
  page,
  depart,
  browserName,
  context,
}) => {
  await ouvrirDemo(page, depart);
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const nom = nomDansLeCanal(page, "Nadia Haddad");
  await expect(nom).toHaveAttribute("aria-expanded", "false");
  await nom.click();
  const nadia = fiche(page, "Nadia Haddad");
  await expect(nadia).toBeFocused();
  await expect(nom).toHaveAttribute("aria-expanded", "true");
  await expect(nadia.getByRole("heading", { level: 2 })).toHaveText("Nadia Haddad");

  // L'adresse est demandée à l'ouverture, puis se copie d'un clic ; la copie est annoncée.
  await expect(nadia.locator(".person-card-value")).toHaveText("nh@example.org");
  await expect(nadia.getByRole("status")).toHaveText("");
  await nadia.getByRole("button", { name: "Copier l’adresse e-mail" }).click();
  await expect(nadia.getByRole("button", { name: "Adresse e-mail copiée" })).toBeVisible();
  await expect(nadia.getByRole("status")).toHaveText("Adresse e-mail copiée");
  // WebKit ne laisse relire le presse-papiers qu'au geste de l'utilisateur : l'annonce suffit.
  if (browserName === "chromium") expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("nh@example.org");

  // Échap ferme la fiche, pas le canal, et le focus revient au nom.
  await page.keyboard.press("Escape");
  await expect(nadia).toBeHidden();
  await expect(nom).toBeFocused();
  await expect(nom).toHaveAttribute("aria-expanded", "false");
});

test("la photo de l'auteur ouvre la même fiche ; un clic à côté la ferme (#945)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const message = page
    .getByRole("main")
    .locator(".msg[data-id]")
    .filter({ has: page.getByRole("button", { name: "Nadia Haddad", exact: true }) })
    .first();
  await message.locator(".person-avatar").click();
  await expect(fiche(page, "Nadia Haddad")).toBeVisible();
  // Un second clic sur la photo la referme.
  await message.locator(".person-avatar").click();
  await expect(fiche(page, "Nadia Haddad")).toBeHidden();
  await message.locator(".person-avatar").click();
  await expect(fiche(page, "Nadia Haddad")).toBeVisible();
  await titre(page).click();
  await expect(fiche(page, "Nadia Haddad")).toBeHidden();
});

test("« Envoyer un message » ouvre la conversation qui existe déjà (#945)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await nomDansLeCanal(page, "Nadia Haddad").click();
  await fiche(page, "Nadia Haddad").getByRole("button", { name: "Envoyer un message" }).click();
  await expect(fiche(page, "Nadia Haddad")).toBeHidden();
  await expect(titre(page)).toHaveText("Nadia Haddad");
  await expect(page.getByRole("textbox", { name: "Message dans Nadia Haddad" })).toBeFocused();
  await expect(page.getByRole("main")).not.toContainText("Nouvelle conversation privée");
  await expect(canaux(page).getByRole("button", { name: "Nadia Haddad", exact: true })).toHaveCount(1);
});

test("« Envoyer un message » à une personne sans conversation : créée au premier message (#945)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const PERSONNE = "Sophie Martin";
  await expect(canaux(page).getByRole("button", { name: PERSONNE, exact: true })).toHaveCount(0);
  await canaux(page).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  await expect(titre(page)).toHaveText(/migration-tchap/);
  await nomDansLeCanal(page, PERSONNE).click();
  await fiche(page, PERSONNE).getByRole("button", { name: "Envoyer un message" }).click();
  await expect(titre(page)).toHaveText(PERSONNE);
  await expect(page.getByRole("main")).toContainText("Nouvelle conversation privée");
  await expect(canaux(page).getByRole("button", { name: PERSONNE, exact: true })).toHaveCount(0);

  const saisie = page.getByRole("textbox", { name: `Message à ${PERSONNE}` });
  await saisie.fill("Bonjour Sophie.");
  await saisie.press("Enter");
  await expect(canaux(page).getByRole("button", { name: PERSONNE, exact: true })).toHaveCount(1);
  await expect(page.getByRole("main").locator(".msg[data-id]")).toContainText("Bonjour Sophie.");
});

test("sa propre fiche : son adresse, mais ni message ni « Ignorer » (#945)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  await saisie.fill("Un message de moi.");
  await saisie.press("Enter");
  const dernier = page.getByRole("main").locator(".msg[data-id]").last();
  await expect(dernier).toContainText("Un message de moi.");
  await dernier.getByRole("button", { name: "Vous", exact: true }).click();
  const moi = fiche(page, "Vous");
  await expect(moi.locator(".person-card-value")).toHaveText("vous@example.org");
  await expect(moi.getByRole("button", { name: "Envoyer un message" })).toHaveCount(0);
  await expect(moi.getByRole("button", { name: "Ignorer cette personne…" })).toHaveCount(0);
  await expect(moi.getByRole("heading", { name: /^Canaux en commun/ })).toHaveCount(0);
});

test("les canaux en commun : leur nombre, et chacun s'ouvre au clavier (#1815)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const depuis = (await titre(page).innerText()).replace(/^#/, "");
  await nomDansLeCanal(page, "Nadia Haddad").click();
  const nadia = fiche(page, "Nadia Haddad");
  const liste = nadia.getByRole("list").getByRole("button");
  await expect(liste.first()).toBeVisible();
  const nombre = await liste.count();
  await expect(nadia.getByRole("heading", { level: 3 })).toHaveText(`Canaux en commun (${nombre})`);
  // La fiche reste entière dans la fenêtre, et sa conversation privée n'est pas dans la liste.
  const cadre = (await nadia.boundingBox())!;
  expect(cadre.y).toBeGreaterThanOrEqual(0);
  expect(cadre.y + cadre.height).toBeLessThanOrEqual(page.viewportSize()!.height);
  await expect(liste.filter({ hasText: "Nadia Haddad" })).toHaveCount(0);

  const autre = liste.filter({ hasNotText: depuis }).first();
  const nom = await autre.locator(".person-card-channel-name").innerText();
  await autre.focus();
  await page.keyboard.press("Enter");
  await expect(nadia).toBeHidden();
  await expect(titre(page)).toHaveText(`#${nom}`);
  await expect(page.getByRole("textbox", { name: /^Message dans / })).toBeFocused();
});

// Texte agrandi : la fenêtre ne fait plus que 420 px de haut pour la page.
test("dans une fenêtre basse, la fiche y tient et son dernier bouton se voit au clavier (#1815)", async ({ page, depart }) => {
  await page.setViewportSize({ width: 800, height: 420 });
  await ouvrirDemo(page, depart);
  await nomDansLeCanal(page, "Karim Benali").click();
  const karim = fiche(page, "Karim Benali");
  await expect(karim.locator(".person-card-value")).toBeVisible();
  const boutons = karim.getByRole("button");
  await expect(boutons.nth(3)).toBeVisible();
  const cadre = (await karim.boundingBox())!;
  expect(cadre.y).toBeGreaterThanOrEqual(0);
  expect(cadre.y + cadre.height).toBeLessThanOrEqual(420);
  await boutons.last().focus();
  // Pas 1 : la liste défile au pixel près, et le bouton peut en perdre un tiers.
  await expect(boutons.last()).toBeInViewport({ ratio: 0.9 });
});
