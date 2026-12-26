// Sélecteur d'emoji (#219) : la liste se charge à part, la première fois. Une catégorie
// touchée pendant « Chargement… » est gardée : la grille y va dès que la liste arrive.
// Cette arrivée dépend de la machine : sur un Mac lent, la liste met plus de 5 s à se
// charger et à s'afficher (#481). L'essai l'attend donc tout le temps qu'il a, puis vérifie
// seulement, avec le délai ordinaire, que la grille est allée à la catégorie.
import { expect, ouvrirDemo, test } from "../outils";

test("catégorie choisie pendant le chargement : la grille y va à l'arrivée de la liste", async ({
  page,
  depart,
  isMobile,
}) => {
  test.slow();
  // La liste des emojis est retenue jusqu'à ce que la catégorie soit choisie.
  let laisser = () => {};
  const retenue = new Promise<void>((fin) => (laisser = fin));
  await page.route("**/assets/compact-*.js", async (route) => {
    await retenue;
    await route.continue();
  });
  await ouvrirDemo(page, depart);
  const general = page.getByRole("button", { name: "général", exact: true });
  if (isMobile) await general.tap();
  const emoji = page.getByRole("button", { name: "Insérer un emoji" }).last();
  if (isMobile) await emoji.tap();
  else await emoji.click();
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  await expect(selecteur.getByText("Chargement…")).toBeVisible();
  const drapeaux = selecteur.getByRole("button", { name: "Drapeaux" });
  if (isMobile) await drapeaux.tap();
  else await drapeaux.click();
  laisser();
  const groupe = selecteur.getByRole("group", { name: "Drapeaux" });
  await expect(groupe).toBeAttached({ timeout: test.info().timeout });
  await expect(groupe).toBeInViewport();
});

test("première ouverture : une catégorie à la fois, et l'emoji actif dit une fois la grille entière (#1106)", async ({
  page,
  depart,
  isMobile,
}) => {
  test.slow();
  await ouvrirDemo(page, depart);
  const general = page.getByRole("button", { name: "général", exact: true });
  if (isMobile) await general.tap();
  const emoji = page.getByRole("button", { name: "Insérer un emoji" }).last();
  await expect(emoji).toBeVisible();
  // À chaque changement de la page : le nombre d'emojis posés, et si un emoji actif est annoncé.
  await page.evaluate(() => {
    const w = window as unknown as { etapes: { poses: number; annonce: boolean }[] };
    w.etapes = [];
    new MutationObserver(() => {
      const poses = document.querySelectorAll('.emoji-picker [role="option"]').length;
      const annonce = !!document.querySelector(".emoji-picker [aria-activedescendant]");
      const avant = w.etapes.at(-1);
      if (poses && (poses !== avant?.poses || annonce !== avant.annonce)) w.etapes.push({ poses, annonce });
    }).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["aria-activedescendant"] });
  });
  if (isMobile) await emoji.tap();
  else await emoji.click();
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  const recherche = selecteur.getByRole("combobox", { name: "Rechercher un emoji" });
  await expect(recherche).toHaveAttribute("aria-activedescendant", /.+/, { timeout: test.info().timeout });
  const etapes = await page.evaluate(() => (window as unknown as { etapes: { poses: number; annonce: boolean }[] }).etapes);
  const total = await selecteur.getByRole("option").count();
  expect(total).toBeGreaterThan(1500);
  // D'un coup, les 1 900 emojis figeaient l'app plusieurs secondes sur une machine lente.
  expect(etapes[0].poses).toBeLessThan(400);
  expect(new Set(etapes.map((e) => e.poses)).size).toBe(await selecteur.getByRole("group").count());
  // Un lecteur d'écran compte la liste quand il annonce l'emoji actif : elle est alors entière.
  expect(etapes.filter((e) => e.annonce).map((e) => e.poses)).toEqual([total]);
});

test("grille pas encore entière : une flèche et une catégorie marchent aussitôt (#1106)", async ({ page, depart, isMobile }) => {
  test.skip(isMobile, "les flèches, au bureau");
  test.slow();
  await ouvrirDemo(page, depart);
  const emoji = page.getByRole("button", { name: "Insérer un emoji" }).last();
  await emoji.click();
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  await expect(selecteur.getByRole("listbox", { name: "Emoji" })).toBeVisible({ timeout: test.info().timeout });
  await page.keyboard.press("Escape");
  await expect(selecteur).toBeHidden();
  // Rouvert : la liste est déjà là. La flèche part dès que la première catégorie est posée,
  // dans la même étape, avant les suivantes.
  await page.evaluate(() => {
    const w = window as unknown as { poses: number };
    const guet = new MutationObserver(() => {
      const option = document.querySelector('.emoji-picker [role="option"]');
      const champ = document.querySelector<HTMLInputElement>(".emoji-picker input");
      if (!option || !champ) return;
      guet.disconnect();
      w.poses = document.querySelectorAll('.emoji-picker [role="option"]').length;
      champ.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
    });
    guet.observe(document.body, { subtree: true, childList: true });
  });
  await emoji.click();
  await expect(selecteur.locator('[aria-selected="true"]')).toHaveAttribute("data-index", "1");
  expect(await page.evaluate(() => (window as unknown as { poses: number }).poses)).toBeLessThan(400);
  // La dernière catégorie : la grille va à son début, à un pixel près.
  await selecteur.getByRole("button", { name: "Drapeaux" }).click();
  const grille = selecteur.getByRole("listbox", { name: "Emoji" });
  const groupe = selecteur.getByRole("group", { name: "Drapeaux" });
  await expect
    .poll(async () => Math.round(Math.abs(((await groupe.boundingBox())?.y ?? 0) - ((await grille.boundingBox())?.y ?? 0))))
    .toBeLessThanOrEqual(1);
  const actif = await selecteur.locator('[aria-selected="true"]').getAttribute("data-index");
  expect(actif).toBe(await groupe.getByRole("option").first().getAttribute("data-index"));
});
