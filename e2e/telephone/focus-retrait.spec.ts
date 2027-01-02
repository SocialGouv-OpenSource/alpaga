// Ôter sa réaction fait disparaître la pastille qui a le focus : il passe à « Plus d'actions » du
// même message, et le lecteur d'écran garde sa place (#1959).
import { expect, ouvrirDemo, test } from "../outils";

test("réaction ôtée : le focus va à « Plus d'actions » du message (#1959)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^café(,|$)/ }).tap();
  await page.getByRole("textbox", { name: /^Message dans / }).fill("Qui vient ?");
  await page.getByRole("button", { name: /^Envoyer/ }).first().tap();
  const message = page.locator(".msg[data-id]").filter({ hasText: "Qui vient ?" });
  const plus = message.getByRole("button", { name: "Plus d’actions" });
  await plus.focus();
  await page.keyboard.press("Enter");
  await page.getByRole("dialog", { name: "Actions du message" }).getByRole("button", { name: "Réagir 👍" }).tap();
  const pastille = message.getByRole("button", { name: "👍 : vous" });
  await expect(pastille).toBeVisible();

  await pastille.focus();
  await page.keyboard.press("Enter");
  await expect(pastille).toHaveCount(0);
  await expect(plus).toBeFocused();
});
