// Accessibilité du téléphone (#137) : ce que VoiceOver (iPhone, WebKit) et
// TalkBack (Android, Chromium) trouvent dans l'arbre accessible, les feuilles et
// le focus. Un lecteur d'écran lit dans l'ordre de cet arbre, en balayant.

import type { Page } from "@playwright/test";
import {
  appuiLong,
  ciblesPetites,
  contrastesFaibles,
  enAttente,
  expect,
  focusDans,
  listeEmoji,
  listesMalFormees,
  ouvrirDemo,
  quiALeFocus,
  sansNom,
  test,
} from "../outils";

const onglets = (page: Page) => page.getByRole("navigation", { name: "Sections" });

/** Ouvre le canal #général depuis la liste. */
async function ouvrirGeneral(page: Page) {
  await page.getByRole("button", { name: "général", exact: true }).tap();
  const canal = page.getByRole("region", { name: "#général" });
  await expect(canal).toBeVisible();
  return canal;
}

test("onglets : nommés avec ce qu'ils signalent, l'onglet courant indiqué", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const barre = onglets(page);
  for (const nom of [/^Canaux/, /^Fils/, /^Mentions/, /^Rechercher$/, /^Compte/]) {
    await expect(barre.getByRole("button", { name: nom })).toBeVisible();
  }
  // Les pastilles sont dites en mots : « Mentions, 4 non lues ».
  await expect(barre.getByRole("button", { name: /^Mentions, \d+ non lues?$/ })).toBeVisible();
  await expect(barre.getByRole("button", { name: /^Canaux/ })).toHaveAttribute("aria-current", "page");
  await barre.getByRole("button", { name: /^Compte/ }).tap();
  await expect(barre.getByRole("button", { name: /^Compte/ })).toHaveAttribute("aria-current", "page");
  await expect(barre.getByRole("button", { name: /^Canaux/ })).not.toHaveAttribute("aria-current", /.*/);
});

test("liste des canaux : rangées et équipes nommées avec leur état", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(page.getByRole("button", { name: /^équipe-produit, sur invitation, \d+ mentions?$/ })).toBeVisible();
  await expect(page.getByRole("button", { name: /^prestataires, sur invitation, externes autorisés$/ })).toBeVisible();
  await expect(page.getByRole("button", { name: "annonces, 1 non lu", exact: true })).toBeVisible();
  // Les équipes, cachées par défaut (#269) : le tiroir s'ouvre par le bouton de l'en-tête.
  await page.getByRole("button", { name: /^Équipes/ }).tap();
  await expect(
    page.getByRole("dialog", { name: "Équipes" }).getByRole("button", { name: /^Direction du numérique, \d+ mentions?$/ }),
  ).toHaveAttribute("aria-pressed", "true");
});

test("aucun contrôle, image ni fenêtre sans nom, dans chaque onglet et dans un canal", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  expect(await sansNom(page), "Canaux").toEqual([]);
  for (const onglet of [/^Fils/, /^Mentions/, /^Rechercher$/, /^Compte/]) {
    await onglets(page).getByRole("button", { name: onglet }).tap();
    expect(await sansNom(page), String(onglet)).toEqual([]);
  }
  await onglets(page).getByRole("button", { name: /^Canaux/ }).tap();
  const canal = await ouvrirGeneral(page);
  expect(await sansNom(canal), "canal").toEqual([]);
});

test("« Aller à… » : la liste des résultats porte un nom, rien sans nom dans la feuille (#1472)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("button", { name: "Aller à un canal ou une personne" }).tap();
  const feuille = page.getByRole("dialog", { name: "Aller à un canal, une personne ou une équipe" });
  await expect(feuille).toBeVisible();
  await expect(feuille.getByRole("listbox", { name: "Résultats" })).toBeVisible();
  expect(await sansNom(feuille), "Aller à…").toEqual([]);
});

