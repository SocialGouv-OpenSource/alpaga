// Accessibilité du bureau (#137) : repères, noms, clavier et focus, fenêtres,
// menus et panneaux. Windows (Chromium) et Mac (WebKit, avec la barre du haut).

import type { Locator, Page } from "@playwright/test";
import {
  contrastesFaibles,
  depuisLeDebut,
  enAttente,
  expect,
  focusAuClavier,
  focusDans,
  focusSansIndication,
  guetter,
  listeEmoji,
  listesMalFormees,
  ouvrirDemo,
  parcours,
  quiALeFocus,
  sansNom,
  test,
  zonesTraversees,
} from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const saisie = (page: Page) => page.getByRole("textbox", { name: "Message dans #général" });
const surMac = (browserName: string) => browserName === "webkit" && process.platform === "darwin";

test.describe("repères et noms", () => {
  test("repères nommés : équipes, canaux, canal ouvert, régions d'annonce", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await expect(page.getByRole("navigation", { name: "Équipes" })).toBeVisible();
    await expect(canaux(page)).toBeVisible();
    const canal = page.getByRole("main", { name: "#général" });
    await expect(canal).toBeVisible();
    await expect(canal.getByRole("heading", { level: 1, name: "#général" })).toBeVisible();
    if (depart.includes("mac")) await expect(page.getByRole("banner", { name: "Barre du haut" })).toBeVisible();
    // Les régions d'annonce existent avant les annonces : un lecteur d'écran ne lit
    // que ce qui s'y ajoute. Cachées à l'œil, elles restent dans l'arbre accessible.
    await expect(page.getByRole("log", { name: "Messages qui arrivent" })).toHaveAttribute("aria-live", "polite");
    await expect(page.getByRole("status").first()).toBeAttached();
  });

  test("rangées des canaux et des équipes : leur état est dit en mots", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const liste = canaux(page);
    await expect(liste.getByRole("button", { name: /^équipe-produit, sur invitation, \d+ mentions?$/ })).toBeVisible();
    await expect(liste.getByRole("button", { name: /^prestataires, sur invitation, externes autorisés$/ })).toBeVisible();
    await expect(liste.getByRole("button", { name: "annonces, 1 non lu", exact: true })).toBeVisible();
    await expect(liste.getByRole("button", { name: "général", exact: true })).toHaveAttribute("aria-current", "page");
    await expect(
      page.getByRole("navigation", { name: "Équipes" }).getByRole("button", { name: /^Direction du numérique, \d+ mentions?$/ }),
    ).toHaveAttribute("aria-pressed", "true");
  });

  test("aucun contrôle, image ni fenêtre sans nom", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    expect(await sansNom(page)).toEqual([]);
  });
});

test.describe("clavier", () => {
  test("au lancement, le focus est dans la zone de saisie du canal ouvert", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await expect(saisie(page)).toBeFocused();
  });

  test("liens d'évitement : premiers arrêts, vers la saisie puis vers les canaux", async ({ page, depart, suivant, precedent }) => {
    await ouvrirDemo(page, depart);
    await depuisLeDebut(page, precedent);
    await page.keyboard.press(suivant);
    const versSaisie = page.getByRole("link", { name: "Aller à la zone de saisie" });
    await expect(versSaisie).toBeFocused();
    await expect(versSaisie).toBeInViewport();
    await page.keyboard.press("Enter");
    await expect(saisie(page)).toBeFocused();

    await depuisLeDebut(page, precedent);
    await page.keyboard.press(suivant);
    await page.keyboard.press(suivant);
    const versCanaux = page.getByRole("link", { name: "Aller à la liste des canaux" });
    await expect(versCanaux).toBeFocused();
    await expect(versCanaux).toBeInViewport();
    await page.keyboard.press("Enter");
    await expect(canaux(page).getByRole("button", { name: "général", exact: true })).toBeFocused();
  });

  test("ordre du focus : il suit l'écran, sans piège, sur des éléments visibles", async ({ page, depart, suivant, precedent }) => {
    await ouvrirDemo(page, depart);
    await depuisLeDebut(page, precedent);
    const { arrets, boucle } = await parcours(page, suivant);
    expect(boucle, "Tab revient sur un élément déjà atteint avant de sortir de la page").toBe(false);
    const barre = depart.includes("mac") ? ["barre du haut"] : [];
    expect(zonesTraversees(arrets)).toEqual(["évitement", ...barre, "Équipes", "Canaux", "en-tête", "messages", "saisie"]);
    expect(arrets.filter((a) => !a.visible).map((a) => a.quoi), "arrêts qui ne se voient pas").toEqual([]);
  });

  for (const theme of ["light", "dark"] as const) {
    test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
      test.use({ colorScheme: theme });

      test("chaque arrêt du focus se voit (RGAA 10.7)", async ({ page, depart, suivant, precedent }) => {
        await ouvrirDemo(page, depart);
        await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
        await depuisLeDebut(page, precedent);
        const { arrets } = await parcours(page, suivant);
        expect(arrets.length).toBeGreaterThan(40);
        expect(await focusSansIndication(page), "arrêts dont l'aspect ne change pas avec le focus").toEqual([]);
      });
    });
  }

  test.describe("Mac, « Navigation au clavier » coupée : Tab seul", () => {
    test("il atteint la zone de saisie", async ({ page, depart, browserName }) => {
      test.skip(!surMac(browserName), "réglage propre au Mac");
      await ouvrirDemo(page, depart);
      await depuisLeDebut(page, "Shift+Tab");
      const { arrets } = await parcours(page, "Tab", 20);
      expect(arrets.map((a) => a.zone)).toContain("saisie");
    });

    test("il ne sort pas d'une fenêtre (#172)", async ({ page, depart, browserName }) => {
      test.skip(!surMac(browserName), "réglage propre au Mac");
      await ouvrirDemo(page, depart);
      await page.getByRole("button", { name: "Parcourir les canaux", exact: true }).click();
      const fenetre = page.getByRole("dialog", { name: "Parcourir les canaux" });
      await expect(fenetre).toBeVisible();
      for (const touche of ["Tab", "Shift+Tab"]) {
        for (let i = 0; i < 4; i++) {
          await page.keyboard.press(touche);
          expect(await focusDans(fenetre), `après ${i + 1} × ${touche}, le focus est sur ${await quiALeFocus(page)}`).toBe(true);
        }
      }
    });
  });
});

