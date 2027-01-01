// Texte grossi par le système (#953, #1003, RGAA 10.4) : textsize.ts fait suivre au texte le
// réglage du téléphone, jusqu'à 200 %. Le WebKit des essais n'a ni Dynamic Type ni
// -webkit-text-size-adjust : les deux premiers essais doublent chaque texte à la main, sauf ce
// que mobile.css garde à sa taille, puis rien ne doit déborder ni être rogné. Chromium, lui,
// grossit comme la WebView d'Android : les derniers essais passent par le vrai chemin, avec
// un pont d'Android simulé.
import type { Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

/** Ce que mobile.css garde à sa taille (`-webkit-text-size-adjust: 100%`). */
const GARDE =
  ".avatar, .m-team-avatar, .room-image, .readers, .fmt-toggle, .m-tabbar, .m-sheet-reactions, .emoji-cell, .emoji-groups, .emoji-tone";

/** Double la taille de chaque texte affiché, comme le ferait iOS à 200 %. */
async function doublerLeTexte(page: Page) {
  await page.evaluate((garde) => {
    document.documentElement.dataset.textScale = "large";
    const tailles = [...document.body.querySelectorAll<HTMLElement>("*")]
      .filter((el) => !el.closest(garde))
      .map((el) => [el, parseFloat(getComputedStyle(el).fontSize)] as const);
    for (const [el, taille] of tailles) el.style.setProperty("font-size", `${taille * 2}px`, "important");
  }, GARDE);
}

/** Les éléments de `selecteur` dont le texte dépasse de leur boîte, en hauteur, ou de l'écran, en largeur. */
async function debordements(page: Page, selecteur: string): Promise<string[]> {
  return page.evaluate((selecteur) => {
    const largeur = document.documentElement.clientWidth;
    return [...document.querySelectorAll<HTMLElement>(selecteur)].flatMap((el) => {
      const boite = el.getBoundingClientRect();
      const nom = (el.textContent ?? "").trim().slice(0, 30);
      if (boite.right > largeur + 1) return [`« ${nom} » sort de l'écran`];
      if (el.scrollHeight > el.clientHeight + 1) return [`« ${nom} » rogné en hauteur`];
      return [];
    });
  }, selecteur);
}

test("liste des canaux : le champ « Aller à » grandit avec son texte", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(page.getByRole("region", { name: "Canaux" })).toBeVisible();
  await doublerLeTexte(page);
  expect(await debordements(page, ".m-jump")).toEqual([]);
});

test("« Apparence » : les trois thèmes restent dans l'écran", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Apparence" }).tap();
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await expect(fenetre).toBeVisible();
  await doublerLeTexte(page);
  expect(await debordements(page, ".theme-option")).toEqual([]);
});

/** Le pont d'Android, simulé : l'échelle de police du téléphone, que l'essai peut changer. */
async function pontAndroid(page: Page, echelle: number) {
  await page.addInitScript((echelle) => {
    const w = window as unknown as { __echelle: number };
    w.__echelle = echelle;
    Object.assign(window, {
      AlpagaAndroid: {
        insets: () => JSON.stringify({ top: 0, right: 0, bottom: 0, left: 0, ime: false }),
        systemBars: () => undefined,
        fontScale: () => w.__echelle,
      },
    });
  }, echelle);
}

/** Comme MainActivity quand la police change dans les Réglages, Alpaga ouvert. */
const changerPolice = (page: Page, echelle: number) =>
  page.evaluate((echelle) => {
    (window as unknown as { __echelle: number }).__echelle = echelle;
    window.dispatchEvent(new Event("alpaga-police"));
  }, echelle);

/** Taille affichée, en pixels, du premier texte de `selecteur`. */
const taille = (page: Page, selecteur: string) =>
  page
    .locator(selecteur)
    .first()
    .evaluate((el) => parseFloat(getComputedStyle(el).fontSize));

