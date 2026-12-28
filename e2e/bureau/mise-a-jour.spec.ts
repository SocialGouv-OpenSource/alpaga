// Mise à jour de l'app de bureau (#10), côté page (#913) : la démo ouverte avec `?mise-a-jour`
// propose Alpaga 9.9.0. Le bandeau, « Plus tard », l'installation avec son avancement, l'échec
// de la première et « Réessayer », puis le bloc de « À propos d'Alpaga ». La recherche et
// l'installation réelles sont essayées dans `updates.rs`.
import type { Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

const avecMiseAJour = (depart: string) => `${depart}${depart.includes("?") ? "&" : "?"}mise-a-jour`;
const bandeau = (page: Page) => page.locator(".banner").filter({ hasText: "Alpaga 9.9.0" });

async function aPropos(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "À propos d’Alpaga" }).click();
  return page.getByRole("dialog", { name: "À propos d’Alpaga" });
}

test("bandeau d'une nouvelle version : « Plus tard » le ferme, « À propos » la propose encore", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avecMiseAJour(depart));
  // Le bandeau est dans une zone d'annonce : un lecteur d'écran l'entend sans y aller.
  const zone = page.getByRole("status").filter({ hasText: "Alpaga 9.9.0 est disponible." });
  await expect(zone).toBeVisible();
  await expect(bandeau(page).getByRole("button", { name: "Installer et redémarrer" })).toBeVisible();
  await bandeau(page).getByRole("button", { name: "Plus tard" }).click();
  await expect(bandeau(page)).toHaveCount(0);

  const fenetre = await aPropos(page);
  await expect(fenetre.getByRole("status")).toHaveText("Alpaga 9.9.0 est disponible.");
  await expect(fenetre.getByRole("button", { name: "Installer et redémarrer" })).toBeVisible();
});

test("installation : l'avancement, l'échec puis « Réessayer », jusqu'au redémarrage", async ({ page, depart }) => {
  await ouvrirDemo(page, avecMiseAJour(depart));
  const etapes = await guetter(page.locator("body"), ".banner");
  const pourcentages = await guetter(page.locator("body"), '.banner [aria-hidden="true"]');
  await bandeau(page).getByRole("button", { name: "Installer et redémarrer" }).click();
  await expect.poll(etapes).toContainEqual(expect.stringContaining("Installation d’Alpaga 9.9.0"));
  // Le pourcentage est dans le bandeau, sans être annoncé à chaque pas.
  await expect.poll(pourcentages).toContainEqual(expect.stringMatching(/50\s%/));

  // La démo fait échouer la première installation.
  await expect(bandeau(page)).toContainText(/La mise à jour vers Alpaga 9\.9\.0 a échoué\s: le téléchargement a été interrompu\./);
  await bandeau(page).getByRole("button", { name: "Réessayer" }).click();
  await expect(bandeau(page)).toContainText(/100\s%/);
  await expect(bandeau(page)).toContainText("Alpaga redémarrera de lui-même.");
  await expect(bandeau(page).getByRole("button")).toHaveCount(0);

  // Pendant l'installation, « À propos » ne relance pas de recherche.
  const fenetre = await aPropos(page);
  await expect(fenetre.getByRole("status")).toContainText("Installation d’Alpaga 9.9.0…");
  await expect(fenetre.getByRole("button", { name: "Rechercher une mise à jour" })).toBeDisabled();
});

test("sans nouvelle version : pas de bandeau, et « À propos » dit qu'Alpaga est à jour", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = await aPropos(page);
  await fenetre.getByRole("button", { name: "Rechercher une mise à jour" }).click();
  await expect(fenetre.getByRole("status")).toHaveText("Alpaga est à jour.");
  await expect(page.locator(".banner").filter({ hasText: "est disponible" })).toHaveCount(0);
});

