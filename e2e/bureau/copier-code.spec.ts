// Bloc de code (#788) : le bouton « Copier », dans une vraie page (#893). Il porte un nom
// accessible, avec la langue quand elle est dite, se montre au focus comme au survol, copie
// le code tel quel et le confirme.
import type { Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

const CODE = 'fn main() {\n    println!("Bonjour");\n}';

async function envoyer(page: Page, texte: string) {
  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  await saisie.fill(texte);
  await saisie.press("Enter");
}

test("« Copier le code » copie le bloc tel quel et le confirme (#893)", async ({ page, depart, browserName, context }) => {
  await ouvrirDemo(page, depart);
  if (browserName === "chromium") await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await envoyer(page, "```rust\n" + CODE + "\n```");

  const bloc = page.getByRole("main").locator(".msg[data-id] .md-code").last();
  await expect(bloc.locator("pre")).toHaveText(CODE);
  await expect(bloc.locator(".md-code-lang")).toHaveText("rust");
  const copier = bloc.getByRole("button", { name: "Copier le code rust", exact: true });

  // Sans survol, les outils du bloc sont effacés ; au clavier, le focus les montre.
  const outils = bloc.locator(".md-tools");
  await expect(outils).toHaveCSS("opacity", "0");
  await copier.focus();
  await expect(outils).toHaveCSS("opacity", "1");
  const confirme = await guetter(copier);
  await page.keyboard.press("Enter");
  await expect(page.locator(".toast")).toHaveText("Code copié.");
  await expect.poll(confirme).toContainEqual(expect.stringContaining("Copié"));
  // Le nom du bouton ne change pas : c'est l'annonce qui dit que la copie est faite.
  await expect(copier).toHaveAccessibleName("Copier le code rust");
  await expect(copier).toBeFocused();

  // WebKit ne laisse relire le presse-papiers qu'au geste de l'utilisateur : l'annonce suffit.
  if (browserName !== "chromium") return;
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(CODE);
});

test("bloc sans langue : le bouton s'appelle « Copier le code » (#893)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "```\nligne une\nligne deux\n```");
  const bloc = page.getByRole("main").locator(".msg[data-id] .md-code").last();
  await expect(bloc.locator("pre")).toHaveText("ligne une\nligne deux");
  await expect(bloc.locator(".md-code-lang")).toHaveCount(0);
  await expect(bloc.getByRole("button", { name: "Copier le code", exact: true })).toBeAttached();
});

test("à la souris, la barre d'actions laisse libre le bouton d'un message à la suite (#2015)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "Voici.");
  for (const code of ["npm run verifier", "a\nb\nc\nd\ne"]) {
    await envoyer(page, "```\n" + code + "\n```");
    const message = page.getByRole("main").locator(".msg.grouped[data-id]").last();
    await expect(message.locator("pre")).toHaveText(code);
    await message.locator(".md-code").hover();
    const barre = message.locator(".acts");
    await expect(barre).toHaveCSS("opacity", "1");
    const copier = message.getByRole("button", { name: "Copier le code" });
    const [b, c] = await Promise.all([barre.boundingBox(), copier.boundingBox()]);
    if (!b || !c) throw new Error("barre ou bouton invisible");
    expect(b.y + b.height).toBeLessThanOrEqual(c.y);
    await copier.click({ timeout: 3000 });
    await expect(copier).toHaveText("Copié");
    // Le pointeur va du message à sa barre sans la perdre.
    await message.getByRole("button", { name: "Répondre dans le fil" }).hover({ timeout: 3000 });
    await expect(barre).toHaveCSS("opacity", "1");
  }
});