// Liste des messages en un seul arrêt (#133) : ↑ ↓ Début Fin d'un message à l'autre, Tab
// dans le message choisi, Échap vers la zone de saisie. Le fil suit la même règle.
test.describe("liste des messages au clavier (#133)", () => {
  // Les essais partent de la zone de saisie, qui reçoit le focus au démarrage : sous charge,
  // un peu après l'arrivée de la page. Une touche pressée avant partirait de la page, et le
  // dernier message ne serait jamais choisi. La barre d'actions d'un message se montre au
  // survol comme au focus (lib/hoverbar.ts) : avant les touches, le pointeur quitte la
  // liste, et la page finit de charger polices et images. Une image qui arrive tard déplace
  // la liste sous un pointeur immobile, et survol et sortie montrent ou masquent la barre
  // sans le clavier.
  test.beforeEach(async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await expect(saisie(page)).toBeFocused();
    await page.mouse.move(1, 1);
    await page.evaluate(async () => {
      await document.fonts.ready;
      await Promise.all(
        [...document.images]
          .filter((image) => !image.complete)
          .map(
            (image) =>
              new Promise((fin) => {
                image.addEventListener("load", fin, { once: true });
                image.addEventListener("error", fin, { once: true });
              }),
          ),
      );
      await new Promise((fin) => requestAnimationFrame(() => requestAnimationFrame(fin)));
    });
  });

  const messages = (zone: Locator) => zone.locator(".msg[data-id]");
  /** Le focus est sur un contrôle de `message`, pas sur le message lui-même. */
  const surUnControle = (message: Locator) =>
    message.evaluate((m) => m !== document.activeElement && m.contains(document.activeElement));

  test("un seul arrêt : le dernier message, ses contrôles, puis la zone de saisie", async ({
    page,
    suivant,
    precedent,
  }) => {
    const dernier = messages(page.getByRole("main", { name: "#général" })).last();
    await page.keyboard.press(precedent);
    await expect(dernier).toBeFocused();
    // Le lecteur d'écran annonce l'auteur, l'heure et le texte ; la barre d'actions se voit.
    await expect(dernier).toHaveAttribute("role", "article");
    await expect(dernier).toHaveAccessibleName(/^Karim Benali \d\d:\d\d @vous tu nous fais le point sur la bascule Tchap/);
    await expect(dernier.locator(".acts")).toHaveCSS("opacity", "1");
    // Avant lui : hors de la liste, ni message ni contrôle d'un message.
    await page.keyboard.press(precedent);
    expect(await page.evaluate(() => !!document.activeElement?.closest(".msg")), await quiALeFocus(page)).toBe(false);
    // Tab revient au message, passe par ses contrôles, puis sort vers la zone de saisie.
    await page.keyboard.press(suivant);
    await expect(dernier).toBeFocused();
    let controles = 0;
    while (controles < 20) {
      await page.keyboard.press(suivant);
      if (!(await surUnControle(dernier))) break;
      controles++;
    }
    expect(controles, "contrôles du message").toBeGreaterThan(3);
    await expect(saisie(page)).toBeFocused();
  });

  test("↑ et ↓ d'un message à l'autre, Début et Fin aux bouts ; la liste garde le message choisi", async ({
    page,
    precedent,
  }) => {
    await canaux(page).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
    const canal = page.getByRole("main", { name: "#migration-tchap" });
    const zone = canal.getByRole("textbox", { name: "Message dans #migration-tchap" });
    const liste = messages(canal);
    const n = await liste.count();
    expect(n).toBeGreaterThan(4);
    await zone.focus();
    await page.keyboard.press(precedent);
    await expect(liste.nth(n - 1)).toBeFocused();
    await page.keyboard.press("ArrowUp");
    await expect(liste.nth(n - 2)).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(liste.nth(n - 1)).toBeFocused();
    await page.keyboard.press("Home");
    await expect(liste.first()).toBeFocused();
    await page.keyboard.press("ArrowUp");
    await expect(liste.first()).toBeFocused();
    await page.keyboard.press("End");
    await expect(liste.nth(n - 1)).toBeFocused();
    // Le message choisi reste l'arrêt de la liste quand on y revient.
    await page.keyboard.press("Home");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await expect(zone).toBeFocused();
    await page.keyboard.press(precedent);
    await expect(liste.nth(1)).toBeFocused();
  });

  test("Échap masque d'abord la barre d'actions, puis rend le focus à la zone de saisie", async ({
    page,
    suivant,
    precedent,
  }) => {
    const dernier = messages(page.getByRole("main", { name: "#général" })).last();
    const barre = dernier.locator(".acts");
    await page.keyboard.press(precedent);
    await expect(barre).toHaveCSS("opacity", "1");
    await page.keyboard.press("Escape");
    await expect(barre).toHaveCSS("opacity", "0");
    await expect(dernier).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(saisie(page)).toBeFocused();
    // Depuis un bouton de la barre, qui a le focus : la zone de saisie tout de suite.
    await page.keyboard.press(precedent);
    await expect(dernier).toBeFocused();
    // Le nom de l'auteur vient d'abord : il ouvre sa fiche (#503).
    await page.keyboard.press(suivant);
    await expect(dernier.locator("button.msg-name")).toBeFocused();
    await page.keyboard.press(suivant);
    await expect
      .poll(() => barre.evaluate((b) => b.contains(document.activeElement)), { message: "le focus doit être dans la barre" })
      .toBe(true);
    await page.keyboard.press("Escape");
    await expect(saisie(page)).toBeFocused();
  });

  test("message regroupé avec le précédent : son auteur est annoncé aussi", async ({ page, precedent }) => {
    for (const texte of ["Premier essai", "Second essai"]) {
      await saisie(page).fill(texte);
      await page.keyboard.press("Enter");
    }
    const dernier = messages(page.getByRole("main", { name: "#général" })).last();
    await expect(dernier).toContainText("Second essai");
    await expect(dernier).toHaveClass(/\bgrouped\b/);
    await page.keyboard.press(precedent);
    await expect(dernier).toBeFocused();
    await expect(dernier).toHaveAccessibleName(/^Vous \d\d:\d\d Second essai$/);
  });

  test("dans un fil : même règle, message racine compris ; Échap ne ferme pas le fil", async ({ page, precedent }) => {
    await canaux(page).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
    await page.getByRole("main").getByRole("button", { name: /^\d+ réponses?/ }).first().click();
    const fil = page.getByRole("complementary", { name: "Fil de discussion" });
    const zone = fil.getByRole("textbox", { name: "Répondre dans le fil" });
    await expect(zone).toBeFocused();
    const liste = messages(fil);
    await page.keyboard.press(precedent);
    await expect(liste.last()).toBeFocused();
    await page.keyboard.press("Home");
    await expect(liste.first()).toBeFocused();
    await expect(liste.first()).toHaveAccessibleName(/^Sophie Martin \d\d:\d\d Démo vendredi 14 h/);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await expect(zone).toBeFocused();
    await expect(fil).toBeVisible();
  });
});