test("paquet .deb : « À propos » dit que l'app ne se met pas à jour seule, et ouvre le site (#918)", async ({ page, depart }) => {
  // La démo ouvre les liens par window.open : on les retient, sans ouvrir d'onglet.
  await page.addInitScript(() => {
    const ouverts: string[] = [];
    (window as unknown as { liensOuverts: string[] }).liensOuverts = ouverts;
    window.open = (url) => {
      ouverts.push(String(url));
      return null;
    };
  });
  await ouvrirDemo(page, `${depart}${depart.includes("?") ? "&" : "?"}paquet-deb`);
  const fenetre = await aPropos(page);
  await expect(fenetre).toContainText("Cette installation ne se met pas à jour toute seule.");
  // Une recherche répondrait toujours « Alpaga est à jour » : elle n'est pas proposée.
  await expect(fenetre.getByRole("button", { name: "Rechercher une mise à jour" })).toHaveCount(0);
  await expect(fenetre).not.toContainText("Alpaga est à jour.");

  await fenetre.getByRole("button", { name: "Télécharger la dernière version" }).click();
  const ouverts = await page.evaluate(() => (window as unknown as { liensOuverts: string[] }).liensOuverts);
  expect(ouverts).toEqual(["https://socialgouv-opensource.github.io/alpaga-website/"]);
});

test("« Nouveautés » : les versions sautées, lues avant d'installer, au clavier (#1340)", async ({ page, depart }) => {
  await ouvrirDemo(page, avecMiseAJour(depart));
  const bouton = bandeau(page).getByRole("button", { name: "Nouveautés" });
  await bouton.focus();
  await page.keyboard.press("Enter");

  const fenetre = page.getByRole("dialog", { name: "Nouveautés" });
  // La plus récente en tête ; ni la version non publiée, ni celle déjà installée.
  await expect(fenetre.getByRole("heading", { level: 3 })).toHaveText([
    /^Version 9\.9\.0\s*12 janvier 2027$/,
    /^Version 9\.8\.0\s*5 janvier 2027$/,
    /^Version 9\.7\.0\s*20 décembre 2026$/,
  ]);
  await expect(fenetre).not.toContainText("Déjà installée");
  // Le focus est dans la fenêtre ; Tab mène aux notes, qui défilent au clavier.
  await expect(fenetre.getByRole("button", { name: "Fermer" }).first()).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(fenetre.getByRole("region", { name: "Notes de version" })).toBeFocused();

  await page.keyboard.press("Escape");
  await expect(fenetre).toHaveCount(0);
  await expect(bouton).toBeFocused();
});

test("« Nouveautés » depuis « À propos » : Échap y ramène, et l'installation part de la fenêtre (#1340)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, avecMiseAJour(depart));
  const aPro = await aPropos(page);
  await aPro.getByRole("button", { name: "Nouveautés" }).click();
  const fenetre = page.getByRole("dialog", { name: "Nouveautés" });
  await expect(fenetre).toBeVisible();
  await expect(aPro).toHaveCount(0);

  await page.keyboard.press("Escape");
  await expect(aPro.getByRole("button", { name: "Nouveautés" })).toBeFocused();

  await aPro.getByRole("button", { name: "Nouveautés" }).click();
  await fenetre.getByRole("button", { name: "Installer et redémarrer" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(bandeau(page)).toContainText("Installation d’Alpaga 9.9.0");
});

test("nouvelle version pour un macOS plus récent : pas de bandeau, et « À propos » dit quoi faire (#1431)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, `${avecMiseAJour(depart)}=macos`);
  const fenetre = await aPropos(page);
  await expect(fenetre.getByRole("status")).toHaveText(
    "Alpaga 9.9.0 demande macOS 14 ou plus. Ce Mac est sous macOS 13.6. Mettez macOS à jour pour recevoir cette version.",
  );
  await expect(fenetre.getByRole("button", { name: "Rechercher une mise à jour" })).toBeEnabled();
  await expect(fenetre.getByRole("button", { name: "Installer et redémarrer" })).toHaveCount(0);
  await expect(bandeau(page)).toHaveCount(0);
});
