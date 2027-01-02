// Masquer une conversation privée de la liste (#1825), en mode démo : on n'en sort pas, elle se
// retrouve par « Aller à… ». Son retour au message suivant se décide dans le moteur
// (`src-tauri/src/matrix/hidden_tests.rs`).
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const rangee = (page: Page, nom: string) => canaux(page).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });
const masquer = (page: Page) => page.getByRole("menuitem", { name: "Masquer de la liste" });

test("au clavier, « Masquer de la liste » : la rangée voisine prend le focus, et « Aller à… » fait revenir la conversation (#1825)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const bouton = canaux(page).getByRole("button", { name: "Options de Karim Benali" });
  await bouton.focus();
  await page.keyboard.press("Enter");
  await masquer(page).focus();
  await page.keyboard.press("Enter");
  await expect(rangee(page, "Karim Benali")).toHaveCount(0);
  await expect(rangee(page, "Sophie Martin, Luc Petit")).toBeFocused();

  await page.keyboard.press("ControlOrMeta+k");
  const fenetre = page.getByRole("dialog", { name: "Aller à ou rechercher" });
  await fenetre.getByRole("combobox").fill("Karim");
  await fenetre.getByRole("option", { name: /Karim Benali/ }).first().click();
  await expect(page.getByRole("heading", { level: 1, name: /Karim Benali/ })).toBeVisible();
  await expect(rangee(page, "Karim Benali")).toBeVisible();
});

test("masquée alors qu'elle est ouverte, la conversation laisse la place à un canal (#1825)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await rangee(page, "Nadia Haddad").click();
  await expect(page.getByRole("heading", { level: 1, name: /Nadia Haddad/ })).toBeVisible();
  await rangee(page, "Nadia Haddad").click({ button: "right" });
  await masquer(page).click();
  await expect(rangee(page, "Nadia Haddad")).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText(/Nadia Haddad/);
});

test("ni un canal, ni un favori non lu ne se masquent (#1825)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  for (const nom of ["café", "Marie Lefèvre"]) {
    await canaux(page).getByRole("button", { name: `Options de ${nom}` }).click();
    await expect(page.getByRole("menuitem", { name: "Notifications…" })).toBeVisible();
    await expect(masquer(page)).toHaveCount(0);
    await page.keyboard.press("Escape");
  }
});
