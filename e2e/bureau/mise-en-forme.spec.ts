// Barre de mise en forme de la zone de saisie (#988), en mode démo : chaque bouton pose son
// Markdown autour de la sélection ou devant les lignes choisies, un second clic le retire, et
// le message envoyé s'affiche mis en forme. Aucun essai de navigateur ne jouait ces boutons au
// bureau ; au téléphone, `telephone/barre-saisie.spec.ts` ouvre la même rangée par « Aa ».
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const barre = (page: Page) => page.getByRole("toolbar", { name: "Mise en forme" });
const dernierMessage = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last().locator(".md");

const canal = (page: Page, nom: string) =>
  page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).first();

/** Le texte de la zone de saisie et sa sélection : [texte, début, fin]. */
const etat = (page: Page) =>
  saisie(page).evaluate((el) => {
    const zone = el as HTMLTextAreaElement;
    return [zone.value, zone.selectionStart, zone.selectionEnd];
  });

/**
 * Clique un bouton de la barre, puis attend l'image suivante : c'est là que la zone de saisie
 * repose le curseur (`replace`, dans Composer.tsx). Une frappe partie avant irait à la fin du
 * texte, et non entre les marques.
 */
async function appuyer(page: Page, bouton: string) {
  await barre(page).getByRole("button", { name: bouton, exact: true }).click();
  await page.evaluate(() => new Promise<void>((suite) => requestAnimationFrame(() => suite())));
}

/** Remplace le texte de la zone de saisie, tapé au clavier, et le sélectionne en entier. */
async function ecrireEtChoisir(page: Page, lignes: string[]) {
  await saisie(page).fill("");
  await saisie(page).focus();
  for (const [i, ligne] of lignes.entries()) {
    if (i > 0) await page.keyboard.press("Shift+Enter");
    await page.keyboard.type(ligne);
  }
  await page.keyboard.press("ControlOrMeta+a");
  await expect.poll(() => etat(page)).toEqual([lignes.join("\n"), 0, lignes.join("\n").length]);
}

test("gras, italique, barré et code entourent la sélection ; un second clic les retire (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  // Les neuf boutons de mise en forme, dans l'ordre, avant le trombone.
  const boutons = await barre(page)
    .getByRole("button")
    .evaluateAll((tous) => tous.slice(0, 10).map((bouton) => bouton.getAttribute("aria-label")));
  expect(boutons).toEqual([
    "Gras",
    "Italique",
    "Barré",
    "Titre",
    "Lien",
    "Code",
    "Citation",
    "Liste à puces",
    "Liste numérotée",
    "Joindre un fichier",
  ]);
  for (const [bouton, marque] of [
    ["Gras", "**"],
    ["Italique", "*"],
    ["Barré", "~~"],
    ["Code", "`"],
  ]) {
    await ecrireEtChoisir(page, ["compte rendu"]);
    await appuyer(page, bouton);
    // La sélection reste sur le texte, entre les marques, et le focus revient à la saisie.
    await expect.poll(() => etat(page), bouton).toEqual([`${marque}compte rendu${marque}`, marque.length, marque.length + 12]);
    await expect(saisie(page)).toBeFocused();
    await appuyer(page, bouton);
    await expect.poll(() => etat(page), `${bouton}, second clic`).toEqual(["compte rendu", 0, 12]);
  }

  // Sans sélection : les marques seules, le curseur entre elles, et la frappe y va.
  await saisie(page).fill("");
  await appuyer(page, "Gras");
  await expect.poll(() => etat(page)).toEqual(["****", 2, 2]);
  await page.keyboard.type("urgent");
  await expect(saisie(page)).toHaveValue("**urgent**");

  // Les raccourcis de Mattermost font comme les boutons.
  await ecrireEtChoisir(page, ["à relire"]);
  await page.keyboard.press("ControlOrMeta+b");
  await expect(saisie(page)).toHaveValue("**à relire**");
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("ControlOrMeta+i");
  await expect(saisie(page)).toHaveValue("***à relire***");
});

test("titre, citation et listes se posent devant chaque ligne choisie ; le code de plusieurs lignes devient un bloc (#988)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  for (const [bouton, attendu] of [
    ["Liste à puces", "- pommes\n- poires"],
    ["Liste numérotée", "1. pommes\n2. poires"],
    ["Citation", "> pommes\n> poires"],
    ["Titre", "### pommes\n### poires"],
  ]) {
    await ecrireEtChoisir(page, ["pommes", "poires"]);
    await appuyer(page, bouton);
    await expect(saisie(page), bouton).toHaveValue(attendu);
    await expect(saisie(page)).toBeFocused();
    // Les lignes restent choisies : le même bouton retire ce qu'il a posé.
    await appuyer(page, bouton);
    await expect(saisie(page), `${bouton}, second clic`).toHaveValue("pommes\npoires");
  }

  await ecrireEtChoisir(page, ["let a = 1;", "let b = 2;"]);
  await appuyer(page, "Code");
  await expect(saisie(page)).toHaveValue("```\nlet a = 1;\nlet b = 2;\n```");
});

