// Raccourcis de Mattermost (#740), un essai chacun, en mode démo. ⌘ sur Mac, Ctrl ailleurs ;
// pour Précédent et Suivant, ⌘[ et ⌘] sur Mac, Alt ← et Alt → ailleurs.
import type { Locator, Page } from "@playwright/test";
import { joindreImages } from "../images";
import { expect, ouvrirDemo, test } from "../outils";

const MAC = process.platform === "darwin";
const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const titre = (page: Page) => page.getByRole("heading", { level: 1 });
const derniereLigne = (page: Page) => page.getByRole("main").locator(".msg[data-id]").last();
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const fil = (page: Page) => page.getByRole("complementary", { name: "Fil de discussion" });

test("Maj ↑ dans la zone de saisie vide : répondre dans le fil du dernier message (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await saisie(page).focus();
  await page.keyboard.press("Shift+ArrowUp");
  const reponse = fil(page).getByRole("textbox", { name: "Répondre dans le fil" });
  await expect(reponse).toBeFocused();
  await page.keyboard.type("Réponse au dernier message.");
  await page.keyboard.press("Enter");
  await expect(fil(page)).toContainText("Réponse au dernier message.");
  // C'est bien le fil du dernier message du canal.
  await expect(derniereLigne(page).getByRole("button", { name: /^\d+ réponses?/ })).toBeVisible();
});

test("⌘[ et ⌘] : le canal ouvert avant, puis celui d'après (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const premier = (await titre(page).textContent()) ?? "";
  await canaux(page).getByRole("button", { name: "café", exact: true }).click();
  await expect(titre(page)).toHaveText(/café/);
  await page.keyboard.press(MAC ? "Meta+BracketLeft" : "Alt+ArrowLeft");
  await expect(titre(page)).toHaveText(premier);
  await page.keyboard.press(MAC ? "Meta+BracketRight" : "Alt+ArrowRight");
  await expect(titre(page)).toHaveText(/café/);
});

test("⌘. ferme le panneau de droite, puis le rouvre (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await derniereLigne(page).getByRole("button", { name: "Répondre dans le fil" }).focus();
  await page.keyboard.press("Enter");
  await expect(fil(page)).toBeVisible();
  await page.keyboard.press("ControlOrMeta+.");
  await expect(fil(page)).toBeHidden();
  await page.keyboard.press("ControlOrMeta+.");
  await expect(fil(page)).toBeVisible();
});

test("⌘⇧L revient à la zone de saisie (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: "café", exact: true }).focus();
  await expect(saisie(page)).not.toBeFocused();
  await page.keyboard.press("ControlOrMeta+Shift+KeyL");
  await expect(saisie(page)).toBeFocused();
});

test("« +:+1: » envoyé seul réagit au dernier message, sans l'envoyer (#740)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  // ouvrirDemo n'attend pas les messages : compter tout de suite donnait 0 quand WebKit ne les
  // avait pas encore affichés (#786). On note le dernier message une fois affiché.
  await expect(derniereLigne(page)).toBeVisible();
  const id = (await derniereLigne(page).getAttribute("data-id")) ?? "";
  expect(id).not.toBe("");
  await saisie(page).focus();
  await page.keyboard.type("+:+1:");
  await page.keyboard.press("Enter");
  const reagi = page.getByRole("main").locator(`.msg[data-id="${id}"]`);
  await expect(reagi.getByRole("button", { name: /^👍.*vous/ })).toBeVisible();
  await expect(saisie(page)).toHaveValue("");
  // Le focus reste dans la zone de saisie : rien d'autre ne dit que la réaction est partie (#1960).
  await expect(page.locator(".live-region")).toHaveText("Réaction 👍 ajoutée.");
  // Rien n'est parti : ce message est toujours le dernier, et aucun ne dit « +:+1: ».
  await expect(derniereLigne(page)).toHaveAttribute("data-id", id);
  await expect(page.getByRole("main").locator(".msg").filter({ hasText: "+:+1:" })).toHaveCount(0);
});

const equipe = (page: Page, nom: string) =>
  page.getByRole("navigation", { name: "Équipes" }).getByTitle(nom, { exact: true });

/** Une touche d'un clavier français, que Playwright ne sait pas presser ; rend vrai si l'app l'a prise. */
const toucheAzerty = (page: Page, touche: { code: string; key: string; altKey?: boolean }) =>
  saisie(page).evaluate((el, init) => {
    const mac = /Mac/.test(navigator.platform);
    const commande = init.altKey ? { ctrlKey: true } : { metaKey: mac, ctrlKey: !mac };
    return !el.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...commande, ...init }));
  }, touche);