test("recherche : le nombre de résultats est annoncé, et suit les résultats (#174)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await onglets(page).getByRole("button", { name: /^Rechercher$/ }).tap();
  const panneau = page.getByRole("complementary", { name: "Recherche" });
  const annonce = panneau.getByRole("status");
  await expect(annonce).toHaveText("Tapez au moins deux caractères");
  await panneau.getByRole("searchbox").fill("migration");
  await expect(annonce).toHaveText(/^\d+ messages?$/);
  const n = await panneau.locator(".result").count();
  expect(n).toBeGreaterThan(0);
  await expect(annonce).toHaveText(`${n} ${n > 1 ? "messages" : "message"}`);
});

test("écran d'un canal : retour, zone de saisie et mise en forme nommés", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirGeneral(page);
  await expect(canal.getByRole("button", { name: "Retour aux canaux" })).toBeVisible();
  await expect(canal.getByRole("textbox", { name: "Message dans #général" })).toBeVisible();
  // La barre de la zone de saisie ; la mise en forme s'ouvre par « Aa » (#369).
  await expect(canal.getByRole("toolbar", { name: "Outils de saisie" })).toBeVisible();
  await expect(canal.getByRole("button", { name: "Mise en forme" })).toHaveAttribute("aria-expanded", "false");
  await expect(canal.getByRole("img", { name: /^Lu par / }).first()).toBeVisible();
});