test("lien : le texte choisi devient l'intitulé, et l'adresse se tape à sa place (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ecrireEtChoisir(page, ["Guide d'Alpaga"]);
  await appuyer(page, "Lien");
  // « url » est sélectionné : la frappe le remplace.
  await expect.poll(() => etat(page)).toEqual(["[Guide d'Alpaga](url)", 17, 20]);
  await page.keyboard.type("https://exemple.fr/guide");
  await expect(saisie(page)).toHaveValue("[Guide d'Alpaga](https://exemple.fr/guide)");

  // Une adresse choisie : elle devient la cible, et l'intitulé reste à écrire.
  await ecrireEtChoisir(page, ["https://exemple.fr/guide"]);
  await appuyer(page, "Lien");
  await expect.poll(() => etat(page)).toEqual(["[](https://exemple.fr/guide)", 1, 1]);
  await page.keyboard.type("Guide");
  await expect(saisie(page)).toHaveValue("[Guide](https://exemple.fr/guide)");
  await saisie(page).press("Enter");
  const lien = dernierMessage(page).getByRole("link", { name: "Guide" });
  await expect(lien).toHaveAttribute("href", "https://exemple.fr/guide");
});

test("le message envoyé s'affiche mis en forme, sans ses marques (#988)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  // Chaque morceau est posé par son bouton, comme une personne le ferait.
  await ecrireEtChoisir(page, ["important"]);
  await appuyer(page, "Gras");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page).locator("strong")).toHaveText("important");
  await expect(dernierMessage(page)).toHaveText("important");

  await ecrireEtChoisir(page, ["à confirmer"]);
  await appuyer(page, "Italique");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page).locator("em")).toHaveText("à confirmer");

  await ecrireEtChoisir(page, ["annulé"]);
  await appuyer(page, "Barré");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page).locator("del")).toHaveText("annulé");

  await ecrireEtChoisir(page, ["npm run verifier"]);
  await appuyer(page, "Code");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page).locator("code")).toHaveText("npm run verifier");

  await ecrireEtChoisir(page, ["pommes", "poires"]);
  await appuyer(page, "Liste à puces");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page).locator("ul > li")).toHaveText(["pommes", "poires"]);

  await ecrireEtChoisir(page, ["d'abord", "ensuite"]);
  await appuyer(page, "Liste numérotée");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page).locator("ol > li")).toHaveText(["d'abord", "ensuite"]);

  await ecrireEtChoisir(page, ["Comme convenu hier"]);
  await appuyer(page, "Citation");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page).locator("blockquote")).toHaveText("Comme convenu hier");

  await ecrireEtChoisir(page, ["Ordre du jour"]);
  await appuyer(page, "Titre");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page).getByRole("heading")).toHaveText("Ordre du jour");
  // Aucune marque ne reste à l'écran.
  await expect(dernierMessage(page)).not.toContainText("#");
});

test("des lignes citées tapées « > < » restent dans un message qui n'est pas une réponse (#1021)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  // Le début d'une citation de repli (« > <@auteur> … ») n'est ôté que d'une réponse.
  await ecrireEtChoisir(page, ["> <https://exemple.gouv.fr/demarche> : la procédure", "", "À appliquer dès lundi"]);
  await saisie(page).press("End");
  await saisie(page).press("Enter");
  await expect(dernierMessage(page)).toContainText("À appliquer dès lundi");
  await expect(dernierMessage(page).locator("blockquote")).toHaveText("https://exemple.gouv.fr/demarche : la procédure");
});