/** Ouvre au clavier ce que montre `bouton`. */
async function ouvrirAuClavier(page: Page, bouton: Locator, suivant: string, precedent: string) {
  await focusAuClavier(page, bouton, suivant, precedent);
  await page.keyboard.press("Enter");
}

/** Tab et Maj+Tab restent dans la fenêtre, quel que soit le nombre d'appuis. */
async function focusGarde(page: Page, fenetre: Locator, suivant: string, precedent: string) {
  for (const touche of [suivant, precedent]) {
    for (let i = 0; i < 12; i++) {
      await page.keyboard.press(touche);
      expect(await focusDans(fenetre), `après ${i + 1} × ${touche}, le focus est sur ${await quiALeFocus(page)}`).toBe(true);
    }
  }
}

test.describe("fenêtres ouvertes au clavier : focus dedans, gardé, rendu à la fermeture", () => {
  const FENETRES: [string, (page: Page) => Locator][] = [
    ["Parcourir les canaux", (page) => page.getByRole("button", { name: "Parcourir les canaux", exact: true })],
    ["Nouveau canal", (page) => page.getByRole("button", { name: "Nouveau canal", exact: true })],
    ["Nouveau message", (page) => page.getByRole("button", { name: "Nouveau message", exact: true })],
    ["Réunion Visio du canal", (page) => page.getByRole("button", { name: "Réunion Visio", exact: true })],
  ];

  for (const [nom, ouvreur] of FENETRES) {
    test(`« ${nom} »`, async ({ page, depart, suivant, precedent }) => {
      await ouvrirDemo(page, depart);
      const bouton = ouvreur(page);
      await ouvrirAuClavier(page, bouton, suivant, precedent);
      const fenetre = page.getByRole("dialog", { name: nom });
      await expect(fenetre).toBeVisible();
      expect(await focusDans(fenetre)).toBe(true);
      expect(await sansNom(fenetre)).toEqual([]);
      await focusGarde(page, fenetre, suivant, precedent);
      await page.keyboard.press("Escape");
      await expect(fenetre).toBeHidden();
      await expect(bouton).toBeFocused();
    });
  }

  test("« Aller à… », au raccourci ⌘ K ou Ctrl K depuis la zone de saisie", async ({ page, depart, suivant, precedent }) => {
    await ouvrirDemo(page, depart);
    await saisie(page).focus();
    await page.keyboard.press("ControlOrMeta+k");
    const fenetre = page.getByRole("dialog", { name: "Aller à ou rechercher" });
    await expect(fenetre).toBeVisible();
    const champ = fenetre.getByRole("combobox");
    await expect(champ).toBeFocused();
    // Le champ ne désigne aucun résultat avant une touche : sinon le Narrateur de Windows se pose
    // sur ce résultat et garde les touches pour lui (#1744).
    await expect(champ).not.toHaveAttribute("aria-activedescendant", /.*/);
    await page.keyboard.press("ArrowDown");
    await expect(champ).toHaveAttribute("aria-activedescendant", "switch-1");
    await expect(fenetre.locator("#switch-1")).toHaveAttribute("aria-selected", "true");
    await expect(champ).toBeFocused();
    // La liste des résultats porte un nom (RGAA 7.1, #1472), comme celle de « Transférer ».
    await expect(fenetre.getByRole("listbox", { name: "Résultats" })).toBeVisible();
    expect(await sansNom(fenetre)).toEqual([]);
    await focusGarde(page, fenetre, suivant, precedent);
    await page.keyboard.press("Escape");
    await expect(fenetre).toBeHidden();
    await expect(saisie(page)).toBeFocused();
  });

  // Fenêtres ouvertes depuis un menu : le focus revient au bouton du menu.
  // Le troisième terme : le drapeau de démo sans lequel l'entrée n'existe pas.
  const PAR_UN_MENU: [string, (page: Page) => Locator, string?][] = [
    ["Notifications", (page) => page.getByRole("button", { name: "Mon compte", exact: true })],
    ["Apparence", (page) => page.getByRole("button", { name: "Mon compte", exact: true })],
    ["Inviter des personnes", (page) => page.getByRole("main").getByRole("button", { name: "#général", exact: true })],
    // Synthèse (#1023) : l'assistant d'activation, puis les réglages une fois la fonction activée.
    ["Synthèse…", (page) => page.getByRole("button", { name: "Mon compte", exact: true }), "synthese-assistant"],
    ["Synthèse…", (page) => page.getByRole("button", { name: "Mon compte", exact: true }), "synthese"],
  ];
  // « Notifications de #canal » (#500) a ses essais : `notifications-canal.spec.ts`.

  for (const [nom, ouvreur, drapeau] of PAR_UN_MENU) {
    test(`« ${nom} », depuis un menu${drapeau ? `, démo ?${drapeau}` : ""}`, async ({ page, depart, suivant, precedent }) => {
      await ouvrirDemo(page, drapeau ? `${depart}${depart.includes("?") ? "&" : "?"}${drapeau}` : depart);
      const bouton = ouvreur(page);
      await ouvrirAuClavier(page, bouton, suivant, precedent);
      await page.getByRole("menuitem", { name: nom, exact: true }).focus();
      await page.keyboard.press("Enter");
      const fenetre = page.getByRole("dialog", { name: nom });
      await expect(fenetre).toBeVisible();
      expect(await focusDans(fenetre)).toBe(true);
      expect(await sansNom(fenetre)).toEqual([]);
      await focusGarde(page, fenetre, suivant, precedent);
      await page.keyboard.press("Escape");
      await expect(fenetre).toBeHidden();
      await expect(bouton).toBeFocused();
    });
  }
});

