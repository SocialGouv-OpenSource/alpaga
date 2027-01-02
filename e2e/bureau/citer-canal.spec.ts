// Citer un canal avec « # » (#1812), en mode démo : la liste des canaux, ceux de l'équipe ouverte
// d'abord, le choix au clavier, l'étiquette dans la zone de saisie et la pastille du message, qui
// ouvre le canal. « # Titre » reste un titre.
import type { Page } from "@playwright/test";
import { coupe, expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const canaux = (page: Page) => page.getByRole("listbox", { name: "Canaux à citer" });
const etiquettes = (page: Page) => page.locator(".composer .mention-mirror mark");
const dernier = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();

async function ouvrirEquipeProduit(page: Page) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
  await expect(page.getByRole("main", { name: "#équipe-produit" })).toBeVisible();
  await saisie(page).focus();
}

test("« # » et une lettre proposent les canaux ; le choix part en lien, et sa pastille ouvre le canal (#1812)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirEquipeProduit(page);
  await page.keyboard.type("Voir #gen");
  // Le canal de l'équipe ouverte, puis ceux des autres, avec leur équipe.
  await expect(canaux(page).getByRole("option")).toHaveText([
    /^général$/,
    /^atlas-général.*Projet Atlas$/,
    /^dev-général.*Communauté dev$/,
  ]);
  await expect(canaux(page).getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  const choisi = canaux(page).getByRole("option", { name: /atlas-général/ });
  await expect(choisi).toHaveAttribute("aria-selected", "true");
  // Le lecteur d'écran suit le choix depuis la zone de saisie.
  await expect(saisie(page)).toHaveAttribute("aria-activedescendant", (await choisi.getAttribute("id")) ?? "");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Enter");
  await expect(canaux(page)).toBeHidden();
  await expect(saisie(page)).toHaveValue("Voir #général ");
  await expect(etiquettes(page)).toHaveText(["#général"]);

  await page.keyboard.type("pour la suite");
  await page.keyboard.press("Enter");
  await expect(saisie(page)).toHaveValue("");
  await expect(dernier(page).locator(".md")).toHaveText("Voir #général pour la suite");
  await dernier(page).locator("a.pill.room").click();
  await expect(page.getByRole("main", { name: "#général" })).toBeVisible();
});

test("un canal privé le dit ; les conversations privées ne sont pas proposées (#1812)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("#incid");
  await expect(canaux(page).getByRole("option")).toHaveText([/^incidents-prod.*Canal privé\s: son nom sera lu ici$/]);
  await saisie(page).fill("");
  await page.keyboard.type("#mar");
  await expect(saisie(page)).toHaveValue("#mar");
  await expect(canaux(page)).toBeHidden();
});

test("à 320 px, l'avertissement d'un canal privé se lit en entier (#1986)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.setViewportSize({ width: 320, height: 640 });
  await page.keyboard.type("#incid");
  const option = canaux(page).getByRole("option");
  const avertissement = option.getByText(/^Canal privé\s: son nom sera lu ici$/);
  await expect(avertissement).toBeVisible();
  expect(await coupe(avertissement)).toBe(false);
  // Il tient dans sa ligne, sans passer sur la suivante.
  const [ligne, texte] = [(await option.boundingBox())!, (await avertissement.boundingBox())!];
  expect(texte.y + texte.height).toBeLessThanOrEqual(ligne.y + ligne.height);
});

test("à 320 px, deux canaux privés du même nom : l'avertissement et ce qui les distingue se lisent (#1910, #1986)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Nouveau canal", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Nouveau canal" });
  await fenetre.getByRole("textbox", { name: "Nom", exact: true }).fill("incidents-prod");
  await fenetre.getByRole("radio", { name: /^Sur invitation/ }).check();
  await fenetre.getByRole("button", { name: "Créer le canal" }).click();
  await expect(fenetre).toBeHidden();
  await ouvrirEquipeProduit(page);
  await page.setViewportSize({ width: 320, height: 640 });
  await page.keyboard.type("#incid");
  const faits = canaux(page).getByRole("option").locator(".mention-id");
  await expect(faits).toHaveCount(2);
  // Le nombre de membres suit l'avertissement : visible, tout ce qui précède l'est aussi.
  const visibles = await faits.evaluateAll((els) =>
    els.map((el) => {
      const noeuds = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      for (let n = noeuds.nextNode(); n; n = noeuds.nextNode()) {
        const fin = /membres?/.exec(n.textContent ?? "");
        if (!fin) continue;
        const portee = document.createRange();
        portee.setStart(n, fin.index);
        portee.setEnd(n, fin.index + fin[0].length);
        return portee.getBoundingClientRect().bottom <= el.getBoundingClientRect().bottom + 1;
      }
      return null;
    }),
  );
  expect(visibles).toEqual([true, true]);
});

test("« # Titre » se tape comme avant ; Échap ferme la liste et garde le texte (#1812)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("# Général");
  await expect(canaux(page)).toBeHidden();
  await page.keyboard.press("Enter");
  await expect(dernier(page).getByRole("heading", { name: "Général" })).toBeVisible();

  await page.keyboard.type("#gen");
  await expect(canaux(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(canaux(page)).toBeHidden();
  await expect(saisie(page)).toHaveValue("#gen");
  await page.keyboard.press("Enter");
  await expect(dernier(page).locator(".md")).toHaveText("#gen");
  await expect(dernier(page).locator("a.pill")).toHaveCount(0);
});

test("deux canaux du même nom se distinguent dans la liste, et chacun garde son lien (#1910)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  // Un second « général », dans la même équipe.
  await page.getByRole("button", { name: "Nouveau canal", exact: true }).click();
  const fenetre = page.getByRole("dialog", { name: "Nouveau canal" });
  await fenetre.getByRole("textbox", { name: "Nom", exact: true }).fill("général");
  await fenetre.getByRole("button", { name: "Créer le canal" }).click();
  await expect(fenetre).toBeHidden();
  await ouvrirEquipeProduit(page);

  const general = canaux(page).getByRole("option", { name: /^général/ });
  await page.keyboard.type("#general");
  await expect(general).toHaveCount(2);
  const nouveau = general.filter({ hasText: /^général1 membre$/ });
  await expect(nouveau).toHaveCount(1);
  await nouveau.click();
  await expect(saisie(page)).toHaveValue("#général ");
  await page.keyboard.type("et #general");
  await general.filter({ hasNotText: /^général1 membre$/ }).click();
  await expect(saisie(page)).toHaveValue("#général et #général (2) ");
  await expect(etiquettes(page)).toHaveText(["#général", "#général (2)"]);

  await page.keyboard.press("Enter");
  // Une pastille dit le nom du canal, sans le numéro. Le canal créé en démo n'a pas d'identifiant
  // Matrix : son lien n'en est pas une.
  const liens = dernier(page).locator(".md a");
  await expect(liens).toHaveCount(2);
  const adresses = await liens.evaluateAll((as) => as.map((a) => a.getAttribute("href")));
  expect(new Set(adresses).size).toBe(2);
});
