// La barre d'onglets, dans sa simulation : structure lue par les lecteurs d'écran, gestes
// au clavier, ordre du focus, fermeture et ses suites, épingle, état vide, débordement.

import { type Page } from "@playwright/test";
import { aLEcran, annonce, expect, focus, liste, onglet, onglets, ouvrir, test } from "./outils";

test.describe("structure", () => {
  test("la liste ne contient que des onglets, et chacun dit tout son état", async ({ page }) => {
    await ouvrir(page, "cinq");
    // Dans la page, les seuls enfants de la liste sont les onglets.
    const enfants = await liste(page).evaluate((el) => [...el.children].map((c) => c.getAttribute("role")));
    expect(enfants).toEqual(["tab", "tab", "tab", "tab", "tab"]);
    await expect(liste(page)).toHaveAttribute("aria-orientation", "horizontal");
    await expect(liste(page)).toMatchAriaSnapshot(`
      - tablist "Onglets d’Alpaga":
        - tab /Chat, \\d+ conversations? non lues?/
        - tab "Studio, en cours, micro ouvert, épinglé" [selected]
        - tab "Notes de la réunion d’équipe du lundi, épinglé"
        - tab "Compte rendu du comité de pilotage, 3 nouveautés"
        - tab "Liste des tâches"
    `);
    // Aucun bouton dans un onglet, ni dans la liste.
    expect(await liste(page).locator("button:not([role=tab]), [role=tab] button").count()).toBe(0);
    // Un seul arrêt de tabulation pour la liste : l'onglet devant.
    expect(await page.locator('[role="tab"][tabindex="0"]').count()).toBe(1);
    await expect(page.locator('[role="tab"][tabindex="0"]')).toHaveAttribute("aria-selected", "true");
  });

  test("épingler et fermer ont des noms complets, et l'épingle dit son état", async ({ page }) => {
    await ouvrir(page, "cinq");
    const epingle = page.getByRole("button", { name: "Épingler l’onglet Studio", exact: true });
    await expect(epingle).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByRole("button", { name: "Fermer l’onglet Studio et arrêter", exact: true })).toBeVisible();
    const autre = page.getByRole("button", { name: "Épingler l’onglet Liste des tâches", exact: true });
    await expect(autre).toHaveAttribute("aria-pressed", "false");
    await expect(page.getByRole("button", { name: "Fermer l’onglet Liste des tâches", exact: true })).toBeVisible();
    // Le chat n'a ni épingle ni croix.
    expect(await page.getByRole("button", { name: /l’onglet Chat/ }).count()).toBe(0);
    // Les boutons sont des cibles de 24 px au moins.
    for (const bouton of await page.locator(".coque-outil").all()) {
      const boite = await bouton.boundingBox();
      expect(boite && Math.min(boite.width, boite.height)).toBeGreaterThanOrEqual(24);
    }
    for (const tab of await page.locator('[role="tab"]').all()) {
      const boite = await tab.boundingBox();
      expect(boite?.height).toBeGreaterThanOrEqual(24);
    }
  });

  test("chaque bouton tombe sur la fin de son onglet", async ({ page }) => {
    await ouvrir(page, "cinq");
    for (const titre of ["Studio", "Liste des tâches"]) {
      const tab = await onglet(page, titre).boundingBox();
      const croix = await page.getByRole("button", { name: new RegExp(`^Fermer l’onglet ${titre}`) }).boundingBox();
      expect(tab && croix && croix.x >= tab.x && croix.x + croix.width <= tab.x + tab.width + 0.5).toBe(true);
    }
  });

  // Un onglet change de largeur quand une alerte y arrive, quand il passe devant ou derrière, et
  // quand on l'épingle. La rangée doit suivre, sinon elle coupe le dernier onglet, et sa croix.
  test.describe("la rangée suit la largeur de ses onglets", () => {
    test.beforeEach(({ page }) => page.setViewportSize({ width: 1600, height: 800 }));

    /** La rangée finit juste après le dernier onglet, et le centre de ses boutons montrés est à eux. */
    const juste = (page: Page) =>
      expect
        .poll(() =>
          page.evaluate(() => {
            const rangee = document.querySelector(".coque-rangee")!.getBoundingClientRect();
            const onglet = [...document.querySelectorAll('[role="tab"]')].pop()!.getBoundingClientRect();
            const boutons = [...[...document.querySelectorAll(".coque-outils-de")].pop()!.querySelectorAll("button")];
            const caches = boutons.filter((bouton) => {
              // L'épingle d'un onglet au repos ne se montre qu'au survol.
              if (getComputedStyle(bouton).opacity === "0") return false;
              const b = bouton.getBoundingClientRect();
              const dessus = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2);
              return b.right > rangee.right || !dessus || !bouton.contains(dessus);
            });
            return { reste: Math.round(rangee.right - onglet.right), caches: caches.map((b) => b.getAttribute("aria-label")) };
          }),
        )
        // Le reste : la place du contour de focus.
        .toEqual({ reste: 4, caches: [] });

    test("une alerte arrive", async ({ page }) => {
      await ouvrir(page, "alerte");
      await expect(page.locator(".coque-alerte")).toBeVisible();
      await juste(page);
    });

    for (const scenario of ["tableau", "cinq"] as const) {
      test(`le dernier onglet arrive derrière le chat, passe devant, puis repasse derrière (${scenario})`, async ({ page }) => {
        await ouvrir(page, scenario);
        const dernier = page.locator('[role="tab"]').last();
        await expect(dernier).toHaveAttribute("aria-selected", "false");
        await juste(page);
        for (const devant of [true, false, true]) {
          await (devant ? dernier : onglet(page, "Chat")).click();
          await expect(dernier).toHaveAttribute("aria-selected", String(devant));
          await juste(page);
        }
      });
    }

    test("l'épingle est posée, puis retirée, sur un onglet derrière", async ({ page }) => {
      await ouvrir(page, "cinq");
      const epingle = page.getByRole("button", { name: "Épingler l’onglet Liste des tâches", exact: true });
      await onglet(page, "Liste des tâches").hover();
      for (const posee of [true, false]) {
        await epingle.click();
        await expect(epingle).toHaveAttribute("aria-pressed", String(posee));
        await juste(page);
      }
    });
  });

  test("l'épingle d'un onglet au repos ne se montre qu'au survol et au focus, sans rien déplacer", async ({ page }) => {
    await ouvrir(page, "cinq");
    const tab = onglet(page, "Liste des tâches");
    const epingle = page.getByRole("button", { name: "Épingler l’onglet Liste des tâches", exact: true });
    const avant = await tab.boundingBox();
    await expect(epingle).toHaveCSS("opacity", "0");
    await tab.hover();
    await expect(epingle).toHaveCSS("opacity", "1");
    expect(await tab.boundingBox()).toEqual(avant);
    // Épinglé, l'onglet garde son épingle visible, souris partie.
    await epingle.click();
    await onglet(page, "Chat").hover();
    await expect(epingle).toHaveAttribute("aria-pressed", "true");
    await expect(epingle).toHaveCSS("opacity", "1");
    expect(await annonce(page)).toContain("Onglet Liste des tâches épinglé");
  });
});