test.describe("menus ouverts au clavier", () => {
  interface Menu {
    nom: string;
    ouvreur: (page: Page) => Locator;
    /** Écarts connus, avec leur ticket : l'essai concerné attend sa correction. */
    ecarts?: { fleches?: string; tab?: string };
  }
  const MENUS: Menu[] = [
    { nom: "Créer", ouvreur: (page) => canaux(page).getByRole("button", { name: "Créer", exact: true }) },
    {
      nom: "Équipe Direction du numérique",
      ouvreur: (page) => canaux(page).getByRole("button", { name: /^Direction du numérique/ }),
    },
    {
      nom: "Section Migration Mattermost",
      ouvreur: (page) => page.getByRole("button", { name: "Options de la section Migration Mattermost" }),
    },
    {
      nom: "Canal général",
      ouvreur: (page) => page.getByRole("button", { name: "Options de général", exact: true }),
    },
    { nom: "Canal #général", ouvreur: (page) => page.getByRole("main").getByRole("button", { name: "#général", exact: true }) },
    { nom: "Actions du message", ouvreur: (page) => page.getByRole("button", { name: "Plus d’actions" }).first() },
    { nom: "La Suite numérique", ouvreur: (page) => page.getByRole("button", { name: "La Suite numérique", exact: true }) },
  ];

  const CHOIX = '[role="menuitem"], [role="menuitemradio"], [role="menuitemcheckbox"]';

  /** Ouvre le menu au clavier ; rend le menu et le bouton. */
  async function ouvrirMenu(page: Page, menu: Menu, suivant: string, precedent: string) {
    const bouton = menu.ouvreur(page);
    await expect(bouton).toHaveAttribute("aria-expanded", "false");
    await ouvrirAuClavier(page, bouton, suivant, precedent);
    const liste = page.getByRole("menu", { name: menu.nom });
    await expect(liste).toBeVisible();
    await expect(bouton).toHaveAttribute("aria-expanded", "true");
    return { liste, bouton };
  }

  for (const menu of MENUS) {
    test.describe(`« ${menu.nom} »`, () => {
      test("focus sur le choix coché ou le premier, Échap rend le focus au bouton", async ({ page, depart, suivant, precedent }) => {
        await ouvrirDemo(page, depart);
        const { liste, bouton } = await ouvrirMenu(page, menu, suivant, precedent);
        expect(await sansNom(liste)).toEqual([]);
        // Le choix coché d’un menu de choix (« Ranger dans »). Un menu d’actions garde le focus
        // sur son premier choix, même s’il contient un groupe coché (« Notifications »
        // du canal) : comme le veut WAI-ARIA pour un menu.
        const coche = liste.locator(':scope > [aria-checked="true"]');
        await expect((await coche.count()) ? coche : liste.locator(CHOIX).first()).toBeFocused();
        await page.keyboard.press("Escape");
        await expect(liste).toBeHidden();
        await expect(bouton).toBeFocused();
        await expect(bouton).toHaveAttribute("aria-expanded", "false");
      });

      test(`↓ et ↑ passent d'un choix actif à l'autre${menu.ecarts?.fleches ? ` (${menu.ecarts.fleches})` : ""}`, async ({
        page,
        depart,
        suivant,
        precedent,
      }) => {
        if (menu.ecarts?.fleches) enAttente(menu.ecarts.fleches);
        await ouvrirDemo(page, depart);
        const { liste } = await ouvrirMenu(page, menu, suivant, precedent);
        const actifs = liste.locator(`:is(${CHOIX}):not(:disabled)`);
        test.skip((await actifs.count()) < 2, "un seul choix");
        await actifs.first().focus();
        await page.keyboard.press("ArrowDown");
        await expect(actifs.nth(1)).toBeFocused();
        await page.keyboard.press("ArrowUp");
        await expect(actifs.first()).toBeFocused();
      });

      test(`Tab ferme le menu et passe à la suite${menu.ecarts?.tab ? ` (${menu.ecarts.tab})` : ""}`, async ({
        page,
        depart,
        suivant,
        precedent,
      }) => {
        if (menu.ecarts?.tab) enAttente(menu.ecarts.tab);
        await ouvrirDemo(page, depart);
        // Ce qui suit le bouton quand le menu est fermé.
        await focusAuClavier(page, menu.ouvreur(page), suivant, precedent);
        await page.keyboard.press(suivant);
        await page.evaluate(() => document.activeElement?.setAttribute("data-essai-suite", ""));
        const { liste } = await ouvrirMenu(page, menu, suivant, precedent);
        await page.keyboard.press(suivant);
        await expect(liste).toBeHidden();
        await expect(page.locator("[data-essai-suite]")).toBeFocused();
      });
    });
  }

  test("« Mon compte » : focus sur le premier choix, Échap rend le focus", async ({ page, depart, suivant, precedent }) => {
    await ouvrirDemo(page, depart);
    const bouton = page.getByRole("button", { name: "Mon compte", exact: true });
    await ouvrirAuClavier(page, bouton, suivant, precedent);
    const menu = page.getByRole("menu");
    await expect(menu).toBeVisible();
    expect(await sansNom(menu)).toEqual([]);
    await expect(menu.getByRole("menuitem").first()).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(menu).toBeHidden();
    await expect(bouton).toBeFocused();
  });

  test("« Mon compte » : le menu porte un nom, comme les autres (#172)", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await expect(page.getByRole("menu", { name: /\S/ })).toBeVisible();
  });
});

