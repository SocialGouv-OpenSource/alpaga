// Envoyer une photo ou un fichier depuis le téléphone (#336), en mode démo. Sur iPhone, le
// trombone ouvre tout de suite le menu d'iOS. Sous Android, dont la WebView n'a pas ce menu,
// il ouvre une feuille : photos, appareil photo ou fichiers. Les essais ouvrent le
// sélecteur du navigateur ; l'appareil photo et la galerie se vérifient à la recette.
import type { FileChooser, Locator, Page } from "@playwright/test";
import { appuiLong, expect, ouvrirDemo, test } from "../outils";

const feuille = (page: Page) => page.getByRole("dialog", { name: "Joindre un fichier" });

async function ouvrirGeneral(page: Page, depart: string) {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "général", exact: true }).tap();
  const canal = page.getByRole("region", { name: "#général" });
  await expect(canal).toBeVisible();
  return canal;
}

/** Choisit des fichiers dans le sélecteur ouvert ; une image est dessinée dans la page. */
const donner = (selecteur: FileChooser, noms: string[]) =>
  selecteur.element().evaluate(async (champ, noms) => {
    const transfert = new DataTransfer();
    for (const nom of noms) {
      if (/\.(png|jpg)$/.test(nom)) {
        const toile = document.createElement("canvas");
        toile.width = 40;
        toile.height = 30;
        toile.getContext("2d")?.fillRect(0, 0, 40, 30);
        const type = nom.endsWith(".png") ? "image/png" : "image/jpeg";
        const octets = await new Promise<Blob>((fini) => toile.toBlob((b) => fini(b as Blob), type));
        transfert.items.add(new File([octets], nom, { type }));
      } else {
        transfert.items.add(new File(["octets"], nom, { type: nom.endsWith(".pdf") ? "application/pdf" : "text/plain" }));
      }
    }
    (champ as HTMLInputElement).files = transfert.files;
    champ.dispatchEvent(new Event("change", { bubbles: true }));
  }, noms);

/** Touche le trombone, puis, sous Android, le choix de la feuille ; rend le sélecteur ouvert. */
async function choisir(page: Page, canal: Locator, android: boolean, choix: string): Promise<FileChooser> {
  const ouvert = page.waitForEvent("filechooser");
  await canal.getByRole("button", { name: "Joindre un fichier" }).tap();
  if (android) await feuille(page).getByRole("button", { name: choix }).tap();
  return ouvert;
}

/** Ce que le champ demande au système. */
const demande = async (selecteur: FileChooser) =>
  selecteur.element().evaluate((noeud) => {
    const champ = noeud as HTMLInputElement;
    return { accept: champ.accept, capture: champ.getAttribute("capture"), plusieurs: champ.multiple };
  });

test("une photo et un fichier partent avec leur légende ; un fichier retiré ne part pas", async ({
  page,
  depart,
  browserName,
}) => {
  const android = browserName === "chromium";
  const canal = await ouvrirGeneral(page, depart);
  const joints = canal.getByRole("list", { name: "Fichiers joints" });

  await donner(await choisir(page, canal, android, "Choisir des photos"), ["plage.png"]);
  await expect(joints.getByRole("listitem")).toHaveCount(1);
  await expect(joints.getByRole("listitem").locator("img")).toBeVisible();
  await donner(await choisir(page, canal, android, "Choisir des fichiers"), ["compte-rendu.pdf", "brouillon.txt"]);
  await expect(joints.getByRole("listitem")).toHaveCount(3);
  await joints.getByRole("button", { name: "Retirer brouillon.txt" }).tap();
  await expect(joints.getByRole("listitem")).toHaveCount(2);

  await canal.getByRole("textbox", { name: "Message dans #général" }).fill("Vue du bureau.");
  await canal.getByRole("button", { name: "Envoyer", exact: true }).tap();
  await expect(joints).toHaveCount(0);
  await expect(canal.getByRole("button", { name: "Ouvrir plage.png" })).toBeVisible();
  await expect(canal.locator(".attachment", { hasText: "compte-rendu.pdf" })).toBeVisible();
  await expect(canal.getByText("Vue du bureau.")).toBeVisible();
  await expect(canal.getByText("brouillon.txt")).toHaveCount(0);
});

test("Android : la feuille demande au système la galerie, l'appareil photo ou les documents", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "la WebView d'Android, donc Chromium");
  // Le pont d'Android, simulé : ce qui efface du téléphone les photos prises (#383).
  await page.addInitScript(() => {
    const w = window as unknown as { __effacees: number };
    w.__effacees = 0;
    Object.assign(window, {
      AlpagaAndroid: {
        insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
        systemBars: () => undefined,
        clearPhotos: () => void w.__effacees++,
      },
    });
  });
  const canal = await ouvrirGeneral(page, depart);
  const joints = canal.getByRole("list", { name: "Fichiers joints" });

  const photos = await choisir(page, canal, true, "Choisir des photos");
  expect(await demande(photos)).toEqual({ accept: "image/*", capture: null, plusieurs: true });

  const appareil = await choisir(page, canal, true, "Prendre une photo");
  await expect(feuille(page)).toBeHidden();
  expect(await demande(appareil)).toEqual({ accept: "image/*", capture: "environment", plusieurs: false });
  await donner(appareil, ["JPEG_20261223_101500_42.jpg"]);
  await expect(joints.getByRole("listitem")).toHaveCount(1);
  // Un nom lisible, puisque tout le canal le lira.
  await expect(joints).toContainText("Photo 2026-12-23 10.15.00.jpg");
  // La page l'a gardée en mémoire : le téléphone n'en garde rien.
  expect(await page.evaluate(() => (window as unknown as { __effacees: number }).__effacees)).toBe(1);

  // L'appareil photo ne reste pas demandé pour le choix suivant.
  const fichiers = await choisir(page, canal, true, "Choisir des fichiers");
  expect(await demande(fichiers)).toEqual({ accept: "", capture: null, plusieurs: true });
});

test("iPhone : le trombone ouvre tout de suite le menu d'iOS, pour tout type de fichier", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "webkit", "iPhone");
  const canal = await ouvrirGeneral(page, depart);
  const selecteur = await choisir(page, canal, false, "");
  expect(await demande(selecteur)).toEqual({ accept: "", capture: null, plusieurs: true });
  await expect(feuille(page)).toHaveCount(0);
});

test("image sans légende : ses actions ne proposent pas de copier son nom de fichier", async ({
  page,
  depart,
  browserName,
}) => {
  const canal = await ouvrirGeneral(page, depart);
  await donner(await choisir(page, canal, browserName === "chromium", "Choisir des photos"), ["plage.png"]);
  await canal.getByRole("button", { name: "Envoyer", exact: true }).tap();
  const envoyee = canal.locator(".msg[data-id]").last();
  await expect(envoyee.getByRole("button", { name: "Ouvrir plage.png" })).toBeVisible();
  await appuiLong(page, envoyee, { x: 30, y: 10 });
  const actions = page.getByRole("dialog", { name: "Actions du message" });
  await expect(actions).toBeVisible();
  await page.mouse.up();
  await expect(actions.getByRole("button", { name: "Supprimer" })).toBeVisible();
  await expect(actions.getByRole("button", { name: "Copier le texte" })).toHaveCount(0);
});
