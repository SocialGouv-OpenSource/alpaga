// « Mon compte » (#945), en mode démo : la photo, recadrée avant l'envoi ; la liste rouge ;
// l'identifiant et la signature mail, à copier.
import type { Locator, Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

async function monCompte(page: Page) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Mon compte", exact: true }).click();
  const compte = page.getByRole("dialog", { name: "Mon compte" });
  // Le compte est lu dans le moteur : ses réglages arrivent un instant après la fenêtre.
  await expect(compte.getByRole("checkbox", { name: /^Liste rouge/ })).toBeVisible();
  return compte;
}

/**
 * Choisit une photo de 400 × 200, rouge à gauche et bleue à droite : le sélecteur de fichiers
 * du système ne se pilote pas, le fichier est donc posé dans le champ, comme s'il en venait.
 */
async function choisirPhoto(compte: Locator) {
  await compte.locator('input[type="file"]').evaluate(async (champ: HTMLInputElement) => {
    const toile = document.createElement("canvas");
    toile.width = 400;
    toile.height = 200;
    const dessin = toile.getContext("2d");
    if (!dessin) throw new Error("pas de dessin");
    dessin.fillStyle = "#e1000f";
    dessin.fillRect(0, 0, 200, 200);
    dessin.fillStyle = "#000091";
    dessin.fillRect(200, 0, 200, 200);
    const image = await new Promise<Blob | null>((fini) => toile.toBlob(fini, "image/png"));
    if (!image) throw new Error("image vide");
    const transfert = new DataTransfer();
    transfert.items.add(new File([image], "photo.png", { type: "image/png" }));
    champ.files = transfert.files;
    champ.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

/** La photo affichée : son type, sa taille, et sa couleur à gauche et à droite. */
async function photoEnvoyee(image: Locator) {
  return image.evaluate(async (img: HTMLImageElement) => {
    const fichier = await (await fetch(img.src)).blob();
    const photo = await createImageBitmap(fichier);
    const toile = document.createElement("canvas");
    toile.width = photo.width;
    toile.height = photo.height;
    const dessin = toile.getContext("2d");
    if (!dessin) throw new Error("pas de dessin");
    dessin.drawImage(photo, 0, 0);
    const couleur = (x: number) => {
      const [r, , b] = dessin.getImageData(Math.floor(x * photo.width), Math.floor(photo.height / 2), 1, 1).data;
      return r > 150 && b < 90 ? "rouge" : b > 100 && r < 90 ? "bleu" : `autre (${r}, ${b})`;
    };
    return { type: fichier.type, largeur: photo.width, hauteur: photo.height, gauche: couleur(0.1), droite: couleur(0.9) };
  });
}

test("photo : recadrée en carré avant l'envoi, déplacée au clavier, puis retirée (#945)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const compte = await monCompte(page);
  const menu = page.getByRole("button", { name: "Mon compte", exact: true });
  const profil = compte.locator(".account-profile");
  await expect(profil.locator("img")).toHaveCount(0);

  // « Ajouter une photo » ouvre le choix d'un fichier du système, limité aux images.
  const [choix] = await Promise.all([
    page.waitForEvent("filechooser"),
    compte.getByRole("button", { name: "Ajouter une photo" }).click(),
  ]);
  expect(await choix.element().getAttribute("accept")).toBe("image/*");

  // Le cadrage remplace le profil. Échap l'annule sans fermer la fenêtre, et rien ne part.
  await choisirPhoto(compte);
  const cadre = compte.getByRole("img", { name: /^Cadrage de la photo/ });
  const enregistrer = compte.getByRole("button", { name: "Enregistrer la photo" });
  await expect(enregistrer).toBeEnabled();
  await expect(profil).toBeHidden();
  const zoom = compte.getByRole("slider", { name: "Zoom" });
  await expect(zoom).toHaveValue("1");
  await cadre.focus();
  await page.keyboard.press("+");
  await expect(zoom).toHaveValue("1.1");
  await page.keyboard.press("Escape");
  await expect(cadre).toBeHidden();
  await expect(compte).toBeVisible();
  await expect(compte.getByRole("button", { name: "Ajouter une photo" })).toBeVisible();
  await expect(profil.locator("img")).toHaveCount(0);

  // Sans la déplacer : le carré du milieu de la photo, en JPEG. Ce qui dépasse ne part pas.
  await choisirPhoto(compte);
  await expect(enregistrer).toBeEnabled();
  await enregistrer.click();
  // L'état de la fenêtre après l'envoi, dit en entier. Cet essai a échoué une fois dans la CI
  // sans que le journal dise où la fenêtre en était, et 200 passages ne l'ont pas reproduit :
  // la prochaine fois, l'échec montrera si le cadrage est resté, si une erreur s'affiche, ou
  // si la fenêtre s'est fermée.
  await expect
    .poll(async () => ({
      fenetre: await compte.isVisible(),
      cadrage: await cadre.isVisible(),
      erreurs: await compte.locator(".row-error").allTextContents(),
      boutons: await compte.locator(".account-photo button, .cropper-actions button").allTextContents(),
    }))
    .toEqual({ fenetre: true, cadrage: false, erreurs: [], boutons: ["Changer la photo", "Retirer"] });
  await expect(profil.locator("img.ready")).toHaveCount(1);
  expect(await photoEnvoyee(profil.locator("img"))).toEqual({
    type: "image/jpeg",
    largeur: 200,
    hauteur: 200,
    gauche: "rouge",
    droite: "bleu",
  });
  // Le menu du compte la montre aussitôt.
  await expect(menu.locator("img")).toHaveCount(1);

  // « Changer la photo » : Maj → trois fois pousse la photo à droite, jusqu'au bout. Le cadre
  // ne montre plus que sa moitié gauche, et c'est elle qui part.
  await choisirPhoto(compte);
  await expect(enregistrer).toBeEnabled();
  await cadre.focus();
  for (let i = 0; i < 3; i++) await page.keyboard.press("Shift+ArrowRight");
  await enregistrer.click();
  await expect(cadre).toBeHidden();
  await expect
    .poll(async () => photoEnvoyee(profil.locator("img")))
    .toEqual({ type: "image/jpeg", largeur: 200, hauteur: 200, gauche: "rouge", droite: "rouge" });

  // « Retirer » : plus de photo, ni dans la fenêtre ni dans le menu.
  await compte.getByRole("button", { name: "Retirer" }).click();
  await expect(compte.getByRole("button", { name: "Ajouter une photo" })).toBeVisible();
  await expect(profil.locator("img")).toHaveCount(0);
  await expect(menu.locator("img")).toHaveCount(0);
});

test("liste rouge : cochée, elle le reste à la réouverture de la fenêtre ; décochée aussi (#945)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  let compte = await monCompte(page);
  const listeRouge = () => compte.getByRole("checkbox", { name: /^Liste rouge : ne pas apparaître dans l’annuaire/ });
  await expect(listeRouge()).not.toBeChecked();

  // Le choix s'affiche aussitôt ; la case attend la réponse de Tchap avant de resservir.
  await listeRouge().check();
  await expect(listeRouge()).toBeChecked();
  await expect(listeRouge()).toBeEnabled();
  await compte.getByRole("button", { name: "Terminé" }).click();
  await expect(compte).toBeHidden();

  // La fenêtre relit le compte : le réglage est bien parti.
  compte = await monCompte(page);
  await expect(listeRouge()).toBeChecked();
  await listeRouge().uncheck();
  await expect(listeRouge()).toBeEnabled();
  await page.keyboard.press("Escape");
  await expect(compte).toBeHidden();
  compte = await monCompte(page);
  await expect(listeRouge()).not.toBeChecked();
});

test("identifiant et signature mail : copiés, et la copie est confirmée (#945)", async ({
  page,
  depart,
  browserName,
  context,
}) => {
  await ouvrirDemo(page, depart);
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  const compte = await monCompte(page);

  // L'identifiant du compte.
  const identifiant = (await compte.locator(".account-id .ellipsis").textContent()) ?? "";
  expect(identifiant).toMatch(/^@[^:]+:.+$/);
  const copieDe = await guetter(compte.locator(".account-id"));
  await compte.getByRole("button", { name: "Copier l’identifiant" }).click();
  await expect.poll(copieDe).toContainEqual(expect.stringContaining("✓"));
  if (browserName === "chromium") expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(identifiant);

  // L'aperçu de la signature : un lien vers soi sur Tchap, qui ne s'ouvre pas et n'arrête pas Tab.
  const lien = `https://matrix.to/#/${identifiant}`;
  const apercu = compte.getByLabel("Aperçu de la signature");
  // Le conteneur est un groupe qui porte son nom, et son tableau n'est là que pour la
  // mise en page : le lecteur d'écran ne l'annonce pas comme un tableau de données (#1473).
  await expect(apercu).toHaveRole("group");
  await expect(apercu.locator("table")).toHaveAttribute("role", "presentation");
  const liens = apercu.getByRole("link");
  await expect(liens.filter({ hasText: "Me contacter sur Tchap" })).toHaveAttribute("href", lien);
  expect(await liens.evaluateAll((tous) => tous.map((a) => (a as HTMLAnchorElement).tabIndex))).toEqual([-1, -1]);
  const adresse = page.url();
  await liens.filter({ hasText: "Me contacter sur Tchap" }).click();
  expect(page.url()).toBe(adresse);
  expect(context.pages()).toHaveLength(1);

  // « Copier la signature » : le bouton le confirme, puis reprend son nom.
  const copier = compte.getByRole("button", { name: "Copier la signature" });
  const noms = await guetter(copier);
  await copier.click();
  await expect.poll(noms).toContain("Signature copiée ✓");
  await expect(compte.locator(".row-error")).toHaveCount(0);
  // WebKit ne laisse relire le presse-papiers qu'au geste de l'utilisateur : la confirmation suffit.
  if (browserName === "chromium") {
    const copie = await page.evaluate(async () => {
      const [element] = await navigator.clipboard.read();
      const lire = async (type: string) => (await element.getType(type)).text();
      return { texte: await lire("text/plain"), html: await lire("text/html") };
    });
    // Devant le deux-points, une espace insécable.
    expect(copie.texte).toBe(`Me contacter sur Tchap\u00a0: ${lien}`);
    // Le tableau de mise en page garde son rôle dans la copie (RGAA 5.3).
    expect(copie.html).toContain('<table role="presentation"');
    expect(copie.html).toContain(`<a href="${lien}"`);
    expect(copie.html).toContain("Me contacter sur Tchap");
  }
  await expect(copier).toBeVisible();
});