test.describe("clavier", () => {
  test("les flèches déplacent le focus sans changer d'onglet, Entrée l'active", async ({ page }) => {
    await ouvrir(page, "cinq");
    await onglet(page, "Studio").focus();
    await page.keyboard.press("ArrowRight");
    expect(await focus(page)).toBe("Notes de la réunion d’équipe du lundi, épinglé");
    expect(await onglets(page)).toEqual(["chat", "studio*", "notes-1", "notes-2", "notes-3"]);
    await page.keyboard.press("End");
    expect(await focus(page)).toBe("Liste des tâches");
    await page.keyboard.press("ArrowRight");
    expect(await focus(page)).toMatch(/^Chat/);
    await page.keyboard.press("ArrowLeft");
    expect(await focus(page)).toBe("Liste des tâches");
    await page.keyboard.press("Home");
    expect(await focus(page)).toMatch(/^Chat/);
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Enter");
    expect(await onglets(page)).toEqual(["chat", "studio", "notes-1*", "notes-2", "notes-3"]);
    await expect(page).toHaveTitle("Notes de la réunion d’équipe du lundi – Alpaga");
    // Le focus est resté dans la barre.
    expect(await focus(page)).toBe("Notes de la réunion d’équipe du lundi, épinglé");
  });

  test("Suppr ferme l'onglet qui a le focus, et le focus passe à son voisin de gauche", async ({ page }) => {
    await ouvrir(page, "cinq");
    await onglet(page, "Studio").focus();
    await page.keyboard.press("End");
    await page.keyboard.press("Delete");
    expect(await onglets(page)).toEqual(["chat", "studio*", "notes-1", "notes-2"]);
    expect(await focus(page)).toBe("Compte rendu du comité de pilotage, 3 nouveautés");
    expect(await annonce(page)).toContain("Onglet Liste des tâches fermé.");
    // L'onglet devant, fermé : son voisin de gauche le remplace, et ce que fermer entraînait est dit.
    await page.keyboard.press("Home");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Delete");
    expect(await onglets(page)).toEqual(["chat*", "notes-1", "notes-2"]);
    expect(await focus(page)).toMatch(/^Chat/);
    expect(await annonce(page)).toContain("Onglet Studio fermé, enregistrement arrêté.");
    // Le chat ne se ferme pas.
    await page.keyboard.press("Delete");
    expect(await onglets(page)).toEqual(["chat*", "notes-1", "notes-2"]);
  });

  test("Tab passe de l'onglet à ses deux boutons, puis entre dans la page ; elle rend le focus à la barre", async ({
    page,
    suivant,
    precedent,
  }) => {
    await ouvrir(page, "cinq");
    await onglet(page, "Studio").focus();
    await page.keyboard.press(suivant);
    expect(await focus(page)).toBe("Épingler l’onglet Studio");
    await page.keyboard.press(suivant);
    expect(await focus(page)).toBe("Fermer l’onglet Studio et arrêter");
    // Dernier arrêt de la barre : le focus entre dans la page de l'onglet, pas dans le chat recouvert.
    await page.keyboard.press(suivant);
    expect(await focus(page)).toBe("Arrêter dans la page");
    expect(await page.locator("#root").evaluate((el) => (el as HTMLElement).inert)).toBe(true);
    // Maj+Tab au début de la page : retour au dernier bouton de la barre.
    await page.keyboard.press(precedent);
    expect(await focus(page)).toBe("Fermer l’onglet Studio et arrêter");
    await page.keyboard.press(suivant);
    // Tab à la fin de la page : retour au premier arrêt de la barre.
    await page.keyboard.press(suivant);
    expect(await focus(page)).toBe("Studio, en cours, micro ouvert, épinglé");
    // Les boutons suivent l'onglet que les flèches ont atteint.
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press(suivant);
    expect(await focus(page)).toBe("Épingler l’onglet Notes de la réunion d’équipe du lundi");
  });

  test("les touches du menu de l'app : onglet suivant, précédent, aller à l'onglet n, fermer", async ({ page }) => {
    await ouvrir(page, "cinq");
    await page.keyboard.press("Control+Tab");
    expect(await onglets(page)).toEqual(["chat", "studio", "notes-1*", "notes-2", "notes-3"]);
    await page.keyboard.press("Control+Shift+Tab");
    await page.keyboard.press("Control+Shift+Tab");
    expect(await onglets(page)).toEqual(["chat*", "studio", "notes-1", "notes-2", "notes-3"]);
    await page.keyboard.press("Control+Shift+Tab");
    expect(await onglets(page)).toEqual(["chat", "studio", "notes-1", "notes-2", "notes-3*"]);
    await page.keyboard.press("Meta+2");
    expect(await onglets(page)).toEqual(["chat", "studio*", "notes-1", "notes-2", "notes-3"]);
    await page.keyboard.press("Meta+9");
    expect(await onglets(page)).toEqual(["chat", "studio*", "notes-1", "notes-2", "notes-3"]);
    await page.keyboard.press("Control+w");
    expect(await onglets(page)).toEqual(["chat*", "notes-1", "notes-2", "notes-3"]);
    // Le chat devant : ⌃W ne ferme rien, et le focus est dans la zone de saisie.
    await page.keyboard.press("Control+w");
    expect(await onglets(page)).toEqual(["chat*", "notes-1", "notes-2", "notes-3"]);
    await page.keyboard.press("Meta+1");
    expect(await onglets(page)).toEqual(["chat*", "notes-1", "notes-2", "notes-3"]);
  });
});