test.describe("panneau de droite ouvert au clavier : focus dedans, rendu à la fermeture", () => {
  const PANNEAUX: [string, (page: Page) => Locator][] = [
    ["Membres", (page) => page.getByRole("button", { name: /^Membres du canal/ })],
    ["Fil de discussion", (page) => page.getByRole("button", { name: "Répondre dans le fil" }).first()],
    ["Mentions", (page) => canaux(page).getByRole("button", { name: /^Mentions/ })],
    ["Messages enregistrés", (page) => canaux(page).getByRole("button", { name: "Enregistrés", exact: true })],
  ];

  for (const [nom, ouvreur] of PANNEAUX) {
    test(`« ${nom} »`, async ({ page, depart, suivant, precedent }) => {
      await ouvrirDemo(page, depart);
      const bouton = ouvreur(page);
      await ouvrirAuClavier(page, bouton, suivant, precedent);
      const panneau = page.getByRole("complementary", { name: nom });
      await expect(panneau).toBeVisible();
      expect(await focusDans(panneau), `le focus est sur ${await quiALeFocus(page)}`).toBe(true);
      expect(await sansNom(panneau)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(panneau).toBeHidden();
      await expect(bouton).toBeFocused();
    });
  }
});

test.describe("recherche", () => {
  test("le nombre de résultats est annoncé : la région existe avant la recherche, et son texte suit les résultats (#174)", async ({
    page,
    depart,
  }) => {
    await ouvrirDemo(page, depart);
    // « Aller à ou rechercher », puis ⌘ Entrée : le panneau, le champ rempli (#178).
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("migration");
    await page.keyboard.press("ControlOrMeta+Enter");
    const panneau = page.getByRole("complementary", { name: "Recherche" });
    const annonce = panneau.getByRole("status");
    await expect(annonce).toBeAttached();
    await expect(panneau.getByRole("searchbox")).toBeFocused();
    expect(await sansNom(panneau)).toEqual([]);
    await expect(annonce).toHaveText(/^\d+ messages?$/);
    const n = await panneau.locator(".result").count();
    expect(n).toBeGreaterThan(0);
    await expect(annonce).toHaveText(`${n} ${n > 1 ? "messages" : "message"}`);
    await panneau.getByRole("searchbox").fill("m");
    await expect(annonce).toHaveText("Tapez au moins deux caractères");
    await page.keyboard.type("zzz");
    await expect(annonce).toHaveText("Aucun message");
    // Une autre recherche, le même nombre : la région se vide à la frappe, puis le
    // redit. Sans cela, rien ne changerait, et rien ne serait annoncé. Elle n'est vide qu'une
    // seconde : la page le note.
    const dits = await guetter(annonce);
    await page.keyboard.type("q");
    await expect(panneau.getByRole("searchbox")).toHaveValue("mzzzq");
    await expect.poll(dits).toEqual(["", "Aucun message"]);
  });
});

test.describe("structure (#194)", () => {
  test("titre de la fenêtre : ce qu'affiche la zone principale", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await expect(page).toHaveTitle("#général – Alpaga");
    await canaux(page).getByRole("button", { name: /^Fils de discussion/ }).click();
    await expect(page).toHaveTitle("Fils de discussion – Alpaga");
    await canaux(page).getByRole("button", { name: "café", exact: true }).click();
    await expect(page).toHaveTitle("#café – Alpaga");
  });

  test("listes : équipes, rangées de la colonne, messages, résultats, membres", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const equipes = page.getByRole("navigation", { name: "Équipes" });
    // Une équipe par élément : les boutons qui basculent d'une équipe à l'autre.
    await expect(equipes.getByRole("listitem")).toHaveCount(await equipes.locator("button[aria-pressed]").count());
    // Chaque canal de la colonne est un élément d'une liste, celle de sa section.
    for (const nom of ["général", "café", "migration-tchap"]) {
      const rangee = page.getByRole("button", { name: new RegExp(`^${nom}(,|$)`) });
      await expect(canaux(page).getByRole("list").getByRole("listitem").filter({ has: rangee })).toHaveCount(1);
    }
    // Les messages du canal : une liste par jour.
    const messages = page.getByRole("main", { name: "#général" }).getByRole("list");
    await expect(messages.first().getByRole("listitem").first()).toBeVisible();
    expect(await listesMalFormees(page), "canal ouvert").toEqual([]);

    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("migration");
    await page.keyboard.press("ControlOrMeta+Enter");
    const recherche = page.getByRole("complementary", { name: "Recherche" });
    await expect(recherche.getByRole("list").getByRole("listitem")).toHaveCount(await recherche.locator(".result").count());
    expect(await listesMalFormees(page), "recherche").toEqual([]);

    await page.getByRole("main").getByRole("button", { name: /membres?$/ }).first().click();
    const membres = page.getByRole("complementary", { name: "Membres" });
    await expect(membres.getByRole("list", { name: /^\d+ membres?$/ }).getByRole("listitem").first()).toBeVisible();
    expect(await listesMalFormees(page), "membres").toEqual([]);
  });
});