test("Android : le texte suit la police du téléphone, aussi quand elle change (#1003)", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "la WebView d'Android, donc Chromium");
  await pontAndroid(page, 1);
  await ouvrirDemo(page, depart);
  const texte = await taille(page, ".m-jump");
  const onglet = await taille(page, ".m-tab-label");
  const initiales = await taille(page, ".m-team-avatar");

  await changerPolice(page, 2);
  await expect.poll(() => taille(page, ".m-jump")).toBeCloseTo(texte * 2);
  // Ce qui est dessiné dans une case fixe garde sa taille.
  expect(await taille(page, ".m-tab-label")).toBeCloseTo(onglet);
  expect(await taille(page, ".m-team-avatar")).toBeCloseTo(initiales);
  expect(await debordements(page, ".m-jump, .m-tab-label, .m-team-avatar")).toEqual([]);

  await changerPolice(page, 1);
  await expect.poll(() => taille(page, ".m-jump")).toBeCloseTo(texte);
});

test("Android : police déjà grande au lancement, « Apparence » tient dans l'écran (#1003)", async ({
  page,
  depart,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "la WebView d'Android, donc Chromium");
  await pontAndroid(page, 2);
  await ouvrirDemo(page, depart);
  await expect(page.locator("html")).toHaveAttribute("data-text-scale", "large");
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: "Apparence" }).tap();
  await expect(page.getByRole("dialog", { name: "Apparence" })).toBeVisible();
  expect(await debordements(page, ".theme-option")).toEqual([]);
});

/** Grand texte : la vraie échelle de police dans Chromium, le texte doublé à la main dans WebKit. */
async function ouvrirCanalAgrandi(page: Page, depart: string, browserName: string) {
  if (browserName === "chromium") await pontAndroid(page, 2);
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: /^migration-tchap(,|$)/ }).first().tap();
  await expect(page.locator(".m-channel .msg[data-id]").first()).toBeVisible();
  // L'écran glisse encore depuis la droite : tout y « sort de l'écran ».
  await immobile(page);
}
const agrandir = async (page: Page, browserName: string) => {
  if (browserName !== "chromium") await doublerLeTexte(page);
  await expect(page.locator("html")).toHaveAttribute("data-text-scale", "large");
};

test("feuilles : chaque ligne prend la hauteur de son texte (#1469)", async ({ page, depart, browserName }) => {
  const feuille = page.locator(".m-sheet");
  const verifier = async (nom: string) => {
    await expect(feuille.locator(".m-sheet-item").first(), nom).toBeVisible();
    await agrandir(page, browserName);
    expect(await debordements(page, ".m-sheet-item, .m-sheet-cancel, .m-sheet-value"), nom).toEqual([]);
  };
  await ouvrirCanalAgrandi(page, depart, browserName);
  await page.locator(".m-channel .msg[data-id]").last().getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  await verifier("actions d'un message");

  await ouvrirCanalAgrandi(page, depart, browserName);
  await page.locator(".m-head-room").tap();
  await verifier("options d'un canal");
  await feuille.getByRole("button", { name: /^Notifications/ }).tap();
  await expect(feuille.getByRole("button", { name: /^Notifications de ce téléphone/ })).toBeVisible();
  await verifier("notifications d'un canal");

  await ouvrirDemo(page, depart);
  await page.locator(".m-head-team").tap();
  await verifier("options de l'équipe");
});

test("« N réponses » sous un message se lit en entier (#1469)", async ({ page, depart, browserName }) => {
  await ouvrirCanalAgrandi(page, depart, browserName);
  await agrandir(page, browserName);
  await expect(page.locator(".thread-link").first()).toBeAttached();
  expect(await debordements(page, ".thread-link, .thread-count, .thread-last")).toEqual([]);
});

test("boutons : un texte long passe à la ligne au lieu de sortir de l'écran (#1552)", async ({ page, depart, browserName }) => {
  await page.setViewportSize({ width: 375, height: 667 });
  if (browserName === "chromium") await pontAndroid(page, 2);
  for (const [fenetre, bouton] of [
    ["Notifications", "Essayer une notification"],
    ["Mon compte", "Ajouter une photo"],
  ]) {
    await ouvrirDemo(page, depart);
    await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
    await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: fenetre, exact: true }).tap();
    const dialogue = page.getByRole("dialog", { name: fenetre });
    await expect(dialogue.getByRole("button", { name: bouton })).toBeVisible();
    await immobile(page);
    await agrandir(page, browserName);
    expect(await debordements(page, ".dialog .btn"), fenetre).toEqual([]);
  }
});