test.describe("fermer", () => {
  test("le dernier onglet emporte la barre, et la page redevient celle du chat", async ({ page }) => {
    await ouvrir(page, "studio");
    expect(await page.locator("#root").evaluate((el) => (el as HTMLElement).inert)).toBe(true);
    await expect(page).toHaveTitle("Studio – Alpaga");
    await page.getByRole("button", { name: "Fermer l’onglet Studio et arrêter", exact: true }).click();
    await expect(liste(page)).toHaveCount(0);
    // La barre reste montée et ne rend plus rien du tout.
    expect(await page.locator("#coque").evaluate((el) => el.innerHTML)).toBe("");
    await expect(page.locator("html")).not.toHaveClass(/coque-ouverte/);
    expect(await page.locator("#root").evaluate((el) => (el as HTMLElement).inert)).toBe(false);
    await expect(page).not.toHaveTitle("Studio – Alpaga");
    // Le focus revient là où l'on écrit, et la fermeture est annoncée par le chat.
    await expect(page.locator("textarea")).toBeFocused();
    expect(await annonce(page)).toContain("Onglet Studio fermé, enregistrement arrêté.");
  });

  test("fermer un onglet épinglé le ferme aussi", async ({ page }) => {
    await ouvrir(page, "epingle");
    await page.getByRole("button", { name: "Fermer l’onglet Studio", exact: true }).click();
    await expect(liste(page)).toHaveCount(0);
    expect(await page.locator("#coque").evaluate((el) => el.innerHTML)).toBe("");
  });

  test("arrêter dans la page d'un onglet épinglé le ramène à l'état vide, sans le fermer", async ({ page }) => {
    await ouvrir(page, "cinq");
    await page.getByRole("button", { name: "Arrêter dans la page" }).click();
    expect(await onglets(page)).toEqual(["chat", "studio*", "notes-1", "notes-2", "notes-3"]);
    await expect(onglet(page, "Studio")).toHaveAccessibleName("Studio, épinglé");
    const panneau = page.getByRole("tabpanel", { name: "Studio, épinglé" });
    await expect(panneau).toContainText("Aucune séance en cours.");
    await expect(panneau).toBeFocused();
    // Plus rien à arrêter : la croix ne le promet plus.
    await expect(page.getByRole("button", { name: "Fermer l’onglet Studio", exact: true })).toBeVisible();
    expect(await annonce(page)).toContain("Studio");
  });
});

