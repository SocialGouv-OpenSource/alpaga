// Coller un tableau ou un texte mis en forme dans la zone de saisie (#1775), en mode démo : il
// devient du Markdown, une annulation rend le texte brut, et le message envoyé s'affiche mis en
// forme. Ce que devient chaque HTML est dans `src/lib/richPaste.test.ts`.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const fichiers = (page: Page) => page.getByRole("main").locator(".composer-file");

/** Colle ce contenu, comme le ferait le système ; `image` : celle qu'un tableur joint à ses cellules. */
const coller = (page: Page, html: string, texte: string, image = false) =>
  saisie(page).evaluate(
    (zone, [html, texte, image]) => {
      const transfert = new DataTransfer();
      transfert.setData("text/html", html);
      transfert.setData("text/plain", texte);
      if (image) transfert.items.add(new File(["png"], "image.png", { type: "image/png" }));
      const collage = new ClipboardEvent("paste", { clipboardData: transfert, bubbles: true, cancelable: true });
      // Un événement fabriqué ne colle rien de lui-même : faux si la page s'en est chargée.
      return zone.dispatchEvent(collage);
    },
    [html, texte, image] as const,
  );

const TABLEAU = "<table><tr><td>Site</td><td>Postes</td></tr><tr><td>Lyon | Est</td><td></td></tr><tr><td>Lille<br>Nord</td><td>12</td></tr></table>";
const BRUT = "Site\tPostes\r\nLyon | Est\t\r\n\"Lille\nNord\"\t12";

test("un tableau de tableur s'envoie et s'affiche en tableau", async ({ page, depart, browserName }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).click();
  // WebKit ne crée pas d'événement de collage avec des fichiers.
  expect(await coller(page, TABLEAU, BRUT, browserName === "chromium")).toBe(false);
  await expect(saisie(page)).toHaveValue("| Site | Postes |\n| --- | --- |\n| Lyon \\| Est |  |\n| Lille Nord | 12 |\n\n");
  await expect(fichiers(page)).toHaveCount(0);
  await page.keyboard.press("Enter");
  const tableau = page.getByRole("main").locator(".msg[data-id]").last().getByRole("table");
  await expect(tableau.getByRole("columnheader")).toHaveText(["Site", "Postes"]);
  await expect(tableau.getByRole("cell")).toHaveText(["Lyon | Est", "", "Lille Nord", "12"]);
});

test("une annulation rend le texte brut, une seconde l'enlève", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  // Le début vient d'un bouton, pas de la frappe : sous le WebKit de Playwright, sur Mac, une
  // annulation défait tout ce qui a été tapé depuis l'ouverture.
  await page.getByRole("button", { name: "Liste à puces", exact: true }).click();
  await expect(saisie(page)).toHaveValue("- ");
  await expect(saisie(page)).toBeFocused();
  await coller(page, "<p>un <b>mot</b> et un <a href='https://exemple.fr/'>lien</a></p>", "un mot et un lien");
  await expect(saisie(page)).toHaveValue("- un **mot** et un [lien](https://exemple.fr/)");
  await page.keyboard.press("ControlOrMeta+z");
  await expect(saisie(page)).toHaveValue("- un mot et un lien");
  await page.keyboard.press("ControlOrMeta+z");
  await expect(saisie(page)).toHaveValue("- ");
});

test("« Coller sans mise en forme », ou sans rien à garder : le navigateur colle le texte brut", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).click();
  // La touche seule : le vrai presse-papiers de la machine n'est pas lu.
  await saisie(page).evaluate((zone) => {
    zone.addEventListener("keydown", (e) => e.preventDefault(), { once: true });
    zone.dispatchEvent(new KeyboardEvent("keydown", { key: "V", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
  });
  expect(await coller(page, "<b>mot</b>", "mot")).toBe(true);
  expect(await coller(page, "<p>mot</p>", "mot")).toBe(true);
  // Le raccourci ne vaut que pour le collage qui le suit.
  expect(await coller(page, "<b>mot</b>", "mot")).toBe(false);
  await expect(saisie(page)).toHaveValue("**mot**");
});

test("une adresse collée sur un texte sélectionné en fait un lien, qu'une annulation défait (#2005)", async ({ page, depart }) => {
  const adresse = "https://exemple.fr/note";
  await ouvrirDemo(page, depart);
  await saisie(page).click();
  // Un brouillon rendu au retour dans le canal : sous WebKit, sur Mac, une annulation enlèverait
  // aussi le texte tapé ou collé juste avant.
  await saisie(page).fill("Voir le **compte rendu**");
  const canaux = page.getByRole("navigation", { name: "Canaux" });
  await canaux.getByRole("button", { name: /^migration-tchap(,|$)/ }).first().click();
  await expect(saisie(page)).toHaveValue("");
  await canaux.getByRole("button", { name: /^général(,|$)/ }).first().click();
  await expect(saisie(page)).toHaveValue("Voir le **compte rendu**");
  await saisie(page).click();
  const choisir = (de: number, a: number) =>
    saisie(page).evaluate((zone, [de, a]) => (zone as HTMLTextAreaElement).setSelectionRange(de, a), [de, a] as const);
  await choisir(5, 24);
  // Un navigateur copie aussi l'adresse en HTML, sous le titre de la page.
  expect(await coller(page, `<a href="${adresse}">Titre de la page</a>`, adresse)).toBe(false);
  await expect(saisie(page)).toHaveValue(`Voir [le **compte rendu**](${adresse})`);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(saisie(page)).toHaveValue("Voir le **compte rendu**");

  // « Coller sans mise en forme », ou rien de sélectionné : le navigateur colle l'adresse.
  await choisir(5, 24);
  await saisie(page).evaluate((zone) => {
    zone.addEventListener("keydown", (e) => e.preventDefault(), { once: true });
    zone.dispatchEvent(new KeyboardEvent("keydown", { key: "V", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }));
  });
  expect(await coller(page, "", adresse)).toBe(true);
  await choisir(24, 24);
  expect(await coller(page, "", adresse)).toBe(true);

  await choisir(5, 24);
  expect(await coller(page, "", adresse)).toBe(false);
  await page.keyboard.press("Enter");
  const lien = page.getByRole("main").locator(".msg[data-id]").last().getByRole("link", { name: "le compte rendu" });
  await expect(lien).toHaveAttribute("href", adresse);
});

test("une adresse collée remplace une adresse, du code ou l'adresse d'un lien (#2005)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  for (const [texte, choix] of [
    ["https://ancien.exemple.fr", "https://ancien.exemple.fr"],
    ["lancer `ls -l` ici", "ls -l"],
    ["[texte](url)", "url"],
  ]) {
    await saisie(page).fill(texte);
    await saisie(page).evaluate((zone, choix) => {
      const el = zone as HTMLTextAreaElement;
      el.setSelectionRange(el.value.indexOf(choix), el.value.indexOf(choix) + choix.length);
    }, choix);
    expect(await coller(page, "", "https://exemple.fr/note"), texte).toBe(true);
  }
});
