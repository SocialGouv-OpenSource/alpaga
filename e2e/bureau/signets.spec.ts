// Signets du canal (#941) : des liens utiles épinglés sous son en-tête, comme dans Tchap, que
// tous ses membres voient. Un signet est un message épinglé qui porte un lien ; le lien de la
// visio du canal n'en est pas un, il a son bouton dans l'en-tête.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

interface Suivi {
  ouverts: string[];
}

const DOCS = "https://docs.numerique.gouv.fr/docs/4f1c2a9e-7b3d-4e8a-9c21-5d6e7f8a9b0c/";

const signets = (page: Page) => page.getByRole("group", { name: "Signets du canal" });

async function ouvrirCanal(page: Page, nom: string) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).click();
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(nom) })).toBeVisible();
}

test("les liens épinglés du canal sont ses signets, sauf sa visio ; un clic ouvre le lien dans le navigateur (#941)", async ({
  page,
  depart,
}) => {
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
  // Sans lien épinglé, pas de barre de signets.
  await expect(signets(page)).toHaveCount(0);
  await ouvrirCanal(page, "migration-tchap");
  // Deux messages épinglés : la visio du canal et un document. Seul le document est un signet.
  await expect(signets(page).locator(".bookmark")).toHaveCount(1);
  const signet = signets(page).getByRole("button", { name: "Plan de migration", exact: true });
  await expect(signet).toHaveAttribute("title", `${DOCS} (navigateur)`);
  await signet.click();
  await expect.poll(() => page.evaluate(() => (window as unknown as Suivi).ouverts)).toEqual([DOCS]);
});

test("« Ajouter un signet… » : une adresse web est exigée ; le signet paraît sous l'en-tête, et son message est épinglé (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "migration-tchap");
  await expect(page.getByRole("button", { name: "Messages épinglés : 2 messages épinglés" })).toBeVisible();
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Ajouter un signet…" }).click();
  const fenetre = page.getByRole("dialog", { name: "Ajouter un signet" });
  await expect(fenetre).toContainText("Le lien apparaîtra sous l’en-tête de #migration-tchap, pour tous ses membres.");
  const lien = fenetre.getByRole("textbox", { name: "Lien", exact: true });
  const ajouter = fenetre.getByRole("button", { name: "Ajouter le signet" });
  await expect(lien).toBeFocused();
  await expect(ajouter).toBeDisabled();
  await lien.fill("pas une adresse");
  await expect(fenetre.getByText("Ce n’est pas une adresse web.")).toBeVisible();
  await expect(ajouter).toBeDisabled();
  await lien.fill("https://exemple.test/compte-rendu");
  await expect(fenetre.getByText("Ce n’est pas une adresse web.")).toHaveCount(0);
  await fenetre.getByRole("textbox", { name: /^Titre/ }).fill("Comptes rendus");
  await ajouter.click();
  await expect(fenetre).toBeHidden();

  await expect(signets(page).locator(".bookmark")).toHaveCount(2);
  await expect(signets(page).getByRole("button", { name: "Comptes rendus", exact: true })).toHaveAttribute(
    "title",
    "https://exemple.test/compte-rendu (navigateur)",
  );
  // Le lien est aussi envoyé dans la conversation, et épinglé.
  await expect(page.getByRole("main").locator(".msg").last().getByRole("link", { name: "Comptes rendus" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Messages épinglés : 3 messages épinglés" })).toBeVisible();
});

test("le « + » de la barre ouvre la même fenêtre ; sans titre, le signet porte le nom du site (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "équipe-produit");
  await expect(signets(page).getByRole("button", { name: "Feuille de route 2027", exact: true })).toBeVisible();
  await signets(page).getByRole("button", { name: "Ajouter un signet" }).click();
  const fenetre = page.getByRole("dialog", { name: "Ajouter un signet" });
  await fenetre.getByRole("textbox", { name: "Lien", exact: true }).fill("https://exemple.test/guide");
  await fenetre.getByRole("button", { name: "Ajouter le signet" }).click();
  await expect(fenetre).toBeHidden();
  await expect(signets(page).locator(".bookmark")).toHaveCount(2);
  await expect(signets(page).getByRole("button", { name: "exemple.test", exact: true })).toBeVisible();
});

test("retirer un signet : il quitte la barre, son message reste dans le canal (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "migration-tchap");
  await signets(page).getByRole("button", { name: "Retirer « Plan de migration » des signets" }).click();
  // C'était le seul signet : la barre disparaît avec lui.
  await expect(signets(page)).toHaveCount(0);
  await expect(page.getByRole("main").getByRole("link", { name: "Plan de migration" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Messages épinglés : 1 message épinglé" })).toBeVisible();
});

test("sans le droit d'épingler : le lien est partagé dans la conversation, sans devenir un signet (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "annonces");
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Ajouter un signet…" }).click();
  const fenetre = page.getByRole("dialog", { name: "Ajouter un signet" });
  // Le droit d'épingler est connu une fois les épinglés du canal arrivés : le bouton change alors de nom.
  const partager = fenetre.getByRole("button", { name: "Partager le lien" });
  await expect(partager).toBeVisible();
  await expect(fenetre.getByRole("button", { name: "Ajouter le signet" })).toHaveCount(0);
  await fenetre.getByRole("textbox", { name: "Lien", exact: true }).fill("https://exemple.test/note");
  await fenetre.getByRole("textbox", { name: /^Titre/ }).fill("Note de service");
  await partager.click();
  await expect(fenetre).toBeHidden();
  await expect(page.getByRole("main").locator(".msg").last().getByRole("link", { name: "Note de service" })).toBeVisible();
  await expect(signets(page)).toHaveCount(0);
});