test.describe("état vide", () => {
  test("un panneau relié à son onglet, où Tab entre", async ({ page, suivant }) => {
    await ouvrir(page, "epingle");
    const tab = onglet(page, "Studio");
    await expect(tab).toHaveAccessibleName("Studio, épinglé");
    const panneau = page.getByRole("tabpanel", { name: "Studio, épinglé" });
    await expect(panneau).toContainText("Aucune séance en cours.");
    expect(await tab.getAttribute("aria-controls")).toBe(await panneau.getAttribute("id"));
    expect(await panneau.getAttribute("aria-labelledby")).toBe(await tab.getAttribute("id"));
    // Aucune page chargée : pas de vue, pas d'action.
    expect(await page.locator(".coque-simulation").count()).toBe(0);
    expect(await panneau.getByRole("button").count()).toBe(0);
    await tab.focus();
    await page.keyboard.press(suivant);
    await page.keyboard.press(suivant);
    await page.keyboard.press(suivant);
    await expect(panneau).toBeFocused();
    expect(await page.locator("#root").evaluate((el) => (el as HTMLElement).inert)).toBe(true);
  });

  test("les actions proposées ont le même poids ; en choisir une ouvre la page dans l'onglet, resté épinglé", async ({
    page,
  }) => {
    await ouvrir(page, "seances");
    const panneau = page.getByRole("tabpanel");
    await expect(panneau).toContainText("Aucune séance ouverte. Deux séances sont prêtes.");
    const boutons = panneau.getByRole("button");
    await expect(boutons).toHaveText(["Ouvrir la séance Budget 2027", "Ouvrir la séance Accueil des arrivants"]);
    const classes = await boutons.evaluateAll((els) => els.map((el) => el.className));
    expect(new Set(classes).size).toBe(1);
    await boutons.first().click();
    await expect(page.getByRole("tabpanel")).toHaveCount(0);
    await expect(onglet(page, "Studio")).toHaveAccessibleName("Studio, en préparation, épinglé");
    await expect(page.locator(".coque-simulation")).toBeVisible();
  });

  test("la question posée avant d'entrer prend le focus, et Échap l'annule", async ({ page }) => {
    await ouvrir(page, "seances");
    const panneau = page.getByRole("tabpanel");
    await panneau.getByRole("button", { name: "Ouvrir la séance Accueil des arrivants" }).click();
    const question = panneau.getByRole("group", { name: "Avant de continuer" });
    await expect(question).toBeFocused();
    await expect(question.getByRole("alert")).toHaveText(
      "2 pistes sont illisibles\u00a0: vous ne les entendrez pas.",
    );
    await expect(question.getByRole("button")).toHaveText(["Ouvrir quand même", "Ne pas ouvrir"]);
    await page.keyboard.press("Escape");
    await expect(question).toHaveCount(0);
    await expect(panneau).toBeFocused();
    await expect(panneau.getByRole("button")).toHaveCount(2);
    // Prévenu, on peut entrer quand même.
    await panneau.getByRole("button", { name: "Ouvrir la séance Accueil des arrivants" }).click();
    await panneau.getByRole("button", { name: "Ouvrir quand même" }).click();
    await expect(page.locator(".coque-simulation")).toBeVisible();
  });
});