test.describe("survol, étiquettes et champs obligatoires (#196)", () => {
  /** Messages qui ont une barre d'actions (survol ou focus). */
  const avecBarre = (zone: Locator, page: Page) => zone.locator(".msg[data-id]").filter({ has: page.locator(".acts") });

  test("barre d'actions au survol : Échap la masque sans bouger le pointeur ni le focus", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const message = avecBarre(page.getByRole("main", { name: "#général" }), page).last();
    const barre = message.locator(".acts");
    await message.hover();
    await expect(barre).toHaveCSS("opacity", "1");
    await page.keyboard.press("Escape");
    await expect(barre).toHaveCSS("opacity", "0");
    await expect(barre).toHaveCSS("pointer-events", "none");
    await expect(saisie(page)).toBeFocused();
    // Elle revient quand le pointeur quitte le message puis y retourne.
    await page.mouse.move(1, 1);
    await message.hover();
    await expect(barre).toHaveCSS("opacity", "1");
  });

  test("barre d'actions au focus : Échap la masque, le focus reste ; elle revient quand il bouge", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    // Dans #équipe-produit, un message a une réaction : un bouton dans le message.
    await canaux(page).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
    await page.mouse.move(1, 1);
    const message = avecBarre(page.getByRole("main", { name: "#équipe-produit" }), page)
      .filter({ has: page.locator(".reaction") })
      .first();
    const barre = message.locator(".acts");
    const reaction = message.locator(".reaction").first();
    await reaction.focus();
    await expect(barre).toHaveCSS("opacity", "1");
    await page.keyboard.press("Escape");
    await expect(barre).toHaveCSS("opacity", "0");
    await expect(reaction).toBeFocused();
    // Le focus entre dans la barre : elle revient, et Échap ne cache pas ce qui a le focus.
    // Il rend le focus à la zone de saisie (#133).
    const reagir = barre.getByRole("button", { name: "Réagir", exact: true });
    await reagir.focus();
    await expect(barre).toHaveCSS("opacity", "1");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("textbox", { name: "Message dans #équipe-produit" })).toBeFocused();
  });

  test("fil ouvert : Échap masque la barre d'une réponse sans fermer le fil, puis le ferme", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await canaux(page).getByRole("button", { name: /^équipe-produit(,|$)/ }).click();
    const canal = page.getByRole("main", { name: "#équipe-produit" });
    await canal.getByRole("button", { name: /^\d+ réponses?/ }).first().click();
    const fil = page.getByRole("complementary", { name: "Fil de discussion" });
    await expect(fil).toBeVisible();
    const reponse = avecBarre(fil, page).last();
    await reponse.hover();
    await expect(reponse.locator(".acts")).toHaveCSS("opacity", "1");
    await page.keyboard.press("Escape");
    await expect(reponse.locator(".acts")).toHaveCSS("opacity", "0");
    await expect(fil).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(fil).toBeHidden();

    // Au survol d'un message du canal, Échap ferme le fil du premier coup, comme avant.
    await canal.getByRole("button", { name: /^\d+ réponses?/ }).first().click();
    await expect(fil).toBeVisible();
    const message = avecBarre(canal, page).first();
    await message.hover();
    await expect(message.locator(".acts")).toHaveCSS("opacity", "1");
    await page.keyboard.press("Escape");
    await expect(fil).toBeHidden();
  });

  test("zone de saisie : un title reprend l'étiquette masquée", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await expect(saisie(page)).toHaveAttribute("title", "Message dans #général");
  });

  test("« Nouveau canal » : le nom est obligatoire, l'objet facultatif", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    await page.getByRole("button", { name: "Nouveau canal", exact: true }).click();
    const fenetre = page.getByRole("dialog", { name: "Nouveau canal" });
    await expect(fenetre.getByRole("textbox", { name: "Nom", exact: true })).toHaveJSProperty("required", true);
    const objet = fenetre.getByRole("textbox", { name: /^Objet/ });
    await expect(objet).toHaveJSProperty("required", false);
    await expect(fenetre.getByText("(facultatif)")).toBeVisible();
  });
});

