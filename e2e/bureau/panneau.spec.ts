// Panneau de droite redimensionnable (#344) : 440 px au départ ; une poignée à la souris
// et au clavier, de 320 px à ce qui laisse 400 px au canal ; une largeur retenue.
import type { Locator, Page } from "@playwright/test";
import { expect, focusAuClavier, guetter, ouvrirDemo, test } from "../outils";

async function ouvrirFil(page: Page) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
  await page.getByRole("main").getByRole("button", { name: /^\d+ réponses?/ }).first().click();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await expect(fil).toBeVisible();
  return fil;
}

const largeur = (zone: Locator) => zone.evaluate((e) => Math.round(e.getBoundingClientRect().width));
const poigneeDe = (fil: Locator) => fil.getByRole("separator", { name: "Largeur du panneau" });

/** Fait glisser la poignée de `dx` pixels (vers la gauche si négatif). */
async function glisser(page: Page, poignee: Locator, dx: number) {
  const boite = await poignee.boundingBox();
  if (!boite) throw new Error("poignée invisible");
  const x = boite.x + boite.width / 2;
  const y = boite.y + boite.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y, { steps: 5 });
  await page.mouse.up();
}

test("440 px au départ ; au clavier, ← et → de 16 px, Début et Fin aux bornes", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fil = await ouvrirFil(page);
  const poignee = poigneeDe(fil);
  expect(await largeur(fil)).toBe(440);
  await expect(poignee).toHaveAttribute("aria-orientation", "vertical");
  await expect(poignee).toHaveAttribute("aria-valuenow", "440");
  await expect(poignee).toHaveAttribute("aria-valuetext", "440 pixels");
  await expect(poignee).toHaveAttribute("aria-valuemin", "320");
  await poignee.focus();
  await page.keyboard.press("ArrowLeft");
  await expect(poignee).toHaveAttribute("aria-valuenow", "456");
  expect(await largeur(fil)).toBe(456);
  await page.keyboard.press("Shift+ArrowRight");
  await expect(poignee).toHaveAttribute("aria-valuenow", "392");
  await page.keyboard.press("Home");
  await expect(poignee).toHaveAttribute("aria-valuenow", "320");
  expect(await largeur(fil)).toBe(320);
  // Au plus large, le canal garde 400 px.
  await page.keyboard.press("End");
  await expect(poignee).toHaveAttribute("aria-valuenow", (await poignee.getAttribute("aria-valuemax")) ?? "");
  expect(await largeur(page.getByRole("main"))).toBe(400);
});

test("sans glisser : « Élargir » et « Rétrécir » de 64 px, inactifs aux bornes (WCAG 2.5.7)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fil = await ouvrirFil(page);
  const poignee = poigneeDe(fil);
  const elargir = fil.getByRole("button", { name: "Élargir le panneau" });
  const retrecir = fil.getByRole("button", { name: "Rétrécir le panneau" });
  // La poignée et les boutons disent quel panneau ils règlent.
  const id = (await fil.getAttribute("id")) ?? "";
  expect(id).not.toBe("");
  for (const reglage of [poignee, elargir, retrecir]) await expect(reglage).toHaveAttribute("aria-controls", id);
  // Des cibles d'au moins 24 px (WCAG 2.5.8), là où la poignée n'offre que 9 px de prise.
  for (const bouton of [elargir, retrecir]) {
    const boite = await bouton.boundingBox();
    expect(boite?.width ?? 0).toBeGreaterThanOrEqual(24);
    expect(boite?.height ?? 0).toBeGreaterThanOrEqual(24);
  }
  await elargir.click();
  expect(await largeur(fil)).toBe(504);
  await expect(poignee).toHaveAttribute("aria-valuenow", "504");
  await retrecir.click();
  await retrecir.click();
  expect(await largeur(fil)).toBe(376);
  // À la plus petite largeur, « Rétrécir » est inactif : un clic ne change plus rien.
  await retrecir.click();
  expect(await largeur(fil)).toBe(320);
  await expect(retrecir).toHaveAttribute("aria-disabled", "true");
  // Playwright ne clique pas un bouton inactif : le clic est forcé, comme un vrai clic.
  await retrecir.click({ force: true });
  expect(await largeur(fil)).toBe(320);
  await expect(elargir).not.toHaveAttribute("aria-disabled", /.*/);
  // Jusqu'à la plus grande, au clavier : « Élargir » devient inactif et garde le focus.
  const max = Number(await poignee.getAttribute("aria-valuemax"));
  await elargir.focus();
  for (let i = 0; i < 20 && (await largeur(fil)) < max; i++) await page.keyboard.press("Enter");
  expect(await largeur(fil)).toBe(max);
  await expect(elargir).toHaveAttribute("aria-disabled", "true");
  await expect(elargir).toBeFocused();
  await expect(retrecir).not.toHaveAttribute("aria-disabled", /.*/);
});

