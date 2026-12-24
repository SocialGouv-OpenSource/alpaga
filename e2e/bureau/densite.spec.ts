// Densité des messages (#793), comme « Compact » dans Mattermost : dans « Apparence », une
// ligne par message, l'heure au début à la place de l'avatar. Le choix reste après un
// rechargement, et un lecteur d'écran entend toujours l'auteur, l'heure et le texte.
import type { Locator, Page } from "@playwright/test";
import { contrastesFaibles, expect, ouvrirDemo, test } from "../outils";

const premier = (page: Page) => page.getByRole("main").locator(".msg:not(.grouped)[data-id]").first();

async function choisir(page: Page, densite: "Standard" | "Compact") {
  await page.getByRole("button", { name: "Mon compte", exact: true }).click();
  await page.getByRole("menuitem", { name: "Apparence", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  const groupe = fenetre.getByRole("group", { name: "Densité des messages" });
  await groupe.getByRole("radio", { name: new RegExp(`^${densite}`) }).check();
  await page.keyboard.press("Escape");
  await expect(fenetre).toHaveCount(0);
}

test("compact : l'heure à la place de l'avatar, un message plus bas ; gardé au rechargement", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const message = premier(page);
  await expect(message.locator(".person-avatar")).toHaveCount(1);
  const standard = (await message.boundingBox())!.height;

  await choisir(page, "Compact");
  await expect(message).toHaveClass(/\bcompact\b/);
  await expect(message.locator(".person-avatar")).toHaveCount(0);
  const heure = message.locator(".msg-gutter time");
  await expect(heure).toBeVisible();
  // L'heure, avant le nom, sur la même ligne que lui et que le texte.
  const h = (await heure.boundingBox())!;
  const nom = (await message.locator(".msg-name").boundingBox())!;
  expect(h.x + h.width).toBeLessThan(nom.x);
  expect(Math.abs(h.y + h.height / 2 - (nom.y + nom.height / 2))).toBeLessThan(4);
  expect((await message.boundingBox())!.height).toBeLessThan(standard * 0.7);
  // Le lecteur d'écran : l'auteur, l'heure, puis le texte.
  const nomAccessible = await message.evaluate((el) =>
    (el.getAttribute("aria-labelledby") ?? "")
      .split(" ")
      .map((id) => document.getElementById(id)?.textContent?.trim())
      .join(" | "),
  );
  expect(nomAccessible).toMatch(/^[^|]+ \| \d{2}:\d{2} \| .+/);
  expect(await contrastesFaibles(page, "main .msg.compact .msg-gutter")).toEqual([]);

  await page.reload();
  await expect(premier(page)).toHaveClass(/\bcompact\b/);
  await choisir(page, "Standard");
  await expect(premier(page)).not.toHaveClass(/\bcompact\b/);
  await expect(premier(page).locator(".person-avatar")).toHaveCount(1);
});

/** Envoie `texte` dans le canal ouvert, et rend son message. */
async function envoyer(page: Page, texte: string, repere: string) {
  const zone = page.getByRole("main");
  await zone.getByRole("textbox", { name: /^Message dans / }).fill(texte);
  await zone.getByRole("button", { name: "Envoyer", exact: true }).click();
  const envoye = zone.locator(".msg[data-id]").filter({ hasText: repere }).last();
  await expect(envoye).toBeVisible();
  return envoye;
}

/** Le bloc (barre, fond ou puces) commence sous le nom de l'auteur, sans le toucher. */
async function sousLeNom(message: Locator, bloc: string) {
  const nom = (await message.locator(".msg-name").boundingBox())!;
  const cadre = (await message.locator(bloc).first().boundingBox())!;
  expect(cadre.y, `${bloc} sous le nom`).toBeGreaterThanOrEqual(nom.y + nom.height - 2);
}

// 200 % : la page zoomée n'a plus que la moitié de sa largeur et de sa hauteur.
for (const { titre, fenetre } of [
  { titre: "taille normale", fenetre: { width: 1280, height: 800 } },
  { titre: "texte à 200 %", fenetre: { width: 640, height: 450 } },
])
  test.describe(titre, () => {
    test.use({ viewport: fenetre });

    test("compact : la citation d’une réponse commence sous le nom ; regroupée, à côté de l’heure (#1094)", async ({ page, depart }) => {
      await page.addInitScript(() => {
        localStorage.setItem("alpaga.densiteCompacte", "true");
        localStorage.setItem("alpaga.nomsEnCouleur", "true");
      });
      await ouvrirDemo(page, depart);

      // Réponse qui cite : la barre commence sous le nom, et la réponse sous la citation.
      const cite = page.getByRole("main").locator(".msg[data-id]").last();
      await cite.hover();
      await cite.getByRole("button", { name: "Répondre en citant" }).click();
      const reponse = await envoyer(page, "Je prépare la réponse.", "Je prépare la réponse.");
      await sousLeNom(reponse, ".msg-reply");

      // Regroupé avec le précédent, sans nom : la citation reste à droite de l'heure.
      await cite.hover();
      await cite.getByRole("button", { name: "Répondre en citant" }).click();
      const suite = await envoyer(page, "Et la suite demain.", "Et la suite demain.");
      await expect(suite).toHaveClass(/\bgrouped\b/);
      await expect(suite.locator(".msg-name")).toHaveCount(0);
      const marge = (await suite.locator(".msg-gutter").boundingBox())!;
      const barre = (await suite.locator(".msg-reply").boundingBox())!;
      expect(barre.x).toBeGreaterThanOrEqual(marge.x + marge.width);
    });

    for (const { quoi, texte, repere, bloc } of [
      { quoi: "citation écrite", texte: "> Une phrase citée\n\nMa réponse", repere: "Une phrase citée", bloc: ".md blockquote" },
      { quoi: "bloc de code", texte: "```\nnpm run verifier\n```", repere: "npm run verifier", bloc: ".md-code" },
      { quoi: "liste à puces", texte: "- premier point\n- second point", repere: "premier point", bloc: ".md ul" },
    ])
      test(`compact : ${quoi} en tête de message, le nom reste lisible (#1094)`, async ({ page, depart }) => {
        await page.addInitScript(() => localStorage.setItem("alpaga.densiteCompacte", "true"));
        await ouvrirDemo(page, depart);
        await sousLeNom(await envoyer(page, texte, repere), bloc);
      });
  });
