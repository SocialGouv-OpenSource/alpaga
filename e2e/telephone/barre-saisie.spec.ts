// Barre de la zone de saisie au téléphone (#369). Dans un écran de 320 px de large (grand
// affichage d'Android, iPhone en affichage agrandi), elle tient sans déborder (RGAA
// 10.11). Elle ne porte que « Aa », Emoji, Mention et « Envoyer ». « Aa » ouvre la mise en
// forme dans une seconde rangée, sous la barre, qui reste ouverte d'un message à l'autre.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

test.use({ viewport: { width: 320, height: 640 } });

async function ouvrirCanal(page: Page, nom: string) {
  await page.getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).tap();
  const canal = page.getByRole("region", { name: `#${nom}` });
  await expect(canal).toBeVisible();
  // La page glisse depuis la droite : on mesure une fois arrivée.
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((a) => a.effect?.getComputedTiming().endTime !== Infinity)
        .map((a) => a.finished),
    ),
  );
  return canal;
}

/** Largeur de la page, et boutons affichés de la zone de saisie qui sortent de l'écran. */
const debordements = (page: Page) =>
  page.evaluate(() => ({
    page: document.documentElement.scrollWidth,
    hors: [...document.querySelectorAll<HTMLElement>(".composer button")]
      .filter((b) => b.offsetParent && b.getBoundingClientRect().right > window.innerWidth + 0.5)
      .map((b) => b.getAttribute("aria-label")),
  }));

test("à 320 px, rien ne déborde, et « Envoyer » envoie", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirCanal(page, "général");
  expect(await debordements(page)).toEqual({ page: 320, hors: [] });
  const saisie = canal.getByRole("textbox", { name: "Message dans #général" });
  await saisie.fill("Essai de la barre à 320 px");
  const envoyer = canal.getByRole("button", { name: "Envoyer" });
  await expect(envoyer).toBeInViewport({ ratio: 1 });
  await envoyer.tap();
  await expect(canal.getByText("Essai de la barre à 320 px")).toBeVisible();
});

test("« Joindre » a sa place à 320 px", async ({ page, depart }) => {
  // « Joindre » ne vient au téléphone qu'avec l'envoi de fichiers (#257) : il est montré
  // ici comme il le sera, à côté d'Emoji et de Mention.
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "général");
  await page.addStyleTag({ content: "html.mobile .composer-bar .wide-only { display: inline-flex !important; }" });
  await expect(page.getByRole("button", { name: /^Joindre un fichier/ })).toBeVisible();
  expect(await debordements(page)).toEqual({ page: 320, hors: [] });
  await expect(page.getByRole("button", { name: "Envoyer" })).toBeInViewport({ ratio: 1 });
});

test("« Aa » ouvre la mise en forme sous la barre, la saisie gardant le focus ; elle reste ouverte d'un canal à l'autre", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  let canal = await ouvrirCanal(page, "général");
  const aa = canal.getByRole("button", { name: "Mise en forme" });
  const rangee = canal.getByRole("toolbar", { name: "Mise en forme" });
  await expect(aa).toHaveAttribute("aria-expanded", "false");
  await expect(rangee).toBeHidden();
  const saisie = canal.getByRole("textbox", { name: "Message dans #général" });
  await saisie.tap();
  await aa.tap();
  await expect(aa).toHaveAttribute("aria-expanded", "true");
  await expect(rangee).toBeVisible();
  // La saisie garde le focus : sur un vrai téléphone, le clavier reste ouvert.
  await expect(saisie).toBeFocused();
  // « Aa » dit ce qu'il ouvre ; la rangée vient sous la barre, et tient dans l'écran.
  expect(await aa.getAttribute("aria-controls")).toBe(await rangee.getAttribute("id"));
  const barre = await canal.getByRole("toolbar", { name: "Outils de saisie" }).boundingBox();
  const dessous = await rangee.boundingBox();
  expect(dessous?.y ?? 0).toBeGreaterThanOrEqual((barre?.y ?? 0) + (barre?.height ?? 0) - 1);
  expect(await debordements(page)).toEqual({ page: 320, hors: [] });
  // Un bouton de la rangée agit sur le texte.
  await rangee.getByRole("button", { name: "Gras" }).tap();
  await expect(saisie).toHaveValue(/\*\*/);
  // D'un canal à l'autre, la mise en forme reste ouverte, jusqu'à ce qu'on la ferme.
  await page.getByRole("button", { name: "Retour aux canaux" }).tap();
  canal = await ouvrirCanal(page, "annonces");
  const aaAilleurs = canal.getByRole("button", { name: "Mise en forme" });
  await expect(aaAilleurs).toHaveAttribute("aria-expanded", "true");
  await expect(canal.getByRole("toolbar", { name: "Mise en forme" })).toBeVisible();
  await aaAilleurs.tap();
  await expect(aaAilleurs).toHaveAttribute("aria-expanded", "false");
  await expect(canal.getByRole("toolbar", { name: "Mise en forme" })).toBeHidden();
});
