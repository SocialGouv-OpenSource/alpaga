// Noms en couleur (#1008), comme dans Element : dans « Apparence », le nom de chaque auteur
// prend la teinte de son avatar. Chaque teinte se lit à 4,5:1 au moins sur tous les fonds
// des messages, en clair comme en sombre. Décochée, le nom garde la couleur du texte.
import type { Page } from "@playwright/test";
import { contrastesFaibles, expect, ouvrirDemo, test } from "../outils";

async function cocher(page: Page, oui: boolean) {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Apparence", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await fenetre.getByRole("checkbox", { name: /^Noms en couleur/ }).setChecked(oui);
  await page.keyboard.press("Escape");
  await expect(fenetre).toHaveCount(0);
}

/** Les teintes des noms dont le contraste sur un fond de message est sous 4,5:1. */
async function teintesFaibles(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const couleur = (v: string) => {
      const essai = document.createElement("span");
      essai.style.color = `var(${v})`;
      document.body.append(essai);
      const c = getComputedStyle(essai).color.match(/\d+/g)!.slice(0, 3).map(Number);
      essai.remove();
      return c;
    };
    const lum = ([r, g, b]: number[]) => {
      const f = (v: number) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
      return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
    };
    const faibles: string[] = [];
    for (let i = 0; i < 8; i++) {
      for (const fond of ["--bg", "--msg-hover", "--highlight", "--selected"]) {
        const [a, b] = [lum(couleur(`--name-${i}`)), lum(couleur(fond))];
        const rapport = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
        if (rapport < 4.5) faibles.push(`--name-${i} sur ${fond} : ${rapport.toFixed(2)}:1`);
      }
    }
    return faibles;
  });
}

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
    test.use({ colorScheme: theme });

    test("les teintes des noms se lisent sur tous les fonds des messages", async ({ page, depart }) => {
      await ouvrirDemo(page, depart);
      expect(await teintesFaibles(page)).toEqual([]);
    });
  });
}

test("cochée : chaque auteur a sa teinte, gardée au rechargement ; décochée, la couleur du texte", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const noms = page.getByRole("main").locator(".msg-name");
  const texte = await page.getByRole("main").locator(".msg-body").first().evaluate((el) => getComputedStyle(el).color);
  await expect(noms.first()).toHaveCSS("color", texte);

  await cocher(page, true);
  const couleurs = await noms.evaluateAll((els) =>
    els.map((el) => `${el.textContent}|${getComputedStyle(el).color}`),
  );
  const parAuteur = new Map(couleurs.map((c) => c.split("|") as [string, string]));
  expect(new Set(parAuteur.values()).size, "des teintes différentes").toBeGreaterThan(1);
  expect([...parAuteur.values()]).not.toContain(texte);
  expect(await contrastesFaibles(page, "main .msg-meta")).toEqual([]);

  await page.reload();
  await expect(noms.first()).not.toHaveCSS("color", texte);

  await cocher(page, false);
  await expect(noms.first()).toHaveCSS("color", texte);
});
