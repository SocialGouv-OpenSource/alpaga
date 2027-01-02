// Replier les images (#1774), comme dans Mattermost : la flèche sous une image ne laisse que son
// nom et sa taille, et la rouvre ; « Apparence » les replie toutes, et le choix reste après un
// rechargement.
import type { Page } from "@playwright/test";
import { expect, immobile, joindre, ouvrirDemo, test } from "../outils";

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

test("dans un fil, une image se replie et se rouvre, le focus reste sur sa flèche (#1831)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirSupport(page);
  const message = page.getByRole("main").locator(".msg[data-id]").filter({ hasText: NOM });
  await message.hover();
  await message.getByRole("button", { name: "Répondre dans le fil" }).click();
  const fil = page.getByRole("complementary", { name: /^Fil/ });
  const flecheDuFil = fil.getByRole("button", { name: `Image ${NOM}`, exact: true });
  const imageDuFil = fil.getByRole("button", { name: `Ouvrir ${NOM}` });
  await expect(imageDuFil).toBeVisible();

  for (const repliee of [true, false]) {
    await flecheDuFil.focus();
    await page.keyboard.press("Enter");
    await expect(flecheDuFil).toHaveAttribute("aria-expanded", String(!repliee));
    await expect(imageDuFil).toHaveCount(repliee ? 0 : 1);
    await expect(flecheDuFil).toBeFocused();
    await expect(flecheDuFil).toBeInViewport();
  }
});

test("« Replier les images » laisse à sa place le message qu’on lisait (#1831)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const zone = page.getByRole("main");
  const saisie = zone.getByRole("textbox", { name: /^Message dans / });
  const envoyer = async (de: number, a: number) => {
    for (let i = de; i <= a; i++) {
      await saisie.fill(`Ligne ${i}`);
      await saisie.press("Enter");
      await expect(saisie).toHaveValue("");
    }
  };
  // Une image au milieu d'une longue conversation : de quoi remonter, et redescendre.
  await envoyer(1, 14);
  const base64 = await page.evaluate(() => {
    const toile = Object.assign(document.createElement("canvas"), { width: 1200, height: 540 });
    toile.getContext("2d")!.fillRect(0, 0, 1200, 540);
    return toile.toDataURL("image/png").split(",")[1];
  });
  await joindre(zone.locator('input[type="file"]'), [{ nom: "schema.png", type: "image/png", base64 }]);
  await expect(zone.getByRole("button", { name: "Retirer schema.png" })).toBeVisible();
  await saisie.press("Enter");
  const schema = zone.getByRole("button", { name: "Ouvrir schema.png" });
  await expect(schema).toBeVisible();
  await envoyer(15, 44);

  for (const [lu, ou] of [
    ["Ligne 13", "l'image est juste en dessous"],
    ["Ligne 22", "l'image est au-dessus de l'écran"],
  ]) {
    const ligne = zone.locator(".msg[data-id]").filter({ hasText: new RegExp(`${lu}(?!\\d)`) });
    // Le message lu, en haut de la conversation.
    await ligne.evaluate((e) => e.scrollIntoView({ block: "start", behavior: "instant" }));
    await immobile(page);
    const haut = () => ligne.evaluate((e) => e.getBoundingClientRect().top);
    const avant = await haut();
    if (lu === "Ligne 13") await expect(schema).toBeInViewport();
    else await expect(schema).not.toBeInViewport();
    await replierToutes(page, true);
    await expect(schema).toHaveCount(0);
    await immobile(page);
    // Un pixel d'arrondi, selon le moteur. L'image, elle, en fait 162.
    expect(Math.abs((await haut()) - avant), ou).toBeLessThanOrEqual(1);
    await replierToutes(page, false);
    await expect(schema).toHaveCount(1);
  }
});
