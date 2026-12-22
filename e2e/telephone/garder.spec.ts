// Garder une pièce jointe au téléphone (#336), en mode démo : la partager par la feuille du
// système, ou, sous Android, l'enregistrer dans Téléchargements. Depuis la visionneuse, la
// carte d'un fichier sain et la feuille d'actions du message. Sous Android (Chromium), le
// pont de MainActivity est simulé : il reçoit le chemin de la copie du moteur, et répond à
// l'enregistrement comme Android. Sur iPhone (WebKit), « Partager » passe par le moteur
// (#469), sans « Enregistrer dans Téléchargements ».
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

/** Le pont d'Android, simulé : il garde chaque appel. */
async function pontAndroid(page: Page) {
  await page.addInitScript(() => {
    const appels: string[][] = [];
    Object.assign(window, {
      appels,
      AlpagaAndroid: {
        insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
        systemBars: () => undefined,
        share: (chemin: string) => {
          appels.push(["partager", chemin]);
          return true;
        },
        canSaveToDownloads: () => true,
        saveToDownloads: (chemin: string, id: string) => {
          appels.push(["enregistrer", chemin]);
          // Android garde « nom (1).ext » quand le nom est pris.
          const detail = { id, name: chemin.split("/").pop()?.replace(/(\.[^.]*)$/, " (1)$1") };
          setTimeout(() => dispatchEvent(new CustomEvent("alpaga-download", { detail })), 50);
        },
      },
    });
  });
}

const appels = (page: Page) => page.evaluate(() => (window as unknown as { appels: string[][] }).appels);
const copie = (nom: string) => `/demo/cache/partage/${nom}`;

async function ouvrirSupport(page: Page, depart: string) {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^support-utilisateurs(,|$)/ })
    .tap();
  return page.getByRole("region", { name: "#support-utilisateurs" });
}

/** La feuille d'actions d'un message, par « Plus d'actions », comme au clavier. */
async function actions(page: Page, message: ReturnType<Page["locator"]>) {
  await message.getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await expect(feuille).toBeVisible();
  return feuille;
}

test("Android : partager et enregistrer depuis la visionneuse, la carte et la feuille d'actions", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "pont d'Android, simulé dans Chromium");
  await pontAndroid(page);
  const canal = await ouvrirSupport(page, depart);

  // Visionneuse : « Partager » passe la copie au pont ; « Enregistrer » dit le nom gardé.
  await canal.getByRole("button", { name: "Ouvrir plan-de-bascule.png" }).tap();
  const visionneuse = page.getByRole("dialog", { name: "plan-de-bascule.png" });
  await visionneuse.getByRole("button", { name: "Partager", exact: true }).tap();
  await expect.poll(() => appels(page)).toContainEqual(["partager", copie("plan-de-bascule.png")]);
  await visionneuse.getByRole("button", { name: "Enregistrer dans Téléchargements" }).tap();
  await expect(page.getByText("Enregistré dans Téléchargements : plan-de-bascule (1).png")).toBeVisible();
  await visionneuse.getByRole("button", { name: "Fermer" }).tap();
  await expect(visionneuse).toBeHidden();

  // Carte d'un fichier sain, après l'antivirus ; rien sur celle d'un fichier bloqué.
  await canal.getByRole("button", { name: "Partager fiche-premiers-pas.pdf" }).tap();
  await expect.poll(() => appels(page)).toContainEqual(["partager", copie("fiche-premiers-pas.pdf")]);
  await expect(canal.getByRole("button", { name: "Enregistrer fiche-premiers-pas.pdf dans Téléchargements" })).toBeVisible();
  await expect(canal.getByText("Bloqué par l’antivirus de Tchap")).toBeVisible();
  await expect(canal.getByRole("button", { name: /suivi-canaux\.xlsm/ })).toHaveCount(0);

  // Feuille d'actions : « Enregistrer dans Téléchargements » se distingue de « Enregistrer »
  // (messages enregistrés).
  await expect(canal.getByRole("button", { name: "Partager export-canaux.csv" })).toBeVisible();
  const feuille = await actions(page, canal.locator(".msg[data-id]", { hasText: "export-canaux.csv" }));
  await expect(feuille.getByRole("button", { name: "Enregistrer", exact: true })).toBeVisible();
  await feuille.getByRole("button", { name: "Enregistrer dans Téléchargements" }).tap();
  await expect(feuille).toBeHidden();
  await expect(page.getByText("Enregistré dans Téléchargements : export-canaux (1).csv")).toBeVisible();
  expect(await appels(page)).toContainEqual(["enregistrer", copie("export-canaux.csv")]);

  // Fichier bloqué : ni partage ni enregistrement dans sa feuille.
  const bloque = await actions(page, canal.locator(".msg[data-id]", { hasText: "suivi-canaux.xlsm" }));
  await expect(bloque.getByRole("button", { name: /Partager|Téléchargements/ })).toHaveCount(0);
});

test("iPhone : « Partager » depuis la visionneuse, la carte et la feuille d'actions (#469)", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "webkit", "iPhone");
  const canal = await ouvrirSupport(page, depart);
  // Carte d'un fichier sain : « Partager », sans erreur ; pas de dossier Téléchargements.
  await canal.getByRole("button", { name: "Partager fiche-premiers-pas.pdf" }).tap();
  await expect(page.getByText(/Le partage a échoué/)).toHaveCount(0);
  await expect(canal.getByRole("button", { name: /Téléchargements/ })).toHaveCount(0);
  await expect(canal.getByRole("button", { name: /suivi-canaux\.xlsm/ })).toHaveCount(0);

  await canal.getByRole("button", { name: "Ouvrir plan-de-bascule.png" }).tap();
  const visionneuse = page.getByRole("dialog", { name: "plan-de-bascule.png" });
  await expect(visionneuse.getByRole("button", { name: "Partager", exact: true })).toBeVisible();
  await visionneuse.getByRole("button", { name: "Fermer" }).tap();

  const feuille = await actions(page, canal.locator(".msg[data-id]", { hasText: "plan-de-bascule.png" }));
  await expect(feuille.getByRole("button", { name: /^Partager/ })).toBeVisible();
  await expect(feuille.getByRole("button", { name: /Téléchargements/ })).toHaveCount(0);
});