// Depuis l'auto-évaluation RGAA (#184) : sélecteur d'emoji (#275) et réactions (#301),
// revus dans #315.
test.describe("emoji et réactions (#315)", () => {
  /** Ouvre un canal dont des messages ont des réactions. */
  async function canalAvecReactions(page: Page) {
    const nom = /^migration-tchap/;
    await canaux(page).getByRole("button", { name: nom }).or(canaux(page).getByRole("link", { name: nom })).first().click();
    await expect(page.locator("main .reactions").first()).toBeVisible();
  }

  test("sélecteur d'emoji au clavier (#275) : recherche, flèches, nombre annoncé, Échap rend le focus à la saisie", async ({
    page,
    depart,
  }) => {
    await ouvrirDemo(page, depart);
    const bouton = page.getByRole("button", { name: "Insérer un emoji" });
    await expect(bouton).toHaveAttribute("aria-haspopup", "dialog");
    await bouton.focus();
    await page.keyboard.press("Enter");
    const selecteur = page.getByRole("dialog", { name: "Emoji" });
    const recherche = selecteur.getByRole("combobox", { name: "Rechercher un emoji" });
    await expect(recherche).toBeFocused();
    await listeEmoji(selecteur);
    expect(await sansNom(selecteur)).toEqual([]);
    // L'emoji actif est dit par aria-activedescendant ; les flèches le déplacent.
    const actif = () =>
      recherche.evaluate((r) => document.getElementById(r.getAttribute("aria-activedescendant") ?? "")?.getAttribute("aria-label") ?? null);
    // Dit une fois toute la grille posée (#1106).
    await expect.poll(actif).not.toBeNull();
    const premier = await actif();
    await page.keyboard.press("ArrowRight");
    await expect.poll(actif).not.toBe(premier);
    await page.keyboard.type("pouce");
    await expect(selecteur.getByRole("status")).toHaveText(/^\d+ emojis? trouvés?$/);
    await page.keyboard.press("Escape");
    await expect(selecteur).toBeHidden();
    await expect(saisie(page)).toBeFocused();
  });

  test("« Réagir » au clavier (#301) : focus dans la recherche, Échap le rend au bouton", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const message = page.getByRole("main", { name: "#général" }).locator(".msg[data-id]").filter({ has: page.locator(".acts") }).last();
    await message.hover();
    const reagir = message.locator(".acts").getByRole("button", { name: "Réagir", exact: true });
    await expect(reagir).toHaveAttribute("aria-haspopup", "dialog");
    await reagir.focus();
    await page.keyboard.press("Enter");
    const selecteur = page.getByRole("dialog", { name: "Réagir avec un emoji" });
    await expect(selecteur.getByRole("combobox", { name: "Rechercher un emoji" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(selecteur).toBeHidden();
    await expect(reagir).toBeFocused();
  });

  for (const theme of ["light", "dark"] as const) {
    test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
      test.use({ colorScheme: theme });

      test("canal avec réactions : chaque arrêt du focus se voit, pastilles bien contrastées", async ({
        page,
        depart,
        suivant,
        precedent,
      }) => {
        await ouvrirDemo(page, depart);
        await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
        await canalAvecReactions(page);
        expect(await contrastesFaibles(page, "main .reactions"), "pastilles").toEqual([]);
        await depuisLeDebut(page, precedent);
        const { arrets } = await parcours(page, suivant);
        expect(arrets.some((a) => /personnes? »$|Ajouter une réaction/.test(a.quoi)), "les pastilles sont atteintes").toBe(true);
        expect(await focusSansIndication(page), "arrêts dont l'aspect ne change pas avec le focus").toEqual([]);
      });

      test("sélecteur d'emoji : chaque catégorie montre son focus, textes bien contrastés", async ({ page, depart, suivant }) => {
        await ouvrirDemo(page, depart);
        await page.getByRole("button", { name: "Insérer un emoji" }).click();
        const selecteur = page.getByRole("dialog", { name: "Emoji" });
        await expect(selecteur.getByRole("combobox", { name: "Rechercher un emoji" })).toBeFocused();
        await listeEmoji(selecteur);
        expect(await contrastesFaibles(page, ".emoji-picker"), "sélecteur").toEqual([]);
        const { arrets } = await parcours(page, suivant, 9);
        expect(arrets.every((a) => a.zone === "saisie" || a.visible), "catégories visibles").toBe(true);
        expect(await focusSansIndication(page), "catégories dont l'aspect ne change pas avec le focus").toEqual([]);
        // Le sélecteur est resté ouvert : les catégories ont bien été mesurées.
        await expect(selecteur).toBeVisible();
      });
    });
  }
});

// Fenêtre très étroite (RGAA 10.11) : depuis #173, la colonne des canaux passe en tiroir.
// Vérifié à nouveau dans #315, et gardé ici.
test.describe("fenêtre de 320 px (#160)", () => {
  test.use({ viewport: { width: 320, height: 800 } });

  test("aucun contrôle ne sort de l'écran, sans défilement horizontal", async ({ page, depart }) => {
    await ouvrirDemo(page, depart);
    const releve = await page.evaluate(() => {
      const largeur = document.documentElement.clientWidth;
      const sortis = [...document.querySelectorAll("button, a[href], input, textarea, [tabindex='0']")]
        .filter((el) => {
          const r = el.getBoundingClientRect();
          const visible = r.width > 0 && r.height > 0 && getComputedStyle(el).visibility === "visible";
          return visible && !el.closest("[inert]") && (r.right > largeur + 1 || r.left < -1);
        })
        .map((el) => (el.getAttribute("aria-label") || el.textContent || "").trim().slice(0, 40));
      return { defilement: document.documentElement.scrollWidth > largeur, sortis };
    });
    expect(releve.sortis, "contrôles hors de l'écran").toEqual([]);
    expect(releve.defilement, "défilement horizontal").toBe(false);
  });
});