test("feuille « Options du canal » : fenêtre nommée, focus dedans, Annuler, focus rendu", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirGeneral(page);
  const entete = canal.getByRole("button", { name: /^#général/ });
  await expect(entete).toHaveAttribute("aria-haspopup", "menu");
  await entete.focus();
  await page.keyboard.press("Enter");
  const feuille = page.getByRole("dialog", { name: "Options du canal" });
  await expect(feuille).toBeVisible();
  expect(await focusDans(feuille), `le focus est sur ${await quiALeFocus(page)}`).toBe(true);
  expect(await sansNom(feuille)).toEqual([]);
  // Sans clavier, VoiceOver et TalkBack ferment la feuille par un bouton.
  await expect(feuille.getByRole("button", { name: "Annuler" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(feuille).toBeHidden();
  await expect(entete).toBeFocused();
});

test("une fenêtre ou une feuille ouverte au doigt rend le focus à ce qui l'a ouverte, sans clavier (#2081)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const crayon = page.getByRole("button", { name: "Nouveau canal", exact: true });
  await crayon.tap();
  await page.getByRole("dialog").waitFor();
  await page.goBack();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(crayon, `le focus est sur ${await quiALeFocus(page)}`).toBeFocused();
  // Au doigt, pas d'anneau du clavier.
  expect(await crayon.evaluate((el) => el.matches(":focus-visible"))).toBe(false);

  const feuille = page.getByRole("dialog", { name: "Options du canal" });
  const rangee = page.getByRole("button", { name: "général", exact: true });
  await appuiLong(page, rangee);
  await expect(feuille).toBeVisible();
  await page.mouse.up();
  await feuille.getByRole("button", { name: "Annuler" }).tap();
  await expect(feuille).toBeHidden();
  await expect(rangee).toBeFocused();

  const canal = await ouvrirGeneral(page);
  const entete = canal.getByRole("button", { name: /^#général/ });
  // Après la zone de saisie : le clavier ne se rouvre pas.
  await canal.getByRole("textbox", { name: /^Message dans / }).tap();
  await entete.tap();
  await feuille.getByRole("button", { name: "Annuler" }).tap();
  await expect(feuille).toBeHidden();
  await expect(entete).toBeFocused();
});

test("feuille d'un canal : ses choix sont des boutons radio d'un groupe nommé, pas des éléments de menu (#387)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirGeneral(page);
  await canal.getByRole("button", { name: /^#général/ }).tap();
  await page
    .getByRole("dialog", { name: "Options du canal" })
    .getByRole("button", { name: /^Notifications/ })
    .tap();
  // La sous-feuille prend son titre pour nom (#500) ; le détail : `feuille-notifications.spec.ts`.
  const feuille = page.getByRole("dialog", { name: "Notifications de #général", exact: true });
  // Une feuille est une fenêtre, pas un menu : VoiceOver et TalkBack disent l'état d'un radio.
  const groupe = feuille.getByRole("radiogroup", { name: /^Notifications de #général$/ });
  await expect(groupe.getByRole("radio")).toHaveCount(4);
  await expect(groupe.getByRole("radio", { checked: true })).toHaveCount(1);
  await expect(groupe.getByRole("radio", { name: /^Par défaut/ })).toBeChecked();
  await expect(feuille.getByRole("menuitemradio")).toHaveCount(0);
  // Sans clavier, VoiceOver et TalkBack ferment la feuille par un bouton : ici « Fermer »,
  // car chaque choix est enregistré aussitôt et rien n'est annulé.
  await expect(feuille.getByRole("button", { name: "Fermer", exact: true })).toBeVisible();
  await expect(feuille.getByRole("button", { name: "Annuler" })).toHaveCount(0);
});

test("actions d'un message, à l'appui long : fenêtre nommée, focus dedans, Annuler", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirGeneral(page);
  const message = page.locator(".msg[data-id]").last();
  // Le doigt se pose une fois le message immobile et sous lui (#446).
  await appuiLong(page, message, { x: 30, y: 10 });
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await expect(feuille).toBeVisible();
  await page.mouse.up();
  expect(await focusDans(feuille), `le focus est sur ${await quiALeFocus(page)}`).toBe(true);
  expect(await sansNom(feuille)).toEqual([]);
  await expect(feuille.getByRole("group", { name: "Réagir" }).getByRole("button", { name: /^Réagir / }).first()).toBeVisible();
  await feuille.getByRole("button", { name: "Annuler" }).tap();
  await expect(feuille).toBeHidden();
});

test("actions d'un message sans appui long : « Plus d'actions », pour le clavier et les lecteurs d'écran (#197)", async ({
  page,
  depart,
  suivant,
  precedent,
}) => {
  await ouvrirDemo(page, depart);
  const canal = await ouvrirGeneral(page);
  const bouton = canal.locator(".msg[data-id]").last().getByRole("button", { name: "Plus d’actions" });
  // Dans l'arbre accessible, lu après le texte du message ; invisible au doigt.
  await expect(bouton).toBeAttached();
  expect((await bouton.boundingBox())?.width ?? 0).toBeLessThanOrEqual(1);
  // Le clavier y arrive (Tab, ou ⌥ Tab dans WebKit), et le bouton se montre.
  await bouton.focus();
  await page.keyboard.press(precedent);
  await page.keyboard.press(suivant);
  await expect(bouton).toBeFocused();
  expect((await bouton.boundingBox())?.width ?? 0).toBeGreaterThanOrEqual(40);
  await page.keyboard.press("Enter");
  const feuille = page.getByRole("dialog", { name: "Actions du message" });
  await expect(feuille).toBeVisible();
  expect(await focusDans(feuille), `le focus est sur ${await quiALeFocus(page)}`).toBe(true);
  await page.keyboard.press("Escape");
  await expect(feuille).toBeHidden();
  await expect(bouton).toBeFocused();
});

test.describe("écrans et titres (#170)", () => {
  test("l'écran recouvert par un canal n'est plus lu ni atteint", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await ouvrirGeneral(page);
    const exposes = await page.evaluate(() =>
      [...document.querySelectorAll("section.m-screen button, nav.m-tabbar button")]
        .filter((b) => !b.closest('[inert], [aria-hidden="true"]'))
        .map((b) => b.getAttribute("aria-label") || (b.textContent ?? "").trim()),
    );
    expect(exposes, "boutons de la liste ou des onglets encore exposés sous le canal").toEqual([]);
  });

  test("à l'ouverture d'un canal, le focus va à son titre", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const canal = await ouvrirGeneral(page);
    const titre = canal.getByRole("heading", { level: 1 });
    await expect(titre).toHaveText(/#général/);
    expect(await titre.evaluate((t) => t.contains(document.activeElement)), `le focus est sur ${await quiALeFocus(page)}`).toBe(
      true,
    );
  });

  test("un seul titre de niveau 1 par écran", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const h1 = () =>
      page.evaluate(
        () =>
          [...document.querySelectorAll("h1")].filter(
            (h) => h.getClientRects().length > 0 && !h.closest('[inert], [aria-hidden="true"]'),
          ).length,
      );
    expect(await h1(), "Canaux").toBe(1);
    for (const onglet of [/^Fils/, /^Mentions/, /^Rechercher$/, /^Compte/]) {
      await onglets(page).getByRole("button", { name: onglet }).tap();
      expect(await h1(), String(onglet)).toBe(1);
    }
    await onglets(page).getByRole("button", { name: /^Canaux/ }).tap();
    await ouvrirGeneral(page);
    expect(await h1(), "canal").toBe(1);
  });
});

test.describe("structure (#194)", () => {
  test("titre de la fenêtre : l'écran du dessus", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await expect(page).toHaveTitle("Canaux – Alpaga");
    const canal = await ouvrirGeneral(page);
    await expect(page).toHaveTitle("#général – Alpaga");
    await canal.getByRole("button", { name: "Retour aux canaux" }).tap();
    await expect(page).toHaveTitle("Canaux – Alpaga");
    await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
    await expect(page).toHaveTitle("Compte – Alpaga");
  });

  test("une seule zone principale, qui contient l'écran du dessus", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const main = page.getByRole("main");
    await expect(main).toHaveCount(1);
    await expect(main.getByRole("region", { name: "Canaux" })).toBeVisible();
    await ouvrirGeneral(page);
    await expect(main).toHaveCount(1);
    await expect(main.getByRole("region", { name: "#général" })).toBeVisible();
    // Les onglets restent hors de la zone principale.
    await expect(main.getByRole("navigation", { name: "Sections" })).toHaveCount(0);
  });

  test("listes : équipes, canaux, messages, groupes du Compte", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await page.getByRole("button", { name: /^Équipes/ }).tap();
    const equipes = page.getByRole("dialog", { name: "Équipes" });
    await expect(equipes.getByRole("listitem").first()).toBeVisible();
    await expect(equipes.getByRole("listitem")).toHaveCount(await equipes.locator("button[aria-pressed]").count());
    await page.keyboard.press("Escape");
    await expect(equipes).toBeHidden();
    const general = page.getByRole("button", { name: "général", exact: true });
    await expect(page.getByRole("list").getByRole("listitem").filter({ has: general })).toHaveCount(1);
    expect(await listesMalFormees(page), "Canaux").toEqual([]);

    const canal = await ouvrirGeneral(page);
    await expect(canal.getByRole("list").first().getByRole("listitem").first()).toBeVisible();
    expect(await listesMalFormees(page), "canal").toEqual([]);
    await canal.getByRole("button", { name: "Retour aux canaux" }).tap();

    await onglets(page).getByRole("button", { name: /^Compte/ }).tap();
    const compte = page.getByRole("region", { name: "Compte" });
    await expect(compte.getByRole("list").getByRole("listitem").filter({ hasText: "Notifications" })).toHaveCount(1);
    expect(await listesMalFormees(page), "Compte").toEqual([]);
  });
});

// Depuis l'auto-évaluation RGAA (#184) : tiroir des équipes (#277), barre du bas (#278),
// sélecteur d'emoji (#275) et réactions (#301), revus dans #315.
test.describe("tiroir, barre du bas, emoji et réactions (#315)", () => {
  test("tiroir des équipes (#277) : focus sur l'équipe affichée, gardé dedans, rendu au bouton", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const bouton = page.getByRole("button", { name: /^Équipes/ });
    await expect(bouton).toHaveAttribute("aria-haspopup", "dialog");
    await expect(bouton).toHaveAttribute("aria-expanded", "false");
    await bouton.focus();
    await page.keyboard.press("Enter");
    const tiroir = page.getByRole("dialog", { name: "Équipes" });
    await expect(tiroir).toBeVisible();
    await expect(bouton).toHaveAttribute("aria-expanded", "true");
    await expect(tiroir.getByRole("button", { pressed: true })).toBeFocused();
    // Tab tourne dans le tiroir sans en sortir.
    for (let i = 0; i < 6; i++) {
      await page.keyboard.press("Tab");
      expect(await focusDans(tiroir), `le focus est sur ${await quiALeFocus(page)}`).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(tiroir).toBeHidden();
    await expect(bouton).toBeFocused();
    // Choisir une équipe ferme aussi le tiroir et rend le focus au bouton.
    await page.keyboard.press("Enter");
    await expect(tiroir.getByRole("button", { pressed: true })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(tiroir).toBeHidden();
    await expect(bouton).toBeFocused();
  });

  for (const theme of ["light", "dark"] as const) {
    test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
      test.use({ colorScheme: theme });

      test("tiroir des équipes et barre du bas (#277, #278) : cibles de 44 px, contrastes suffisants", async ({ page, depart }) => {
        await ouvrirDemo(page, depart);
        await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
        expect(await ciblesPetites(onglets(page), 44), "barre du bas").toEqual([]);
        expect(await contrastesFaibles(page, 'nav[aria-label="Sections"]'), "barre du bas").toEqual([]);
        const bouton = page.getByRole("button", { name: /^Équipes/ });
        const boite = await bouton.boundingBox();
        expect(Math.min(boite?.width ?? 0, boite?.height ?? 0), "bouton des équipes").toBeGreaterThanOrEqual(44);
        await bouton.tap();
        const tiroir = page.getByRole("dialog", { name: "Équipes" });
        await expect(tiroir).toBeVisible();
        // Le tiroir glisse depuis la gauche : on mesure une fois arrivé.
        await page.locator(".m-drawer-backdrop").evaluate((voile) =>
          Promise.all(voile.getAnimations({ subtree: true }).map((a) => a.finished)),
        );
        expect(await ciblesPetites(tiroir, 44), "tiroir").toEqual([]);
        expect(await contrastesFaibles(page, ".m-drawer"), "tiroir").toEqual([]);
      });
    });
  }

  test("sélecteur d'emoji de la zone de saisie (#275) : le focus y entre, Échap le ferme (#320)", async ({ page, depart }) => {
    enAttente("#320");
    await ouvrirDemo(page, depart);
    const canal = await ouvrirGeneral(page);
    await canal.getByRole("button", { name: "Insérer un emoji" }).tap();
    const selecteur = page.getByRole("dialog", { name: "Emoji" });
    await expect(selecteur).toBeVisible();
    expect(await focusDans(selecteur), `le focus est sur ${await quiALeFocus(page)}`).toBe(true);
    await page.keyboard.press("Escape");
    await expect(selecteur).toBeHidden();
    expect(await focusDans(canal), `le focus est sur ${await quiALeFocus(page)}`).toBe(true);
  });

  test("réactions (#301) : « Plus de réactions » garde le focus dans la feuille, Échap le rend au message", async ({
    page,
    depart,
  }) => {
    await ouvrirDemo(page, depart);
    const canal = await ouvrirGeneral(page);
    const plus = canal.locator(".msg[data-id]").last().getByRole("button", { name: "Plus d’actions" });
    await plus.focus();
    await page.keyboard.press("Enter");
    const feuille = page.getByRole("dialog", { name: "Actions du message" });
    const reactions = feuille.getByRole("group", { name: "Réagir" });
    await expect(reactions.getByRole("button", { name: /^Réagir \S/u }).first()).toBeFocused();
    expect(await ciblesPetites(reactions, 44), "réactions de la feuille").toEqual([]);
    await reactions.getByRole("button", { name: "Plus de réactions" }).press("Enter");
    await listeEmoji(feuille);
    expect(await focusDans(feuille), `le focus est sur ${await quiALeFocus(page)}`).toBe(true);
    await page.keyboard.press("Escape");
    await expect(feuille).toBeHidden();
    await expect(plus).toBeFocused();
  });
});
