// Citer une personne absente du canal (#1824), au téléphone : l'avis tient sur deux lignes dans la
// zone de saisie, et se touche au doigt. Le choix dans la liste et l'envoi ont leur essai au bureau,
// dans `bureau/mentionner.spec.ts`.
import { expect, ouvrirDemo, test } from "../outils";

test("l'avis d'une personne absente se lit en entier, et l'étiquette suit la saisie (#1824)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: /général/ }).first().click();
  await page.getByRole("textbox", { name: /^Message dans / }).focus();
  // L'horloge arrêtée, les membres ne sont pas encore lus : la liste propose qui a écrit dans le
  // canal, et l'avis n'arrive qu'après la mention choisie, sans que la zone de saisie change.
  await page.clock.install();
  await page.clock.pauseAt(Date.now() + 60_000);
  await page.keyboard.type("Merci @nad");
  await expect(page.getByRole("option", { name: /Nadia Haddad/ })).toBeVisible();
  await page.keyboard.press("Enter");
  const etiquette = page.locator(".composer .mention-mirror mark");
  const avis = page.locator(".composer-absent");
  await expect(etiquette).toHaveText("@Nadia Haddad");
  await expect(avis).toHaveCount(0);
  await page.clock.resume();
  await expect(avis).toContainText("n’est pas dans ce canal et ne recevra pas de notification.");
  // L'avis pousse la zone de saisie : l'étiquette de la mention la suit, elle restait 50 px trop haut.
  await expect
    .poll(() => page.evaluate(() => {
      const haut = (s: string) => document.querySelector(s)?.getBoundingClientRect().top ?? NaN;
      return Math.abs(haut(".composer .mention-mirror") - haut(".composer textarea"));
    }))
    .toBeLessThan(1);

  const inviter = avis.getByRole("button", { name: "Inviter Nadia Haddad dans ce canal" });
  await expect(inviter).toBeInViewport({ ratio: 1 });
  await inviter.tap();
  await expect(avis).toHaveCount(0);
});