test.describe("ce que le chat et les onglets signalent", () => {
  test("le chat demande l'attention sous un onglet : une marque dite en mots, sans voler le focus", async ({
    page,
  }) => {
    await ouvrir(page, "attention");
    await page.getByRole("button", { name: "Arrêter dans la page" }).focus();
    await expect(onglet(page, "Chat")).toHaveAccessibleName(/^Chat, .*une demande vous attend$/);
    await expect(page.locator(".coque-marque")).toBeVisible();
    await expect(page.locator(".coque-annonce")).toHaveText("Chat\u00a0: une demande vous attend.");
    // Le focus n'a pas bougé, et l'onglet est resté devant.
    expect(await focus(page)).toBe("Arrêter dans la page");
    expect(await onglets(page)).toEqual(["chat", "studio*"]);
    // La marque tombe quand le chat revient devant.
    await onglet(page, "Chat").click();
    await expect(page.locator(".coque-marque")).toHaveCount(0);
    await expect(onglet(page, "Chat")).not.toHaveAccessibleName(/une demande vous attend/);
  });

  test("une piste muette se voit dans l'onglet, avec son signe et son texte, et s'annonce une fois", async ({
    page,
  }) => {
    await ouvrir(page, "alerte");
    const alerte = page.locator(".coque-alerte");
    await expect(alerte).toHaveText("une piste muette");
    await expect(alerte.locator("svg")).toBeVisible();
    await expect(onglet(page, "Studio")).toHaveAccessibleName("Studio, en cours, micro ouvert, une piste muette");
    await expect(page.locator(".coque-annonce")).toHaveText("Onglet Studio\u00a0: une piste muette.");
    // Le texte de l'alerte ne s'écrit pas deux fois dans l'onglet.
    await expect(onglet(page, "Studio").locator(".coque-detail")).toHaveText("en cours, micro ouvert");
  });
});

