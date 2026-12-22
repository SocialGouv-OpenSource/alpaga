// Coloration syntaxique des blocs de code (#969), en mode démo : un bloc qui annonce son
// langage est coloré, dans les deux thèmes, avec des contrastes d'au moins 4,5:1. Sans
// langage, ou avec un langage inconnu, le bloc reste d'une seule couleur. Le code affiché
// et le code copié restent ceux du message.
import type { Page } from "@playwright/test";
import { contrastesFaibles, expect, ouvrirDemo, test } from "../outils";

const CODE = [
  "// Salue une personne",
  "function saluer(nom: string): string {",
  "  const fois = 2;",
  '  return `Bonjour ${nom}`.repeat(fois) + "!";',
  "}",
].join("\n");

async function envoyer(page: Page, texte: string) {
  const saisie = page.getByRole("textbox", { name: /^Message dans / });
  await saisie.fill(texte);
  await saisie.press("Enter");
}

const dernierBloc = (page: Page) => page.getByRole("main").locator(".msg[data-id] .md-code").last();

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "clair" : "sombre", () => {
    test.use({ colorScheme: theme });

    test("un bloc qui annonce son langage est coloré, et reste lisible", async ({ page, depart }) => {
      await ouvrirDemo(page, depart);
      await envoyer(page, "```ts\n" + CODE + "\n```");
      const bloc = dernierBloc(page);
      await expect(bloc.locator(".hljs-keyword").first()).toHaveText("function");
      await expect(bloc.locator(".hljs-comment")).toHaveText("// Salue une personne");
      await expect(bloc.locator(".hljs-number")).toHaveText("2");
      // Le code est celui du message, au caractère près.
      await expect(bloc.locator("pre")).toHaveText(CODE);

      // Plusieurs couleurs, toutes différentes de celle du texte simple.
      const couleurs = await bloc.locator("pre code").evaluate((code) => {
        const de = (selecteur: string) => getComputedStyle(code.querySelector(selecteur) ?? code).color;
        return { texte: getComputedStyle(code).color, cle: de(".hljs-keyword"), chaine: de(".hljs-string"), note: de(".hljs-comment") };
      });
      expect(new Set(Object.values(couleurs)).size).toBe(4);
      expect(await contrastesFaibles(page, "main .msg[data-id] .md-code pre")).toEqual([]);
    });
  });
}

test("sans langage annoncé, ou avec un langage inconnu, le bloc reste d'une seule couleur", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await envoyer(page, "```\n" + CODE + "\n```");
  await expect(dernierBloc(page).locator("pre")).toHaveText(CODE);
  await envoyer(page, "```cobol\nDISPLAY 'Bonjour'.\n```");
  await expect(dernierBloc(page).locator(".md-code-lang")).toHaveText("cobol");
  // Un bloc coloré, pour savoir que le coloriseur a eu le temps de passer sur les autres.
  await envoyer(page, "```json\n{ \"a\": 1 }\n```");
  await expect(dernierBloc(page).locator(".hljs-number")).toHaveText("1");

  const blocs = page.getByRole("main").locator(".msg[data-id] .md-code");
  const total = await blocs.count();
  await expect(blocs.nth(total - 3).locator("[class^='hljs-']")).toHaveCount(0);
  await expect(blocs.nth(total - 2).locator("[class^='hljs-']")).toHaveCount(0);
});