test("boutons à icône : 44 px au moins, aussi avec un texte agrandi (#1552)", async ({ page, depart, browserName }) => {
  await ouvrirCanalAgrandi(page, depart, browserName);
  await agrandir(page, browserName);
  const canal = page.locator(".m-channel");
  for (const bouton of [
    canal.getByRole("button", { name: "Envoyer", exact: true }),
    canal.locator(".link-card .btn-icon").first(),
  ]) {
    const taille = await bouton.evaluate((el) => [el.getBoundingClientRect().width, el.getBoundingClientRect().height]);
    expect(Math.min(...taille), (await bouton.getAttribute("aria-label")) ?? "").toBeGreaterThanOrEqual(44);
  }
});

test("vérification de la session : chaque bouton prend la hauteur de son texte (#1552)", async ({
  page,
  depart,
  browserName,
}) => {
  if (browserName === "chromium") await pontAndroid(page, 2);
  await page.setViewportSize({ width: 375, height: 667 });
  await page.goto(`${depart}${depart.includes("?") ? "&" : "?"}session-a-verifier`);
  await expect(page.getByRole("button", { name: "Saisir ma clé de récupération" })).toBeVisible();
  await agrandir(page, browserName);
  expect(await debordements(page, ".welcome-form .btn")).toEqual([]);
});

test("en-tête d'un fil : « Suivre » et « Ne plus suivre » ne recouvrent pas le titre (#1789)", async ({
  page,
  depart,
  browserName,
}) => {
  // 125 % : sous le seuil du « grand texte » (130 %), là où seule la place qui reste décide.
  const echelles = browserName === "chromium" ? [1, 1.25, 2] : [2];
  if (browserName === "chromium") await pontAndroid(page, 1);
  for (const largeur of [320, 412]) {
    await page.setViewportSize({ width: largeur, height: 740 });
    await ouvrirDemo(page, depart);
    await page.getByRole("region", { name: "Canaux" }).getByRole("button", { name: /^équipe-produit(,|$)/ }).tap();
    await page.getByRole("region", { name: "#équipe-produit" }).getByRole("button", { name: /^\d+ réponses?/ }).first().tap();
    const fil = page.getByRole("complementary", { name: "Fil de discussion" });
    await expect(fil.getByRole("button", { name: "Ne plus suivre ce fil" })).toBeVisible();
    await immobile(page);
    for (const echelle of echelles) {
      if (browserName === "chromium") {
        const avant = await taille(page, ".rhs-title");
        await changerPolice(page, echelle);
        if (echelle > 1) await expect.poll(() => taille(page, ".rhs-title")).toBeGreaterThan(avant);
      }
      if (echelle === 2) await agrandir(page, browserName);
      for (const nom of ["Ne plus suivre ce fil", "Suivre ce fil"]) {
        const bouton = fil.getByRole("button", { name: nom, exact: true });
        await expect(bouton).toBeVisible();
        const ou = `${nom}, ${largeur} px, ${echelle * 100} %`;
        // Le texte du titre lui-même : sa boîte, elle, peut être plus étroite que ses mots.
        const touche = await fil.locator(".rhs-head").evaluate((tete) => {
          const texte = document.createRange();
          texte.selectNodeContents(tete.querySelector(".rhs-title")!);
          const bouton = tete.querySelector(".m-rhs-action")!.getBoundingClientRect();
          return [...texte.getClientRects()].some(
            (mot) => mot.right > bouton.left && mot.left < bouton.right && mot.bottom > bouton.top && mot.top < bouton.bottom,
          );
        });
        expect(touche, ou).toBe(false);
        expect(await debordements(page, ".rhs-title, .m-rhs-action"), ou).toEqual([]);
        // Le nom du canal se lit en entier avec un grand texte.
        if (echelle === 2)
          expect(await fil.locator(".rhs-sub").evaluate((el) => el.scrollWidth > el.clientWidth), ou).toBe(false);
        await bouton.tap();
      }
      // « Suivre » touché en dernier : le fil est suivi de nouveau pour la taille suivante.
    }
    if (browserName === "chromium") await changerPolice(page, 1);
  }
});