/** Passe d'un onglet au suivant jusqu'au dernier, et rend ceux qui ne sont pas venus à l'écran. */
async function horsDeVue(page: Page): Promise<string[]> {
  const manquants: string[] = [];
  const count = await page.locator('[role="tab"]').count();
  await onglet(page, "Chat").focus();
  for (let i = 1; i < count; i++) {
    await page.keyboard.press("ArrowRight");
    const ici = page.locator('[role="tab"]:focus');
    if (!(await aLEcran(page, ici))) manquants.push((await ici.getAttribute("aria-label")) ?? "?");
    // Le chat reste collé à gauche, visible.
    if (!(await aLEcran(page, onglet(page, "Chat")))) manquants.push("Chat");
  }
  return manquants;
}

test.describe("beaucoup d'onglets", () => {
  test("douze onglets à 960 px : la barre défile, le chat reste visible, tout s'atteint", async ({ page }) => {
    await page.setViewportSize({ width: 960, height: 700 });
    await ouvrir(page, "douze");
    expect(await page.locator('[role="tab"]').count()).toBe(12);
    // L'onglet devant est venu à l'écran, sans que personne le lui demande.
    expect(await aLEcran(page, page.locator('[role="tab"][aria-selected="true"]'))).toBe(true);
    expect(await aLEcran(page, onglet(page, "Chat"))).toBe(true);
    expect(await horsDeVue(page)).toEqual([]);
    // Le titre se tronque, son nom entier reste dit et dans l'infobulle.
    const long = onglet(page, "Suivi des demandes des agents du service");
    await expect(long).toHaveAttribute("title", "Suivi des demandes des agents du service");
    const titre = long.locator(".coque-titre");
    expect(await titre.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
  });

  test("deux boutons font défiler la barre à la souris, et disent où il reste des onglets", async ({ page }) => {
    // Sans animation : le défilement est fait quand le clic rend la main.
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.setViewportSize({ width: 960, height: 700 });
    await ouvrir(page, "douze");
    const avant = page.getByRole("button", { name: "Onglets précédents" });
    const apres = page.getByRole("button", { name: "Onglets suivants" });
    await expect(apres).toBeVisible();
    const rangee = page.locator(".coque-rangee");
    await onglet(page, "Chat").focus();
    await page.keyboard.press("ArrowRight");
    await expect.poll(() => rangee.evaluate((el) => el.scrollLeft)).toBe(0);
    await expect(avant).toBeDisabled();
    await apres.click();
    await expect.poll(() => rangee.evaluate((el) => el.scrollLeft)).toBeGreaterThan(100);
    await expect(avant).toBeEnabled();
    // Jusqu'au bout : « suivants » s'éteint, le dernier onglet est là.
    for (let i = 0; i < 8 && (await apres.isEnabled()); i++) {
      await apres.click({ timeout: 1000 }).catch(() => undefined);
      // Le bouton s'éteint au rendu suivant, une fois le bout atteint.
      await page.waitForTimeout(100);
    }
    await expect(apres).toBeDisabled();
    expect(await aLEcran(page, page.locator('[role="tab"]').last())).toBe(true);
    expect(await aLEcran(page, onglet(page, "Chat"))).toBe(true);
    // La molette fait défiler aussi.
    const auBout = await rangee.evaluate((el) => el.scrollLeft);
    await rangee.hover();
    await page.mouse.wheel(0, -600);
    await expect.poll(() => rangee.evaluate((el) => el.scrollLeft)).toBeLessThan(auBout - 300);
    await expect(apres).toBeEnabled();
  });

  test("à 200 % de zoom, rien ne devient inatteignable", async ({ page }) => {
    // Le texte agrandi à 200 % dans une fenêtre de 960 px : la page n'en a plus que 480.
    await page.setViewportSize({ width: 480, height: 400 });
    await ouvrir(page, "douze");
    expect(await horsDeVue(page)).toEqual([]);
    await ouvrir(page, "cinq");
    expect(await horsDeVue(page)).toEqual([]);
    // Les deux boutons d'un onglet viennent à l'écran avec lui, un instant après le focus.
    await onglet(page, "Studio").focus();
    await expect.poll(() => aLEcran(page, onglet(page, "Studio"))).toBe(true);
    await expect.poll(() => aLEcran(page, page.getByRole("button", { name: /^Fermer l’onglet Studio/ }))).toBe(true);
    await expect.poll(() => aLEcran(page, page.getByRole("button", { name: "Épingler l’onglet Studio", exact: true }))).toBe(true);
  });
});

test("la place des boutons de la fenêtre n'est gardée que sur Mac", async ({ page }) => {
  const depart = () => onglet(page, "Chat").evaluate((tab) => tab.getBoundingClientRect().left);
  await ouvrir(page, "studio");
  expect(await depart()).toBeGreaterThanOrEqual(84);
  // Sans `?mac` : la fenêtre a sa barre de titre, comme sous Windows.
  await page.goto("/?onglets=studio");
  await expect(liste(page)).toBeVisible();
  expect(await depart()).toBeLessThan(24);
});

test.describe("sans onglet", () => {
  test("sans la simulation, la barre n'est ni montée ni chargée : la page est celle du chat", async ({ page }) => {
    const charges: string[] = [];
    page.on("request", (demande) => void charges.push(new URL(demande.url()).pathname));
    await page.goto("/?mac");
    await expect(page.locator("main .msg[data-id]").first()).toBeVisible();
    expect(await page.locator("#coque").count()).toBe(0);
    await expect(page.locator("html")).not.toHaveClass(/coque-ouverte/);
    expect(await page.getByRole("tablist", { name: "Onglets d’Alpaga" }).count()).toBe(0);
    const morceaux = () => charges.filter((chemin) => /\/Coque-[^/]*\.(js|css)$/.test(chemin)).length;
    expect(morceaux()).toBe(0);
    // Le même relevé voit bien son code quand la barre est là.
    await ouvrir(page, "studio");
    expect(morceaux()).toBeGreaterThan(0);
  });
});

test.describe("un onglet qui s'ouvre seul", () => {
  test("l'onglet arrive vide, le chat devant ; son action ouvre la page", async ({ page }) => {
    await ouvrir(page, "tableau");
    expect(await onglets(page)).toEqual(["chat*", "tableau"]);
    await onglet(page, "Tableau").click();
    const vide = page.getByRole("tabpanel", { name: "Tableau" });
    await expect(vide).toContainText("Le tableau n’est pas ouvert.");
    await vide.getByRole("button", { name: "Ouvrir le tableau" }).click();
    await expect(page.getByRole("tabpanel")).toHaveCount(0);
    expect(await onglets(page)).toEqual(["chat", "tableau*"]);
    await page.getByRole("button", { name: "Fermer l’onglet Tableau", exact: true }).click();
    await expect(liste(page)).toHaveCount(0);
  });

  test("la page ne s'est pas ouverte : l'onglet dit pourquoi, et on peut réessayer", async ({ page }) => {
    await ouvrir(page, "echec");
    const vide = page.getByRole("tabpanel", { name: "Tableau" });
    await expect(vide.getByRole("alert")).toHaveText("L’onglet ne s’est pas ouvert : il demande une version plus récente.");
    await vide.getByRole("button", { name: "Ouvrir le tableau" }).click();
    await expect(page.getByRole("tabpanel")).toHaveCount(0);
  });

  test("à côté d'un autre onglet, chacun garde son nom, son icône et ce que fermer entraîne", async ({ page }) => {
    await ouvrir(page, "deux");
    await expect(page.getByRole("tab")).toHaveCount(3);
    await expect(onglet(page, "Tableau")).toHaveAccessibleName("Tableau");
    await expect(page.getByRole("button", { name: "Fermer l’onglet Tableau", exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "Fermer l’onglet Studio et arrêter", exact: true })).toBeVisible();
    await page.keyboard.press("Meta+2");
    expect(await onglets(page)).toEqual(["chat", "studio*", "tableau"]);
    await page.keyboard.press("Meta+3");
    await expect(page).toHaveTitle("Tableau – Alpaga");
  });
});
