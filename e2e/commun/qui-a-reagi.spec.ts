// Qui a réagi (#300), en mode démo. Sur le bureau (Chromium, WebKit) : une infobulle au
// survol ou au focus du clavier d'une réaction, qui se survole et que ferme Échap (RGAA
// 10.13). Au téléphone (iPhone, Android) : la liste à l'appui long sur la réaction.
// Partout, le lecteur d'écran lit la liste dans la description du bouton.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const QUI = "Julie Moreau, Karim Benali et Thomas Girard ont réagi avec ✅";
const AVEC_VOUS = "Julie Moreau, Karim Benali, Thomas Girard et vous avez réagi avec ✅";

/** Le message « Canaux à migrer en priorité » de #migration-tchap, et sa réaction ✅. */
async function reactionDuMessage(page: Page, mobile: boolean) {
  const canal = page.getByRole("button", { name: /^migration-tchap(,|$)/ });
  if (mobile) await canal.tap();
  else await canal.click();
  const message = page.locator(".msg[data-id]").filter({ hasText: "Canaux à migrer en priorité" });
  const reaction = message.getByRole("button", { name: "✅ : 3 personnes" });
  await expect(reaction).toBeVisible();
  return { message, reaction };
}

test("qui a réagi : dans la description de la réaction, « vous » compris", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const { message, reaction } = await reactionDuMessage(page, isMobile);
  await expect(reaction).toHaveAccessibleDescription(QUI);
  if (isMobile) await reaction.tap();
  else await reaction.click();
  const mienne = message.getByRole("button", { name: "✅ : vous et 3 autres personnes" });
  await expect(mienne).toHaveAttribute("aria-pressed", "true");
  await expect(mienne).toHaveAccessibleDescription(AVEC_VOUS);
});

test("bureau : l'infobulle au survol, puis au focus du clavier, et Échap la ferme", async ({
  page,
  depart,
  isMobile,
  suivant,
  precedent,
}) => {
  test.skip(isMobile, "au téléphone, l'appui long : essai suivant");
  await ouvrirDemo(page, depart);
  const { reaction } = await reactionDuMessage(page, false);
  const infobulle = page.getByRole("tooltip");
  await expect(infobulle).toBeHidden();

  await reaction.hover();
  await expect(infobulle).toBeVisible();
  await expect(infobulle).toContainText(QUI);
  await expect(infobulle).toContainText("Ajouter cette réaction");
  // Au-dessus de la réaction, dans la fenêtre.
  const bulle = await infobulle.boundingBox();
  const bouton = await reaction.boundingBox();
  expect(bulle && bouton && bulle.y + bulle.height <= bouton.y).toBe(true);
  await page.mouse.move(0, 0);
  await expect(infobulle).toBeHidden();

  // Au clavier (Tab, ou ⌥ Tab dans WebKit) : tout de suite, et Échap la ferme.
  await reaction.focus();
  await page.keyboard.press(precedent);
  await page.keyboard.press(suivant);
  await expect(reaction).toBeFocused();
  await expect(infobulle).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(infobulle).toBeHidden();
  await expect(reaction).toBeFocused();
});

test("bureau : l'infobulle se survole, et Échap la ferme même le focus ailleurs (RGAA 10.13)", async ({
  page,
  depart,
  isMobile,
}) => {
  test.skip(isMobile, "au téléphone, pas de survol");
  await ouvrirDemo(page, depart);
  const { reaction } = await reactionDuMessage(page, false);
  const infobulle = page.getByRole("tooltip");

  // Survolable : de la réaction à l'infobulle, elle reste, au-delà du délai de fermeture.
  await reaction.hover();
  await expect(infobulle).toBeVisible();
  const bulle = await infobulle.boundingBox();
  if (!bulle) throw new Error("infobulle invisible");
  await page.mouse.move(bulle.x + bulle.width / 2, bulle.y + bulle.height / 2, { steps: 8 });
  await page.waitForTimeout(400);
  await expect(infobulle).toBeVisible();
  // Quittée, elle se ferme.
  await page.mouse.move(0, 0);
  await expect(infobulle).toBeHidden();

  // Échap, le focus dans la zone de saisie : elle se ferme, et le focus ne bouge pas.
  const saisie = page.getByRole("textbox", { name: /^Message dans/ }).first();
  await saisie.focus();
  await reaction.hover();
  await expect(infobulle).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(infobulle).toBeHidden();
  await expect(saisie).toBeFocused();
});

test("téléphone : l'appui long sur une réaction montre qui a réagi, sans la changer", async ({ page, depart, isMobile }) => {
  test.skip(!isMobile, "sur le bureau, l'infobulle : essai précédent");
  await ouvrirDemo(page, depart);
  const { reaction } = await reactionDuMessage(page, true);
  // Le canal s'ouvre sur ses derniers messages : la réaction est plus haut. `hover` la
  // fait venir, attend qu'elle ne bouge plus et qu'elle soit bien sous le doigt : un
  // appui posé à une place mesurée pendant que la conversation glisse encore tomberait
  // à côté, sans fenêtre (#446).
  await reaction.hover();
  await page.evaluate(() => {
    const w = window as unknown as { __j: string[] };
    w.__j = [];
    const t0 = performance.now();
    for (const n of ["pointerdown", "pointerup", "pointercancel", "pointermove", "contextmenu", "click", "touchstart", "touchcancel", "dragstart", "selectstart"])
      document.addEventListener(n, (e) => w.__j.push(`${Math.round(performance.now() - t0)} ${n} ${(e.target as HTMLElement).className}`), true);
  });
  await page.mouse.down();
  const feuille = page.getByRole("dialog", { name: "Qui a réagi" });
  try {
    await expect(feuille).toBeVisible();
  } catch (e) {
    console.log("SONDE " + JSON.stringify(await page.evaluate(() => (window as unknown as { __j: string[] }).__j)));
    throw e;
  }
  await page.mouse.up();

  const liste = feuille.getByRole("list", { name: QUI });
  // Chaque ligne : l'avatar (initiales cachées au lecteur d'écran), puis le nom.
  await expect(liste.getByRole("listitem")).toHaveText([/Julie Moreau$/, /Karim Benali$/, /Thomas Girard$/]);
  // Le doigt levé n'a ni ajouté ni retiré la réaction.
  await expect(reaction).toHaveAttribute("aria-pressed", "false");
  await feuille.getByRole("button", { name: "Fermer" }).tap();
  await expect(feuille).toBeHidden();
});
