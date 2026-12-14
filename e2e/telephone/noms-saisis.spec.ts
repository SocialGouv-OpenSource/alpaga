// Noms saisis (#437) : un nom de canal ou de section sans caractère visible est refusé à la
// saisie, avec un message annoncé, relié au champ. La règle est celle du moteur (#381). Les
// fenêtres sont les mêmes au bureau et au téléphone ; l'essai passe par le téléphone.
import { expect, ouvrirDemo, test } from "../outils";

test("nouveau canal : un nom fait de caractères invisibles est refusé et dit, une lettre suffit", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: "Nouveau canal" }).tap();
  const fenetre = page.getByRole("dialog", { name: "Nouveau canal" });
  const nom = fenetre.getByRole("textbox", { name: "Nom" });
  const creer = fenetre.getByRole("button", { name: "Créer le canal" });
  await expect(nom).toBeFocused();

  // Largeur nulle, joint de mots, braille vide : rien de visible.
  await page.keyboard.insertText("\u200B\u2060\u2800");
  const erreur = fenetre.getByRole("alert");
  await expect(erreur).toHaveText(/aucun caractère visible/);
  await expect(nom).toHaveAttribute("aria-invalid", "true");
  await expect(nom).toHaveAccessibleDescription(/aucun caractère visible/);
  await expect(creer).toBeDisabled();

  // Une lettre : le nom est lisible, le message part, le bouton revient.
  await page.keyboard.insertText("a");
  await expect(erreur).toHaveCount(0);
  await expect(nom).not.toHaveAttribute("aria-invalid", "true");
  await expect(creer).toBeEnabled();
});
