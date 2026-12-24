// Écran de secours (#1186), bureau et téléphone : la démo s’ouvre avec `?secours`, comme après
// plusieurs fermetures de suite. Quand le moteur choisit cet écran est essayé de son côté.
import type { Page } from "@playwright/test";
import { contrastesFaibles, expect, sansNom, test } from "../outils";

const TITRE = "Alpaga ne s’est pas ouvert normalement";
const bouton = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

async function ouvrir(page: Page, depart: string, options = "secours") {
  // La démo ouvre les liens par window.open : on les retient, sans ouvrir d'onglet.
  await page.addInitScript(() => {
    const ouverts: string[] = [];
    (window as unknown as { liensOuverts: string[] }).liensOuverts = ouverts;
    window.open = (url) => {
      ouverts.push(String(url));
      return null;
    };
  });
  await page.goto(`${depart}${depart.includes("?") ? "&" : "?"}${options}`);
  await expect(page.getByRole("heading", { level: 1, name: TITRE })).toBeVisible();
}
const liens = (page: Page) => page.evaluate(() => (window as unknown as { liensOuverts: string[] }).liensOuverts);

test("il rassure, il est lu en premier, et rien du compte n'y paraît", async ({ page, depart }) => {
  await ouvrir(page, depart);
  await expect(page).toHaveTitle(`${TITRE} – Alpaga`);
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
  const main = page.getByRole("main");
  await expect(main).toContainText(/Vos messages ne sont pas perdus\s: ils sont toujours dans Tchap\./);
  await expect(page.getByRole("navigation")).toHaveCount(0);
  // Pas de mascotte sur un écran de panne : seul le logo reste.
  await expect(page.locator(".welcome-peek")).toHaveCount(0);
  expect(await sansNom(page)).toEqual([]);
  expect(await contrastesFaibles(page, "main p, main h1, main button")).toEqual([]);
});

test("« Ouvrir Tchap web » ouvre le navigateur, « Ouvrir quand même » mène aux canaux", async ({ page, depart }) => {
  await ouvrir(page, depart);
  await bouton(page, "Ouvrir Tchap web").click();
  expect(await liens(page)).toEqual(["https://tchap.gouv.fr/"]);
  await expect(page.getByRole("heading", { level: 1, name: TITRE })).toBeVisible();
  await bouton(page, "Ouvrir quand même").click();
  await expect(page.getByRole("navigation", { name: /Canaux|Sections/ })).toBeVisible();
});

test("au clavier : les trois choix, dans l'ordre", async ({ page, depart, isMobile, suivant }) => {
  test.skip(isMobile, "clavier : au bureau");
  await ouvrir(page, depart);
  for (const nom of ["Mettre à jour Alpaga", "Ouvrir quand même", "Ouvrir Tchap web"]) {
    await page.keyboard.press(suivant);
    await expect(bouton(page, nom)).toBeFocused();
  }
});

test("« Mettre à jour Alpaga » au bureau : un clic installe, un échec se réessaie", async ({ page, depart, isMobile }) => {
  test.skip(isMobile, "au téléphone, la mise à jour passe par TestFlight ou le site");
  await ouvrir(page, depart, "secours&mise-a-jour");
  // La recherche se fait dès l'ouverture, sans rien installer.
  await expect(page.getByRole("main").getByRole("status")).toHaveText("Alpaga 9.9.0 est disponible.");
  const maj = bouton(page, "Mettre à jour Alpaga");
  await maj.click();
  // La démo fait échouer la première installation.
  await expect(page.getByRole("alert")).toContainText("La mise à jour n’a pas pu s’installer.");
  // Au clavier : le bouton en attente garde le focus.
  await maj.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("main").getByRole("status")).toContainText("Installation d’Alpaga 9.9.0… Alpaga redémarrera de lui-même.");
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expect(maj).toBeFocused();
  // Pendant l'installation, rien d'autre ne s'ouvre dans Alpaga.
  await expect(bouton(page, "Ouvrir quand même")).toHaveAttribute("aria-disabled", "true");
});

test("« Mettre à jour Alpaga » sans nouvelle version : l'écran le dit", async ({ page, depart, isMobile }) => {
  test.skip(isMobile, "au téléphone, la mise à jour passe par TestFlight ou le site");
  await ouvrir(page, depart);
  const derniere = "Vous avez déjà la dernière version d’Alpaga.";
  await expect(page.getByRole("main").getByRole("status")).toHaveText(derniere);
  // Le bouton utile est alors « Ouvrir quand même ».
  await expect(bouton(page, "Ouvrir quand même")).toHaveClass(/btn-primary/);
  await expect(bouton(page, "Mettre à jour Alpaga")).not.toHaveClass(/btn-primary/);
  await bouton(page, "Mettre à jour Alpaga").click();
  await expect(page.getByRole("main").getByRole("status")).toHaveText(derniere);
});

test("paquet .deb et Android : la mise à jour se télécharge sur le site ; iPhone : TestFlight", async ({ page, depart, isMobile }, info) => {
  await ouvrir(page, depart, isMobile ? "secours" : "secours&paquet-deb");
  if (info.project.name.startsWith("iphone")) {
    await expect(page.getByText("Pour mettre Alpaga à jour, ouvrez l’application TestFlight.")).toBeVisible();
    await expect(bouton(page, "Mettre à jour Alpaga")).toHaveCount(0);
    return;
  }
  // Rien n'est cherché : l'écran ne prétend pas qu'Alpaga est à jour.
  await expect(page.getByRole("main").getByRole("status")).toBeEmpty();
  await expect(page.getByText("La dernière version se télécharge sur le site d’Alpaga.")).toBeVisible();
  await bouton(page, "Mettre à jour Alpaga").click();
  expect(await liens(page)).toEqual(["https://socialgouv-opensource.github.io/alpaga-website/"]);
});