for (const avecModificateur of [false, true]) {
  const touche = avecModificateur ? "Enter" : "Shift+Enter";
  test(`${touche} dans une liste ou une citation écrit la suite, et un élément vide en sort (#2007)`, async ({ page, depart }) => {
    if (avecModificateur) await page.addInitScript(() => localStorage.setItem("alpaga.sendWithModifier", "true"));
    await ouvrirDemo(page, depart);
    for (const [bouton, attendu] of [
      ["Liste à puces", "- un\n- deux\n\nsuite"],
      ["Liste numérotée", "1. un\n2. deux\n\nsuite"],
      ["Citation", "> un\n> deux\n\nsuite"],
    ]) {
      await saisie(page).fill("");
      await appuyer(page, bouton);
      await page.keyboard.type("un");
      await page.keyboard.press(touche);
      await page.keyboard.type("deux");
      await page.keyboard.press(touche);
      await page.keyboard.press(touche);
      await page.keyboard.type("suite");
      await expect(saisie(page), bouton).toHaveValue(attendu);
    }

    // Une seule annulation défait la ligne et sa puce, ou rend l'élément effacé. Le texte vient
    // d'un brouillon : sous WebKit, sur Mac, une annulation enlèverait aussi ce qui vient d'être écrit.
    for (const [brouillon, suite] of [
      ["- un", "- un\n- "],
      ["- un\n- ", "- un\n\n"],
      ["- ", ""],
    ]) {
      await saisie(page).fill(brouillon);
      await canal(page, "migration-tchap").click();
      await expect(saisie(page)).toHaveAccessibleName(/migration-tchap/);
      await canal(page, "général").click();
      await expect(saisie(page)).toHaveValue(brouillon);
      await saisie(page).focus();
      await saisie(page).evaluate((zone, fin) => (zone as HTMLTextAreaElement).setSelectionRange(fin, fin), brouillon.length);
      await page.keyboard.press(touche);
      await expect(saisie(page)).toHaveValue(suite);
      await page.keyboard.press("ControlOrMeta+z");
      await expect(saisie(page), "après l'annulation").toHaveValue(brouillon);
    }

    // Un raccourci au bout de l'élément devient son emoji, comme devant tout blanc.
    await saisie(page).fill("- merci");
    await page.keyboard.type(" :)");
    await page.keyboard.press(touche);
    await expect(saisie(page)).toHaveValue("- merci 🙂\n- ");

    // Un bloc de code garde son retour à la ligne ordinaire.
    await saisie(page).fill("```\n- un");
    await page.keyboard.press(touche);
    await expect(saisie(page)).toHaveValue("```\n- un\n");
  });
}

test("la ligne ajoutée au bas d'une longue liste se voit tout de suite (#2007)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const lignes = Array.from({ length: 30 }, (_, i) => `- ligne ${i + 1}`);
  /** Le bas de la ligne du curseur, sous le haut visible de la zone ; et la hauteur visible. */
  const place = (rang: number) =>
    saisie(page).evaluate((el, rang) => {
      const style = getComputedStyle(el);
      const bas = parseFloat(style.paddingTop) + rang * parseFloat(style.lineHeight);
      return { bas: bas - el.scrollTop, visible: el.clientHeight, defile: el.scrollTop };
    }, rang);
  // Au bout, puis au milieu, quand le curseur est sur la dernière ligne visible.
  for (const rang of [30, 20]) {
    await saisie(page).fill(lignes.join("\n"));
    const fin = lignes.slice(0, rang).join("\n").length;
    await saisie(page).evaluate((el, [fin, rang]) => {
      const zone = el as HTMLTextAreaElement;
      const style = getComputedStyle(zone);
      zone.setSelectionRange(fin, fin);
      zone.scrollTop = parseFloat(style.paddingTop) + rang * parseFloat(style.lineHeight) - zone.clientHeight + 2;
    }, [fin, rang] as const);
    await page.keyboard.press("Shift+Enter");
    await expect(saisie(page)).toHaveValue([...lignes.slice(0, rang), "- ", ...lignes.slice(rang)].join("\n"));
    const { bas, visible } = await place(rang + 1);
    expect(bas, `ligne ajoutée après la ${rang}e`).toBeLessThanOrEqual(visible + 1);
  }
  // Déjà visible : la zone ne bouge pas.
  await saisie(page).fill(lignes.join("\n"));
  await saisie(page).evaluate((el, fin) => {
    const zone = el as HTMLTextAreaElement;
    zone.setSelectionRange(fin, fin);
    zone.scrollTop = 100;
  }, lignes.slice(0, 8).join("\n").length);
  await page.keyboard.press("Shift+Enter");
  await expect(saisie(page)).toHaveValue(/\n- ligne 8\n- \n- ligne 9\n/);
  expect((await place(9)).defile).toBe(100);
});

test("une liste de suggestions ouverte garde Maj + Entrée (#2007)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.type("- @kar");
  await expect(page.getByRole("listbox", { name: "Personnes à mentionner" })).toBeVisible();
  await page.keyboard.press("Shift+Enter");
  await expect(saisie(page)).toHaveValue("- @kar\n");
});
