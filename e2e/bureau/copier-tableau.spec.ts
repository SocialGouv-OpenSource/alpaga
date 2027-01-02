// Tableau d'un message (#2011) : « Copier le tableau », comme pour un bloc de code. Ce que
// reçoit un tableur a ses essais dans `src/lib/tableCopy.test.ts`.
import type { Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

const TABLEAU = "| Poste | Montant |\n| --- | --- |\n| Salle | 120 € |\n| =1+1 | 80 € |";
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const dernier = (page: Page) => page.getByRole("main").locator(".msg[data-id] .md-table-block").last();

test("le bouton se montre au focus, copie le tableau et le confirme (#2011)", async ({ page, depart, browserName, context }) => {
  await ouvrirDemo(page, depart);
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await saisie(page).fill(TABLEAU);
  await saisie(page).press("Enter");
  const copier = dernier(page).getByRole("button", { name: "Copier le tableau", exact: true });
  const outils = dernier(page).locator(".md-tools");
  await page.mouse.move(0, 0);
  await expect(outils).toHaveCSS("opacity", "0");
  await copier.focus();
  await expect(outils).toHaveCSS("opacity", "1");
  const confirme = await guetter(copier);
  await page.keyboard.press("Enter");
  await expect(page.locator(".toast")).toHaveText("Tableau copié.");
  await expect.poll(confirme).toContainEqual(expect.stringContaining("Copié"));
  await expect(copier).toHaveAccessibleName("Copier le tableau");
  await expect(copier).toBeFocused();

  // WebKit ne laisse relire le presse-papiers qu'au geste de l'utilisateur : l'annonce suffit.
  if (browserName !== "chromium") return;
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("Poste\tMontant\nSalle\t120 €\n'=1+1\t80 €");
  // Recollé dans Alpaga, c'est de nouveau un tableau.
  await saisie(page).focus();
  await page.keyboard.press("ControlOrMeta+V");
  await expect(saisie(page)).toHaveValue(/Poste/);
  await saisie(page).press("Enter");
  await expect(dernier(page).getByRole("cell")).toHaveText(["Salle", "120 €", "'=1+1", "80 €"]);
});

test("à la souris, la barre d'actions ne couvre pas le bouton d'un message à la suite (#2011)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const large = `|${" Colonne |".repeat(12)}\n|${" --- |".repeat(12)}\n|${" valeur |".repeat(12)}`;
  for (const texte of ["Voici.", "| a | b |\n| --- | --- |\n| 1 | 2 |", large]) {
    await saisie(page).fill(texte);
    await saisie(page).press("Enter");
    if (texte === "Voici.") continue;
    await expect(page.locator(".msg.grouped[data-id] .md-table-block").last()).toBeVisible();
    await dernier(page).hover();
    await dernier(page).getByRole("button", { name: "Copier le tableau" }).click({ timeout: 3000 });
    await expect(dernier(page).locator(".md-copy")).toHaveText("Copié");
  }
});

test("sélectionné à la main, un tableau ou un bloc de code n'emporte pas « Copier » (#2011)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  for (const [texte, bloc] of [
    [TABLEAU, ".md-table-block"],
    ["```rust\nfn main() {}\n```", ".md-code"],
  ]) {
    await saisie(page).fill(texte);
    await saisie(page).press("Enter");
    const message = page.getByRole("main").locator(".msg[data-id]").filter({ has: page.locator(bloc) }).last();
    await expect(message).toContainText(bloc === ".md-code" ? "fn main" : "80 €");
    const choisi = await message.locator(".md").evaluate((el) => {
      getSelection()!.selectAllChildren(el);
      return getSelection()!.toString();
    });
    expect(choisi).toContain(bloc === ".md-code" ? "fn main" : "80 €");
    expect(choisi).not.toContain("Copier");
  }
});

test("sélectionnée à la main, une liste de tâches garde leur état (#2012)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).fill("- [ ] relire\n- [x] **envoyer**");
  await saisie(page).press("Enter");
  const liste = page.getByRole("main").locator(".msg[data-id] .md", { has: page.locator(".md-task") }).last();
  await expect(liste.getByRole("img", { name: "Fait", exact: true })).toBeVisible();
  const choisi = await liste.evaluate((el) => {
    getSelection()!.selectAllChildren(el);
    return getSelection()!.toString();
  });
  expect(choisi.trim()).toBe("[ ] relire\n[x] envoyer");
});