test("⌘1 à ⌘9 ouvrent l'équipe de ce rang, sur un clavier français aussi (#2008)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const noms = await page
    .getByRole("navigation", { name: "Équipes" })
    .locator("[data-team]")
    .evaluateAll((boutons) => boutons.map((b) => b.getAttribute("title") ?? ""));
  expect(noms.length).toBeGreaterThan(2);
  const ouverte = (rang: number) => expect(equipe(page, noms[rang - 1])).toHaveAttribute("aria-pressed", "true");

  await page.keyboard.press("ControlOrMeta+Digit3");
  await ouverte(3);
  await page.keyboard.press("ControlOrMeta+Digit1");
  await ouverte(1);
  // Clavier français : sans Maj, la touche du 2 donne « é ».
  expect(await toucheAzerty(page, { code: "Digit2", key: "é" })).toBe(true);
  await ouverte(2);
  // AltGr + 3 y écrit « # », et ⌘ 0 reste à la taille du texte ; un rang sans équipe ne change rien.
  expect(await toucheAzerty(page, { code: "Digit3", key: "#", altKey: true })).toBe(false);
  expect(await toucheAzerty(page, { code: "Digit0", key: "à" })).toBe(false);
  // Sur un PC français, la touche du 6 écrit « - », et sur un clavier tchèque, celle du 1 « + » :
  // elles règlent la taille du texte, et rien d'autre.
  expect(await toucheAzerty(page, { code: "Digit6", key: "-" })).toBe(false);
  expect(await toucheAzerty(page, { code: "Digit1", key: "+" })).toBe(false);
  await ouverte(2);
  expect(await toucheAzerty(page, { code: "Digit6", key: "6" })).toBe(true);
  await page.keyboard.press("ControlOrMeta+Digit9");
  await ouverte(2);

  // Rien quand une fenêtre est ouverte.
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Digit3");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
  await ouverte(2);

  // Ni sur une image en grand.
  const canal = page.getByRole("main");
  await joindreImages(canal, ["bleu.png"]);
  await saisie(page).press("Enter");
  await canal.getByRole("button", { name: "Ouvrir bleu.png" }).click();
  await expect(page.getByRole("dialog", { name: "bleu.png" })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+Digit3");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
  await ouverte(2);
});

test("⌘U joint un fichier à la zone de saisie qui a le focus, sinon à celle du canal (#2008)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  let choix = 0;
  page.on("filechooser", () => choix++);
  const joindre = async () => {
    const ouvert = page.waitForEvent("filechooser");
    await page.keyboard.press("ControlOrMeta+u");
    await (await ouvert).setFiles("src-tauri/icons/32x32.png");
  };
  const joints = (zone: Locator) => zone.getByRole("list", { name: "Fichiers joints" }).getByRole("listitem");
  const canal = page.getByRole("main");

  // Un message qu'on modifie ne prend pas de fichier : rien, et surtout pas dans la zone du canal.
  await saisie(page).fill("Bonjour");
  await saisie(page).press("Enter");
  await expect(derniereLigne(page)).toContainText("Bonjour");
  await expect(saisie(page)).toHaveValue("");
  await saisie(page).press("ArrowUp");
  await expect(canal.getByRole("textbox", { name: "Modifier le message" })).toBeFocused();
  await page.keyboard.press("ControlOrMeta+u");
  await page.keyboard.press("Escape");
  // Le focus revient à la zone de saisie à l'image suivante : sans l'attendre, il quitterait le
  // bouton qui suit, et Entrée n'ouvrirait pas le fil.
  await expect(saisie(page)).toBeFocused();

  await derniereLigne(page).getByRole("button", { name: "Répondre dans le fil" }).focus();
  await page.keyboard.press("Enter");
  await fil(page).getByRole("textbox", { name: "Répondre dans le fil" }).focus();
  await joindre();
  await expect(joints(fil(page))).toHaveCount(1);
  await expect(joints(canal)).toHaveCount(0);

  // Le focus hors de toute zone de saisie : celle du canal.
  await canaux(page).getByRole("button", { name: "général", exact: true }).focus();
  await joindre();
  await expect(joints(canal)).toHaveCount(1);
  await expect(joints(fil(page))).toHaveCount(1);

  // Rien quand une fenêtre est ouverte.
  await page.keyboard.press("ControlOrMeta+k");
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("ControlOrMeta+u");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
  expect(choix).toBe(2);
});

test("⌘1 à ⌘9 et ⌘U se taisent devant « Vérifier cette session » (#2008)", async ({ page, depart }) => {
  let choix = 0;
  page.on("filechooser", () => choix++);
  await page.goto(`${depart}${depart.includes("?") ? "&" : "?"}session-a-verifier`);
  await page.getByRole("button", { name: "Plus tard" }).click();
  await page.getByRole("button", { name: "Saisir la clé de récupération" }).first().click();
  const fenetre = page.getByRole("dialog", { name: "Vérifier cette session" });
  await expect(fenetre).toBeVisible();
  const ouverte = page.locator('[data-team][aria-pressed="true"]');
  const avant = (await ouverte.getAttribute("title")) ?? "";
  for (const touche of ["Digit1", "Digit2", "Digit3", "u"]) {
    await page.keyboard.press(`ControlOrMeta+${touche}`);
    await expect(ouverte).toHaveAttribute("title", avant);
  }
  await expect(fenetre).toBeVisible();
  expect(choix).toBe(0);
});