test("à la souris : glisser le bord, dans les bornes ; double-clic pour revenir à 440 px", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fil = await ouvrirFil(page);
  const poignee = poigneeDe(fil);
  await glisser(page, poignee, -60);
  expect(await largeur(fil)).toBe(500);
  await expect(poignee).toHaveAttribute("aria-valuenow", "500");
  await glisser(page, poignee, 400);
  expect(await largeur(fil)).toBe(320);
  await glisser(page, poignee, -900);
  expect(await largeur(page.getByRole("main"))).toBe(400);
  await poignee.dblclick();
  expect(await largeur(fil)).toBe(440);
  await expect(poignee).toHaveAttribute("aria-valuenow", "440");
});

test("la largeur est retenue : après un rechargement, et pour les autres panneaux", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fil = await ouvrirFil(page);
  await glisser(page, poigneeDe(fil), -80);
  expect(await largeur(fil)).toBe(520);
  await page.reload();
  await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toBeAttached();
  expect(await largeur(await ouvrirFil(page))).toBe(520);
  // Le panneau des membres, ouvert ensuite, garde la même largeur.
  await page.getByRole("main").getByRole("button", { name: /^Membres du canal/ }).click();
  const membres = page.getByRole("complementary", { name: "Membres" });
  await expect(membres).toBeVisible();
  expect(await largeur(membres)).toBe(520);
});

test("fenêtre réduite : ni un clic sur la poignée, ni ← ou Fin à la borne, ne remplacent la largeur choisie (#1805)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fil = await ouvrirFil(page);
  await glisser(page, poigneeDe(fil), -80);
  expect(await largeur(fil)).toBe(520);
  await page.setViewportSize({ width: 1200, height: 720 });
  await expect.poll(() => largeur(fil)).toBeLessThan(520);
  const reduite = await largeur(fil);
  await glisser(page, poigneeDe(fil), 0);
  expect(await largeur(fil)).toBe(reduite);
  await poigneeDe(fil).focus();
  for (const touche of ["ArrowLeft", "End"]) await page.keyboard.press(touche);
  expect(await largeur(fil)).toBe(reduite);
  await page.setViewportSize({ width: 1280, height: 720 });
  await expect.poll(() => largeur(fil)).toBe(520);
});

test("la poignée se voit au focus du clavier, et fait partie de l'ordre de Tab", async ({ page, depart, suivant, precedent }) => {
  await ouvrirDemo(page, depart);
  const fil = await ouvrirFil(page);
  const poignee = poigneeDe(fil);
  const fond = () => poignee.evaluate((e) => getComputedStyle(e).backgroundColor);
  const avant = await fond();
  await focusAuClavier(page, poignee, suivant, precedent);
  expect(await fond()).not.toBe(avant);
});

test("« Voir dans le canal » : depuis la vue des fils, le canal s'ouvre sur le message qui a lancé le fil (#1673)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Fils de discussion/ }).click();
  const main = page.getByRole("main");
  await main.getByRole("button", { name: /^#équipe-produit · .* réponses? ·/ }).first().click();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  const origine = fil.locator(".msg[data-event-id]").first();
  const id = (await origine.getAttribute("data-event-id")) ?? "";
  expect(id).not.toBe("");
  // Le canal est quitté : seul le panneau montre ce message.
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Fils de discussion/ }).click();

  const bouton = fil.getByRole("button", { name: "Voir dans le canal" });
  const cible = await bouton.boundingBox();
  expect(cible?.height).toBeGreaterThanOrEqual(24);
  const dansLeCanal = await guetter(main, ".msg.found");
  const dansLeFil = await guetter(fil, ".msg.found");
  await bouton.focus();
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await dansLeCanal()).length).toBeGreaterThan(0);
  const message = main.locator(`.msg[data-event-id="${id}"]`);
  await expect(message).toBeFocused();
  await expect(message).toBeInViewport();
  expect(await dansLeFil()).toEqual([]);
  // Le fil reste ouvert à côté.
  await expect(fil).toBeVisible();
});

test.describe("fenêtre de 1 000 px", () => {
  test.use({ viewport: { width: 1000, height: 800 } });

  test("le panneau passe par-dessus le canal, et laisse voir son bord", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const fil = await ouvrirFil(page);
    const poignee = poigneeDe(fil);
    expect(await largeur(fil)).toBe(440);
    await poignee.focus();
    await page.keyboard.press("End");
    const bord = await page.getByRole("main").evaluate((m) => m.getBoundingClientRect().left);
    const gauche = await fil.evaluate((f) => f.getBoundingClientRect().left);
    expect(gauche - bord).toBe(48);
  });
});
