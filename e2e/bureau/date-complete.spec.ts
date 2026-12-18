// Date complète au survol de l'heure d'un message (#506) : l'infobulle du système
// (`title`) donne le jour de la semaine, le jour, le mois, l'année et l'heure. Le
// texte reste l'heure seule, et `datetime` porte la date pour les machines.
import type { Locator } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const JOURS = "lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche";
const MOIS = "janvier|février|mars|avril|mai|juin|juillet|août|septembre|octobre|novembre|décembre";
const COMPLETE = new RegExp(`^(${JOURS}) \\d{1,2} (${MOIS}) \\d{4} à \\d{2}:\\d{2}$`);

interface Heure {
  texte: string;
  infobulle: string | null;
  date: string | null;
}

const heures = (elements: Locator) =>
  elements.evaluateAll((list): Heure[] =>
    list.map((time) => ({
      texte: time.textContent ?? "",
      infobulle: time.getAttribute("title"),
      date: time.getAttribute("datetime"),
    })),
  );

/** L'infobulle est une date complète, celle de `datetime`, et finit par l'heure affichée. */
function attendreDateComplete({ texte, infobulle, date }: Heure) {
  expect(infobulle, texte).toMatch(COMPLETE);
  expect(infobulle, texte).toContain(` à ${texte.slice(-5)}`);
  expect(date, texte).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$/);
  const jour = new Intl.DateTimeFormat("fr-FR", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
  expect(infobulle, texte).toContain(jour.format(new Date(date ?? "")));
}

test("l'heure d'un message donne sa date complète en infobulle, dans le canal et dans un fil", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = page.getByRole("main");
  await expect(canal.locator(".msg time").first()).toBeAttached();
  const duCanal = await heures(canal.locator(".msg time"));
  expect(duCanal.length).toBeGreaterThan(1);
  duCanal.forEach(attendreDateComplete);

  // Message regroupé avec le précédent (deux envois de suite) : son heure, dans la marge,
  // se montre au survol.
  for (const texte of ["Premier envoi", "Second envoi"]) {
    await page.keyboard.type(texte);
    await page.keyboard.press("Enter");
  }
  const regroupe = canal.locator(".msg.grouped", { hasText: "Second envoi" });
  await regroupe.hover();
  await expect(regroupe.locator(".msg-gutter time")).toBeVisible();
  await expect(regroupe.locator(".msg-gutter time")).toHaveAttribute("title", COMPLETE);

  // Le nom lu par un lecteur d'écran garde l'heure seule, sans l'infobulle.
  const premier = canal.locator(".msg .msg-meta time").first();
  await expect(premier).toHaveText(/^\d{2}:\d{2}$/);

  // Dans un fil, à droite.
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
  await canal.getByRole("button", { name: /^\d+ réponses?/ }).first().click();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await expect(fil.locator(".msg time").first()).toBeAttached();
  (await heures(fil.locator(".msg time"))).forEach(attendreDateComplete);
});

test("dans les résultats du panneau de droite, la date abrégée a aussi sa date complète", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Mentions/ }).click();
  const mentions = page.getByRole("complementary", { name: "Mentions" });
  await expect(mentions.locator(".result time").first()).toBeVisible();
  const resultats = await heures(mentions.locator(".result time"));
  expect(resultats.length).toBeGreaterThan(1);
  resultats.forEach(attendreDateComplete);
});
