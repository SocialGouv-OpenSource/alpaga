// La page du PARC, dans un vrai moteur de navigateur, avec le jeu inventé. Elle est servie
// comme la coque la sert : ses fichiers, `parc.json` écrit pour elle, et la même politique de
// contenu. Le script de la coque qui rend le focus à la barre est posé avant elle.

import { type Browser, type Page } from "@playwright/test";
import { contraste, expect, focus, test } from "./outils";
import { DEMO, GRAND_MUR, QUATRE_PAGES, accorder, champ, commander, direLaTaille, etat, ouvrirParc, panneau, recus, tuile, viser } from "./parc-page";

test("le mur : chaque tuile dit produit, département et phase ; rien n'est demandé ailleurs", async ({ page }) => {
  const { ailleurs, erreurs } = await ouvrirParc(page);
  expect(await page.locator("#mur .tuile").count()).toBe(32);
  await expect(page.locator("#accueil")).toHaveText("32 produits");
  await expect(tuile(page, "Phare")).toHaveAccessibleName(/^Phare, département Littoral, \S/);
  await expect(page.locator("#mur").getByRole("group", { name: "Rivière, 7 produits" })).toBeAttached();
  // La couleur ne dit pas seule le département : son nom est écrit en tête de ses tuiles.
  await expect(page.locator(".repere")).toHaveText(["Forêt8", "Rivière7", "Montagne6", "Littoral6", "Prairie5"]);
  await page.waitForTimeout(200);
  expect([ailleurs, erreurs]).toEqual([[], []]);
});

test("au clavier : du mur à la fiche et retour, le focus revient à sa tuile", async ({ page, suivant }) => {
  await ouvrirParc(page);
  await tuile(page, "Clairière").focus();
  await page.keyboard.press(suivant);
  await expect(tuile(page, "Sous-bois")).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(tuile(page, "Lisière")).toBeFocused();
  await page.keyboard.press("ArrowDown");
  const dessous = await focus(page);
  expect(dessous).not.toMatch(/^Lisière/);
  await page.keyboard.press("ArrowUp");
  await expect(tuile(page, "Lisière")).toBeFocused();
  await page.keyboard.press("Enter");
  // La fiche reçoit le focus, avec son nom et ses faits.
  await expect(panneau(page)).toBeFocused();
  await expect(panneau(page)).toHaveAccessibleName("Lisière");
  await expect(panneau(page)).toHaveAccessibleDescription(/Département Forêt .*Cycle de vie .*Utilisateurs par an/);
  expect(await page.locator("#mur").evaluate((el) => (el as HTMLElement).inert)).toBe(true);
  await page.keyboard.press("ArrowRight");
  await expect(panneau(page)).toHaveAccessibleName("Canopée");
  await page.keyboard.press("Escape");
  await expect(tuile(page, "Lisière")).toBeFocused();
  await expect(page.locator("#voile")).toBeHidden();
});

test("un département, un numéro, une fiche : Échap remonte d'un niveau à la fois", async ({ page }) => {
  await ouvrirParc(page);
  const filtre = page.getByRole("navigation", { name: "Départements" }).getByRole("button", { name: "Rivière, 7 produits" });
  await filtre.click();
  await expect(filtre).toHaveAttribute("aria-pressed", "true");
  await expect(panneau(page)).toHaveAccessibleName("Rivière");
  await expect(panneau(page).getByRole("listitem")).toHaveCount(7);
  await page.keyboard.press("2");
  await expect(panneau(page)).toHaveAccessibleName("Méandre");
  await expect(panneau(page)).toContainText("Produit 2 sur 7");
  await page.keyboard.press("Escape");
  await expect(panneau(page)).toHaveAccessibleName("Rivière");
  await page.keyboard.press("Escape");
  await expect(page.locator("#voile")).toBeHidden();
});

test("le champ de commande garde le focus, et l'état dit le résultat", async ({ page }) => {
  await ouvrirParc(page);
  await page.keyboard.press("/");
  await expect(champ(page)).toBeFocused();
  await commander(page, "zoome sur le phare");
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  await expect(etat(page)).toHaveText(/^Fiche ouverte\s?: Phare, département Littoral/);
  await expect(champ(page)).toBeFocused();
  // La commande suivante s'écrit sans rien chercher.
  await page.keyboard.type("dézoome");
  await page.keyboard.press("Enter");
  await expect(page.locator("#voile")).toBeHidden();
  await commander(page, "écorce");
  await expect(panneau(page)).toHaveAccessibleName(/Quel produit ouvrir/);
  await commander(page, "la deuxième");
  await expect(panneau(page)).toHaveAccessibleName("Écorce v3");
  await commander(page, "quelque chose d’autre");
  await expect(etat(page)).toHaveText(/^Aucun résultat/);
  await commander(page, "retour au mur");
  await expect(page.locator("#voile")).toBeHidden();
});

test("l'aide est une vraie boîte de dialogue", async ({ page }) => {
  await ouvrirParc(page);
  const aide = page.getByRole("button", { name: "Aide et exemples" });
  await aide.focus();
  await page.keyboard.press("Enter");
  const guide = page.getByRole("dialog", { name: "Parcourir le mur" });
  await expect(guide).toBeVisible();
  expect(await guide.evaluate((el) => el.matches(":modal") && el.contains(document.activeElement))).toBe(true);
  await page.keyboard.press("Escape");
  await expect(guide).toBeHidden();
  await expect(aide).toBeFocused();
  await aide.click();
  await guide.getByRole("button", { name: "Zoome sur Clairière" }).click();
  await expect(guide).toBeHidden();
  await expect(panneau(page)).toHaveAccessibleName("Clairière");
});

for (const mouvement of ["no-preference", "reduce"] as const) {
  const quoi = mouvement === "reduce" ? "animations réduites" : "avec les animations";
  test(`« Suivant » répété sans attendre, ${quoi} : un pas par clic, au même endroit`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 960 });
    await page.emulateMedia({ reducedMotion: mouvement });
    const cliquer = async ([x, y]: readonly [number, number]) => {
      for (let i = 0; i < 4; i++) {
        await page.mouse.click(x, y);
        await page.waitForTimeout(90);
      }
    };
    const rang = panneau(page).locator(".pages span");
    await ouvrirParc(page);
    await tuile(page, "Méandre").click();
    await expect(rang).toHaveText("Produit 10 sur 32");
    await cliquer(await viser(page, "Suivant"));
    await expect(rang).toHaveText("Produit 14 sur 32");

    // Les pages d'un département : la dernière, plus courte, ne déplace pas le bouton.
    await ouvrirParc(page, QUATRE_PAGES);
    await page.locator("#departements button").first().click();
    const suivant = await viser(page, "Suivant");
    await cliquer([suivant[0], suivant[1]]);
    await expect(rang).toHaveText("Page 1 sur 4");
    await page.keyboard.press("ArrowLeft");
    await expect(rang).toHaveText("Page 4 sur 4");
    expect((await viser(page, "Suivant"))[1]).toBeCloseTo(suivant[1], 0);
  });

  test(`deux appuis rapides, ${quoi} : le second ne touche rien`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 960 });
    await page.emulateMedia({ reducedMotion: mouvement });
    await ouvrirParc(page);
    // Sur une tuile : sa fiche s'ouvre, et reste.
    await tuile(page, "Méandre").dblclick({ delay: 40 });
    await viser(page, "Suivant");
    await expect(panneau(page)).toHaveAccessibleName("Méandre");
    await expect(page.locator("#voile")).toBeVisible();
    // Sur la croix : la fiche se ferme, sans ouvrir la tuile qui est dessous.
    await page.mouse.dblclick(...(await viser(page, /Remonter/)), { delay: 40 });
    await page.waitForTimeout(600);
    await expect(page.locator("#voile")).toBeHidden();
  });

  // À ces tailles, la fiche et la liste se recouvrent autrement : le second appui tombait sur
  // « Précédent », ou sur un autre produit de la liste.
  for (const [width, height] of [[1280, 760], [1920, 960]] as const)
    test(`deux appuis rapides entre la liste et la fiche à ${width} × ${height}, ${quoi}`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      await page.emulateMedia({ reducedMotion: mouvement });
      await ouvrirParc(page);
      const departement = DEMO.find((p) => p.nom === "Écorce v3")!.departement;
      await page.locator("#departements button", { hasText: departement }).click();
      // La liste entière : chaque produit ouvre sa fiche, qui reste ; la croix ramène à la liste.
      const noms = await page.locator(".option strong").allTextContents();
      expect(noms).toContain("Écorce v3");
      for (const [n, nom] of noms.entries()) {
        await viser(page, /Remonter/);
        await page.locator(".option").nth(n).dblclick({ delay: 40 });
        await viser(page, /Remonter/);
        await expect(panneau(page).locator("h2")).toHaveText(nom.replaceAll("\u00ad", ""));
        await page.mouse.dblclick(...(await viser(page, /Remonter/)), { delay: 40 });
        await viser(page, /Remonter/);
        await expect(panneau(page), nom).toHaveAccessibleName(departement);
      }
    });
}

test("balayage : au doigt ou à la souris, et à deux doigts sur le pavé tactile, un pas par geste", async ({ page }) => {
  await ouvrirParc(page);
  await commander(page, "Rivière");
  await commander(page, "1");
  await expect(panneau(page)).toHaveAccessibleName("Gué");
  const boite = (await panneau(page).boundingBox())!;
  const [x, y] = [boite.x + boite.width / 2, boite.y + 30];
  await page.mouse.move(x + 100, y);
  await page.mouse.down();
  await page.mouse.move(x - 60, y, { steps: 4 });
  await page.mouse.up();
  await expect(panneau(page)).toHaveAccessibleName("Méandre");
  // Un geste du pavé tactile : beaucoup de petits coups, puis l'élan. Un seul pas, même quand la page,
  // occupée, reçoit la fin du geste en retard. Les coups partent de la page : l'outil d'essai, lui,
  // attend une image avant chacun, et une machine lente en ferait plusieurs gestes.
  const geste = (retard: number) =>
    page.evaluate(
      async ([x, y, retard]) => {
        const debut = performance.now();
        for (let i = 0; i < 12; i++) {
          if (i === 6) await new Promise((suite) => setTimeout(suite, retard));
          const coup = new WheelEvent("wheel", { deltaX: 30, bubbles: true, cancelable: true });
          Object.defineProperty(coup, "timeStamp", { value: debut + i });
          document.elementFromPoint(x, y)!.dispatchEvent(coup);
        }
      },
      [x, y, retard] as const,
    );
  await geste(0);
  await expect(panneau(page)).toHaveAccessibleName("Passerelle");
  await page.waitForTimeout(300);
  await geste(300);
  await expect(panneau(page)).toHaveAccessibleName("Écluse");
  await page.waitForTimeout(300);
  await page.mouse.wheel(-90, 0);
  await expect(panneau(page)).toHaveAccessibleName("Passerelle");
});

test("aux deux bouts de la page, Tab rend le focus à la barre ; pas depuis l'aide", async ({ page, suivant, precedent }) => {
  await ouvrirParc(page);
  const recu = () => page.evaluate(() => (window as unknown as { recu: string[] }).recu.map((m) => JSON.parse(m).contenu));
  await page.locator("#accueil").focus();
  await page.keyboard.press(precedent);
  expect(await recu()).toEqual(["debut"]);
  await page.getByRole("button", { name: "Valider" }).focus();
  await page.keyboard.press(suivant);
  expect(await recu()).toEqual(["debut", "fin"]);
  await page.getByRole("button", { name: "Aide et exemples" }).click();
  for (let i = 0; i < 14; i++) await page.keyboard.press(suivant);
  expect(await recu()).toEqual(["debut", "fin"]);
});

test("plein écran : demandé sur un geste, quitté par le bouton ou par Échap depuis le mur", async ({ page, suivant }) => {
  // Sans animation : une fiche qui s'ouvre se mesure à sa taille finale.
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 1920, height: 1080 });
  await ouvrirParc(page, GRAND_MUR);
  expect(await recus(page)).toEqual([]);
  await page.getByRole("button", { name: "Plein écran" }).click();
  expect(await recus(page)).toEqual(["plein-ecran"]);
  // La page ne le croit pas tant que la coque ne l'a pas dit.
  await expect(page.locator("html")).not.toHaveAttribute("data-plein");
  await accorder(page, true);
  const quitter = page.getByRole("button", { name: "Quitter le plein écran" });
  await expect(quitter).toBeInViewport();
  // Au toucher : 44 px au moins, partout, fiche et liste comprises.
  const petites = () =>
    page.locator("button:visible").evaluateAll((els) => els.filter((el) => Math.min(el.getBoundingClientRect().width, el.getBoundingClientRect().height) < 43.9).map((el) => el.textContent));
  expect(await petites()).toEqual([]);
  await page.locator("#departements button").first().click();
  expect(await petites()).toEqual([]);
  // Échap remonte d'abord ; au mur seulement, il quitte le plein écran.
  await page.keyboard.press("2");
  for (let i = 0; i < 2; i++) await page.keyboard.press("Escape");
  await expect(page.locator("#voile")).toBeHidden();
  expect(await recus(page)).toEqual(["plein-ecran"]);
  await page.keyboard.press("Escape");
  expect(await recus(page)).toEqual(["plein-ecran", "fin-plein-ecran"]);
  // La barre n'est pas là pour recevoir le focus : il tourne dans la page.
  await page.getByRole("button", { name: "Valider" }).focus();
  await page.keyboard.press(suivant);
  await expect(page.locator("#accueil")).toBeFocused();
  expect(await recus(page)).toHaveLength(2);
  await accorder(page, false);
  await expect(page.getByRole("button", { name: "Plein écran", exact: true })).toBeVisible();
});

const INVENTE = "aucun fichier parc.json sur ce poste";
const REFUSE = "le fichier parc.json de ce poste est refusé (produit n° 2 non valide)";

for (const [quoi, raison] of [["sans fichier", INVENTE], ["fichier refusé", REFUSE]] as const)
  test(`produits inventés, ${quoi} : le bandeau dit pourquoi, reste partout et ne se ferme pas`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await ouvrirParc(page, { ...GRAND_MUR, demonstration: raison });
    const bandeau = page.locator("#demonstration");
    const la = async (ou: string) => {
      await expect(bandeau, ou).toBeInViewport({ ratio: 1 });
      await expect(bandeau, ou).toHaveText(`Données de démonstration\u00a0: ${raison}.`);
      // Ni bouton, ni lien pour l'enlever, et rien ne passe devant.
      await expect(bandeau.locator("button, a, input"), ou).toHaveCount(0);
      const devant = await bandeau.evaluate((el) => {
        const { left, top, width, height } = el.getBoundingClientRect();
        return el.contains(document.elementFromPoint(left + width / 2, top + height / 2));
      });
      expect(devant, ou).toBe(true);
    };
    await la("le mur");
    await page.keyboard.press("Escape");
    await la("après Échap sur le mur");
    await page.locator("#departements button").first().click();
    await la("une liste");
    await page.locator(".option").first().click();
    await la("une fiche");
    await accorder(page, true);
    await la("une fiche en plein écran");
    for (let i = 0; i < 2; i++) await page.keyboard.press("Escape");
    await expect(page.locator("#voile")).toBeHidden();
    await la("le mur en plein écran");
    await page.locator(".tuile").last().focus();
    await la("le bas du mur en plein écran");
    await accorder(page, false);
    await la("de retour dans la fenêtre");
    expect(await contraste(bandeau)).toBeGreaterThanOrEqual(4.5);
  });

test("les produits du poste : aucun bandeau, plein écran compris", async ({ page }) => {
  await ouvrirParc(page, { ...GRAND_MUR, demonstration: null });
  await expect(page.locator("#demonstration")).toBeHidden();
  await expect(page.locator("#source")).toHaveText("Inventé · hier");
  await accorder(page, true);
  await expect(page.locator("#demonstration")).toBeHidden();
});

test("la page ne demande rien au moteur, hors le focus et le plein écran", async ({ page }) => {
  await ouvrirParc(page);
  await tuile(page, "Phare").click();
  await page.keyboard.press("Escape");
  await commander(page, "en cadrage");
  await commander(page, "retour au mur");
  await page.getByRole("button", { name: "Aide et exemples" }).click();
  await page.keyboard.press("Escape");
  expect(await recus(page)).toEqual([]);
});

/** Recharge la page, comme la coque le fait sous Windows pour couper le micro. */
async function recharger(page: Page) {
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-pret", "oui");
}
/** Ce qui se voit et ce qui a le focus, animations finies. */
const vue = (page: Page) =>
  page.evaluate(async () => {
    // Deux images : ce qui suit la taille de la scène a répondu.
    for (let i = 0; i < 2; i++) await new Promise((suite) => requestAnimationFrame(suite));
    await Promise.all(document.getAnimations().map((a) => a.finished.catch(() => {})));
    const ici = document.activeElement as HTMLElement;
    // Chaque élément, ses attributs dans un ordre fixe, et son texte.
    const lire = (id: string) =>
      [document.getElementById(id)!, ...document.querySelectorAll(`#${id} *`)].map((el) =>
        [el.tagName, ...[...el.attributes].filter((a) => a.value || !["class", "style"].includes(a.name)).map((a) => `${a.name}=${a.value}`).sort(), el.children.length ? "" : el.textContent].join(" "),
      );
    return {
      mur: lire("mur"),
      panneau: lire("panneau"),
      voile: [document.getElementById("voile")!.hidden, document.getElementById("voile")!.inert],
      filtres: lire("departements"),
      focus: [ici.tagName, ici.id, ici.getAttribute("aria-label") ?? "", ici.textContent],
      champ: (document.getElementById("commande") as HTMLInputElement).value,
      plein: document.documentElement.hasAttribute("data-plein"),
      defile: [document.getElementById("mur")!.scrollTop, document.getElementById("panneau")!.scrollTop],
    };
  });

test("la voix : ouverte par la coque, coupée par elle, et rien ne part sans geste", async ({ page, browserName }) => {
  test.skip(browserName === "chromium", "Playwright n'y sert pas le module du processeur de son ; l'app Mac est dans WebKit");
  await page.addInitScript(() => {
    // Un micro simulé : une piste muette, dont on suit l'arrêt.
    const ouvrir = async () => {
      const piste = new AudioContext().createMediaStreamDestination().stream.getAudioTracks()[0];
      Object.assign(window, { piste });
      return new MediaStream([piste]);
    };
    Object.defineProperty(navigator, "mediaDevices", { value: { getUserMedia: ouvrir } });
  });
  await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix: true });
  const micro = page.locator("#micro");
  const moteur = (detail: object) => page.evaluate((d) => window.dispatchEvent(new CustomEvent("alpaga-voix", { detail: d })), detail);
  await expect(micro).toHaveText("Parler");
  expect(await recus(page)).toEqual([]);
  // Refusé : la raison se lit, et rien n'est ouvert.
  await micro.click();
  expect(await recus(page)).toEqual(["ouvrir"]);
  await moteur({ etat: "refus", raison: "Un autre onglet se sert du micro." });
  await expect(etat(page)).toHaveText("Un autre onglet se sert du micro.");
  await expect(micro).toHaveAttribute("aria-pressed", "false");
  // Accordé : le signe se voit, fiche ouverte comprise.
  await micro.click();
  await moteur({ etat: "pret" });
  await expect(micro).toHaveText("Micro ouvert, couper");
  await moteur({ etat: "texte", rang: 1, texte: "Zoome sur Phare." });
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  await expect(etat(page)).toContainText("Entendu «\u00a0Zoome sur Phare.\u00a0»");
  await expect(micro).toBeInViewport();
  expect((await recus(page)).at(-1)).toBe("compris");
  // Une conversation n'efface rien ; un nom mal écrit demande une seconde lecture.
  const avant = (await recus(page)).length;
  await moteur({ etat: "texte", rang: 2, texte: "Je te rappelle dans cinq minutes, promis." });
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  expect(await recus(page)).toHaveLength(avant);
  await moteur({ etat: "texte", rang: 3, texte: "Zoom sur, Bel vais d’air" });
  const rangs = (await recus(page)).at(-1).split(",").map(Number);
  expect(rangs.map((i: number) => DEMO[i].nom)).toContain("Belvédère");
  await moteur({ etat: "texte", rang: 3, texte: "Zoome sur Belvédère", seconde: true });
  await expect(panneau(page)).toHaveAccessibleName("Belvédère");
  // La coque coupe : la page le dit, et ne tient plus rien.
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre", ecoute: (await ecoutes(page)).filter(([dit]) => dit === "ouvrir").at(-1)![1] });
  await expect(micro).toHaveText("Parler");
  await expect(etat(page)).toHaveText(/^Micro coupé\s?: trois minutes sans ordre\.$/);
  expect(await page.evaluate(() => (window as unknown as { piste: MediaStreamTrack }).piste.readyState)).toBe("ended");
  // Un texte arrivé après la coupure est oublié.
  await moteur({ etat: "texte", rang: 4, texte: "Retour au mur" });
  await expect(panneau(page)).toHaveAccessibleName("Belvédère");
});

test("rechargée, la page revient où elle était, sans que rien ne bouge", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 600 });
  const { erreurs } = await ouvrirParc(page, GRAND_MUR);
  const pareil = async (quoi: string) => {
    const avant = await vue(page);
    await recharger(page);
    expect(await page.evaluate(() => document.getAnimations().length), `${quoi} : aucune animation`).toBe(0);
    expect(await vue(page), quoi).toEqual(avant);
  };
  await page.locator(".tuile").nth(130).focus();
  await pareil("le mur, défilé, une tuile au focus");
  await page.keyboard.press("Enter");
  await pareil("une fiche ouverte depuis le mur");
  // Le chemin du retour est gardé : la tuile d'où l'on était parti.
  await page.keyboard.press("Escape");
  await expect(page.locator(".tuile").nth(130)).toBeFocused();
  await page.locator("#departements button").nth(2).click();
  await page.getByRole("button", { name: "Suivant" }).click();
  await page.getByRole("button", { name: "Suivant" }).focus();
  await pareil("la deuxième page d'un département");
  await page.locator(".option").nth(3).click();
  await pareil("une fiche dans un département");
  await page.keyboard.press("Escape");
  await expect(panneau(page)).toContainText("Page 2 sur 4");
  await commander(page, "en cadrage");
  await champ(page).fill("zoome sur gué");
  await champ(page).evaluate((el) => (el as HTMLInputElement).setSelectionRange(3, 8));
  await pareil("une liste par phase, une commande en cours");
  expect(await champ(page).evaluate((el) => [(el as HTMLInputElement).selectionStart, (el as HTMLInputElement).selectionEnd])).toEqual([3, 8]);
  await accorder(page, true);
  await pareil("le plein écran");
  // La coque le redit : rien ne change. Puis elle le retire.
  await accorder(page, true);
  await expect(page.locator("html")).toHaveAttribute("data-plein");
  await accorder(page, false);
  await expect(page.locator("html")).not.toHaveAttribute("data-plein");
  await page.getByRole("button", { name: "Aide et exemples" }).click();
  await recharger(page);
  await expect(page.getByRole("dialog", { name: "Parcourir le mur" })).toBeVisible();
  expect(erreurs).toEqual([]);
});

test("rechargée sur une page plus courte, ses boutons restent sous la main", async ({ page }) => {
  await ouvrirParc(page, QUATRE_PAGES);
  await page.locator("#departements button").first().click();
  for (let i = 0; i < 3; i++) await page.getByRole("button", { name: "Suivant" }).click();
  await expect(panneau(page)).toContainText("Page 4 sur 4");
  const place = await viser(page, "Précédent");
  expect(await panneau(page).evaluate((el) => parseFloat(el.style.translate.split(" ")[1] ?? "0"))).toBeGreaterThan(20);
  await recharger(page);
  await expect(panneau(page)).toContainText("Page 4 sur 4");
  expect(await viser(page, "Précédent")).toEqual(place);
  // Une autre taille de fenêtre le remet à sa place ordinaire.
  await page.setViewportSize({ width: 1100, height: 700 });
  await expect.poll(() => panneau(page).evaluate((el) => el.style.translate)).toBe("");
});

test("rechargée, une place illisible ou un produit disparu ramène au mur, sans erreur", async ({ page }) => {
  let produits = DEMO;
  const { erreurs } = await ouvrirParc(page, () => ({ ...GRAND_MUR, produits }));
  await tuile(page, "Phare").click();
  produits = DEMO.filter((p) => p.nom !== "Phare");
  await recharger(page);
  await expect(page.locator("#accueil")).toHaveText("31 produits");
  await expect(page.locator("#voile")).toBeHidden();
  for (const place of ["{", "null", "3", "{}", '{"commande":["a",0,0],"groupe":{"produits":3}}', '{"commande":["a",0,0],"page":"x","defile":null,"fiche":7}']) {
    // Posée après l'adieu de la page d'avant, qui écrit la sienne.
    await page.evaluate((texte) => window.addEventListener("pagehide", () => sessionStorage.setItem("parc-place", texte)), place);
    await recharger(page);
    await expect(page.locator("#voile"), place).toBeHidden();
    expect(await page.locator("#mur").evaluate((el) => (el as HTMLElement).inert), place).toBe(false);
    expect(await page.evaluate(() => sessionStorage.length)).toBe(0);
  }
  expect(erreurs).toEqual([]);
});

/** Un micro simulé, et la liste de ce qu'un lecteur d'écran annoncerait. */
async function simulerLeMicro(page: Page) {
  await page.addInitScript(() => {
    // Le processeur de son n'est pas le sujet, et Playwright ne sert pas son module dans
    // Chromium, le moteur de Windows : un nœud ordinaire tient sa place.
    AudioWorklet.prototype.addModule = async () => {};
    Object.assign(window, { AudioWorkletNode: function (son: AudioContext) { return Object.assign(son.createGain(), { port: {} }); } });
    Object.defineProperty(navigator, "mediaDevices", {
      value: { getUserMedia: async () => new AudioContext().createMediaStreamDestination().stream },
    });
    // Ce qu'un lecteur d'écran annoncerait : chaque texte posé dans l'état.
    const dits: string[] = [];
    Object.assign(window, { dits });
    document.addEventListener("DOMContentLoaded", () =>
      new MutationObserver(() => dits.push(document.getElementById("etat")!.textContent!)).observe(document.getElementById("etat")!, { childList: true, characterData: true, subtree: true }),
    );
  });
}
/** Ce que la coque dit à la page. Elle rend à chaque coupure le numéro de l'écoute coupée. */
const moteurDe = (page: Page) => (detail: object) =>
  page.evaluate((d) => window.dispatchEvent(new CustomEvent("alpaga-voix", { detail: d })), detail);
/** Les messages de la page sur l'écoute, du plus ancien au plus récent : ce qu'ils disent, et leur numéro. */
const ecoutes = (page: Page) =>
  page.evaluate(() => (window as unknown as { recu: string[] }).recu.map((m) => JSON.parse(m)).filter((m) => m.genre === "ecoute").map((m) => [m.contenu, m.rang] as [string, number]));

test("le micro coupé par un rechargement : la raison est dite une fois, et rien d'entendu n'est gardé", async ({ page }) => {
  await simulerLeMicro(page);
  await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix: true });
  const moteur = (detail: object) => page.evaluate((d) => window.dispatchEvent(new CustomEvent("alpaga-voix", { detail: d })), detail);
  const dits = () => page.evaluate(() => (window as unknown as { dits: string[] }).dits);
  const micro = page.locator("#micro");
  const ecouter = async () => {
    await micro.click();
    await moteur({ etat: "pret" });
    await expect(micro).toHaveText("Micro ouvert, couper");
    await moteur({ etat: "texte", rang: 1, texte: "Zoome sur Phare s’il vous plaît" });
    await expect(etat(page)).toContainText("Entendu");
  };
  await ecouter();
  const sauve = await page.evaluate(() => {
    window.dispatchEvent(new Event("pagehide"));
    return JSON.stringify(sessionStorage);
  });
  expect(sauve).toContain("Phare");
  expect(sauve).not.toMatch(/Entendu|vous plaît|Zoome/);
  await recharger(page);
  await expect(panneau(page)).toHaveAccessibleName("Phare");
  await expect(micro).toHaveText("Parler");
  expect(await dits()).toEqual([]);
  // La raison arrive quand la coque sait la page revenue. Dite deux fois, elle ne s'annonce qu'une.
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre" });
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre" });
  await page.waitForTimeout(3300);
  expect(await dits()).toEqual(["Micro coupé\u00a0: trois minutes sans ordre."]);
  // Coupé par son bouton : la phrase reste écrite, et la raison de la coque ne la remplace pas.
  await ecouter();
  await micro.click();
  await expect(etat(page)).toHaveText("Micro coupé.");
  // Safari ne donne pas le focus au clic ; WebView2, si.
  await micro.focus();
  await recharger(page);
  await moteur({ etat: "coupe", raison: "demandé" });
  await expect(etat(page)).toHaveText("Micro coupé.");
  await expect(micro).toBeFocused();
});

test("poste lent : la raison arrivée tard est dite quand même, et la page l'a demandée dès son retour", async ({ page }) => {
  await simulerLeMicro(page);
  await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix: true });
  const moteur = moteurDe(page);
  await page.locator("#micro").click();
  const [, numero] = (await ecoutes(page)).at(-1)!;
  await moteur({ etat: "pret" });
  await expect(page.locator("#micro")).toHaveText("Micro ouvert, couper");
  await recharger(page);
  // Elle n'attend pas la fin du chargement, que le moindre fichier lent retarde : elle demande.
  expect((await ecoutes(page)).map(([dit]) => dit)).toEqual(["revenue"]);
  await page.waitForTimeout(4000);
  // Sans réponse encore, elle dit ce qu'elle sait : jamais « Micro coupé. » tout court.
  await expect(etat(page)).toHaveText(/^Micro coupé\s?: .+\.$/);
  await moteur({ etat: "coupe", raison: "fenêtre réduite ou masquée", ecoute: numero });
  await expect(etat(page)).toHaveText(/^Micro coupé\s?: fenêtre réduite ou masquée\.$/);
});

test("poste lent : la coupure d'avant, arrivée tard, ne ferme pas une écoute rouverte", async ({ page }) => {
  await simulerLeMicro(page);
  await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix: true });
  const moteur = moteurDe(page);
  const micro = page.locator("#micro");
  await micro.click();
  const [, avant] = (await ecoutes(page)).at(-1)!;
  await moteur({ etat: "pret" });
  await expect(micro).toHaveText("Micro ouvert, couper");
  await recharger(page);
  await micro.click();
  const [dit, apres] = (await ecoutes(page)).at(-1)!;
  expect([dit, apres === avant]).toEqual(["ouvrir", false]);
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre", ecoute: avant });
  await moteur({ etat: "pret" });
  await expect(micro).toHaveText("Micro ouvert, couper");
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre", ecoute: avant });
  await expect(micro).toHaveText("Micro ouvert, couper");
  // La sienne, elle, la ferme.
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre", ecoute: apres });
  await expect(micro).toHaveText("Parler");
  await expect(etat(page)).toHaveText(/^Micro coupé\s?: trois minutes sans ordre\.$/);
});

test("le micro s'arrête seul, ou est refusé : la raison est dite, et survit au rechargement", async ({ page }) => {
  await simulerLeMicro(page);
  await page.addInitScript(() => {
    const ouvrir = navigator.mediaDevices.getUserMedia;
    navigator.mediaDevices.getUserMedia = async (voulu) => {
      if (sessionStorage.getItem("refuser")) throw new DOMException("", "NotAllowedError");
      return Object.assign(window, { flux: await ouvrir(voulu) }).flux;
    };
  });
  await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix: true });
  const moteur = moteurDe(page);
  const micro = page.locator("#micro");
  // Débranché : la page le signale, et n'attend de la coque que la raison.
  await micro.click();
  await moteur({ etat: "pret" });
  await expect(micro).toHaveText("Micro ouvert, couper");
  await page.evaluate(() => (window as unknown as { flux: MediaStream }).flux.getAudioTracks()[0].dispatchEvent(new Event("ended")));
  await expect(micro).toHaveText("Parler");
  expect((await ecoutes(page)).map(([dit]) => dit)).toEqual(["ouvrir", "perdu"]);
  await recharger(page);
  expect((await ecoutes(page)).map(([dit]) => dit)).toEqual(["revenue"]);
  await moteur({ etat: "coupe", raison: "le micro ne répond plus", ecoute: 1 });
  await expect(etat(page)).toHaveText(/^Micro coupé\s?: le micro ne répond plus\.$/);
  // Refusé : la phrase qui dit quoi faire est encore là après le rechargement.
  await page.evaluate(() => sessionStorage.setItem("refuser", "oui"));
  await micro.click();
  await moteur({ etat: "pret" });
  await expect(etat(page)).toHaveText(/^Le micro est refusé\./);
  await recharger(page);
  await expect(etat(page)).toHaveText(/^Le micro est refusé\./);
  expect(await ecoutes(page)).toEqual([]);
});

test("sans la voix, aucun bouton de micro", async ({ page }) => {
  await ouvrirParc(page);
  await expect(page.locator("#micro")).toBeHidden();
});

test("contrastes : 4,5:1 pour les textes, 3:1 pour les contours", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirParc(page);
  for (let i = 0; i < 5; i++) {
    expect(await contraste(page.locator(".groupe").nth(i).locator(".tuile span")), `tuile ${i}`).toBeGreaterThanOrEqual(4.5);
    expect(await contraste(page.locator(".repere").nth(i)), `repère ${i}`).toBeGreaterThanOrEqual(4.5);
  }
  for (const quoi of ["#etat", "#source", "#entete", "#departements .etiquette", "#accueil"])
    expect(await contraste(page.locator(quoi)), quoi).toBeGreaterThanOrEqual(4.5);
  for (const quoi of ["#formulaire", "#aide"]) expect(await contraste(page.locator(quoi), "borderTopColor"), quoi).toBeGreaterThanOrEqual(3);
  await tuile(page, "Phare").focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowLeft");
  expect(await contraste(tuile(page, "Phare"))).toBeGreaterThanOrEqual(4.5);
  expect(await contraste(tuile(page, "Phare"), "outlineColor")).toBeGreaterThanOrEqual(3);
  await page.locator("#departements button").nth(1).click();
  for (const quoi of [".option strong", ".option small", ".option .etiquette", "#panneau .discret"])
    expect(await contraste(page.locator(quoi)), quoi).toBeGreaterThanOrEqual(4.5);
  await page.keyboard.press("1");
  for (const quoi of ["#panneau h2", ".faits dt", ".faits dd", ".pages span"])
    expect(await contraste(page.locator(quoi)), quoi).toBeGreaterThanOrEqual(4.5);
  await commander(page, "xyzzy");
  expect(await contraste(etat(page))).toBeGreaterThanOrEqual(4.5);
});

const TAILLES = [[1280, 760], [1920, 1080], [3840, 2160]] as const;
/** Ce qui se voit du mur : la taille de son texte, ce qui est trop petit, les noms coupés net. */
const lireLeMur = (page: Page) =>
  page.evaluate(() => {
    const mur = document.getElementById("mur")!;
    const petits = [...document.querySelectorAll("body *")].filter(
      (el) => [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim()) && el.getClientRects().length && parseFloat(getComputedStyle(el).fontSize) < 14,
    );
    // Un mot plus large que sa tuile : aucune police ne doit y mener, la page mesure la sienne.
    const large = (el: Element) => {
      const zone = document.createRange();
      zone.selectNodeContents(el);
      const tuile = el.parentElement!.getBoundingClientRect();
      return [...zone.getClientRects()].some((r) => r.left < tuile.left - 1 || r.right > tuile.right + 1);
    };
    const noms = [...mur.querySelectorAll(".tuile span")];
    return {
      taille: parseFloat(getComputedStyle(mur).fontSize),
      petits: petits.map((el) => el.id || el.className),
      deborde: noms.filter(large).map((el) => el.textContent),
    };
  });

for (const [width, height] of TAILLES)
  test(`un grand mur à ${width} × ${height} : 14 px au moins, et aucun nom plus large que sa tuile`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await ouvrirParc(page, GRAND_MUR);
    const vu = await lireLeMur(page);
    expect(vu.taille).toBeGreaterThanOrEqual(14);
    expect([vu.petits, vu.deborde]).toEqual([[], []]);
    // Ce qui dépasse s'atteint : la dernière tuile vient à l'écran avec le focus.
    await page.locator(".tuile").last().focus();
    await expect(page.locator(".tuile").last()).toBeInViewport({ ratio: 0.9 });
  });

test("le texte du mur grandit avec l'écran", async ({ page }) => {
  await ouvrirParc(page, GRAND_MUR);
  const tailles: number[] = [];
  for (const [width, height] of TAILLES) {
    await page.setViewportSize({ width, height });
    // Le mur se remet en place à l'image qui suit.
    await page.evaluate(() => new Promise((fini) => requestAnimationFrame(() => requestAnimationFrame(fini))));
    tailles.push((await lireLeMur(page)).taille);
  }
  expect(tailles).toEqual([...tailles].sort((a, b) => a - b));
  expect(tailles.at(-1)).toBeGreaterThan(tailles[0]);
});

for (const [nom, width, height] of [
  ["960 px", 960, 600],
  ["200 %", 480, 360],
] as const)
  test(`à ${nom}, tout s'atteint et se lit, sans défilement de côté`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await ouvrirParc(page);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    for (const cible of await page.locator("button:visible").all()) {
      const boite = await cible.boundingBox();
      expect(boite && Math.min(boite.width, boite.height), (await cible.textContent()) ?? "").toBeGreaterThanOrEqual(24);
    }
    for (const p of ["Clairière", "Meule de foin"]) {
      await tuile(page, p).focus();
      await expect(tuile(page, p)).toBeInViewport({ ratio: 0.9 });
      expect(await tuile(page, p).locator("span").evaluate((el) => el.clientHeight > 8)).toBe(true);
    }
    await page.keyboard.press("Enter");
    await expect(panneau(page)).toBeFocused();
    await expect(panneau(page).getByRole("button", { name: /Remonter d’un niveau/ })).toBeInViewport();
  });

/**
 * Ce qui se lit à l'écran, par état de la page : la taille de chaque texte, en points de l'écran, et ce
 * qui dépasse de la page ou se coupe. `agrandi` : la page se croit d'autant plus petite, et la coque
 * le lui dit.
 */
async function lireAgrandi(browser: Browser, [largeur, hauteur]: readonly [number, number], plein: boolean, agrandi: number, donnees?: unknown) {
  const contexte = await browser.newContext({
    viewport: { width: largeur / agrandi, height: hauteur / agrandi },
    reducedMotion: "reduce",
  });
  const page = await contexte.newPage();
  await ouvrirParc(page, donnees);
  await accorder(page, plein);
  if (agrandi !== 1) await direLaTaille(page, agrandi);
  const lire = async () => {
    // Le mur se remet en place à l'image qui suit.
    await page.evaluate(() => new Promise((fini) => requestAnimationFrame(() => requestAnimationFrame(fini))));
    return page.evaluate((agrandi) => {
      const textes = [...document.querySelectorAll("body *")].filter(
        (el) => [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim()) && el.getClientRects().length && !el.closest("#voile[hidden]"),
      );
      const zone = document.createRange();
      const hors = (el: Element) => {
        zone.selectNodeContents(el);
        return [...zone.getClientRects()].some((r) => r.left < -1 || r.right > document.documentElement.clientWidth + 1);
      };
      return {
        tailles: textes.map((el) => [`${el.tagName} ${el.id || el.className} « ${el.textContent!.trim().slice(0, 30)} »`, parseFloat(getComputedStyle(el).fontSize) * agrandi] as const),
        hors: textes.filter(hors).map((el) => el.textContent),
        // Un nom sur plus de deux lignes perd sa fin.
        coupes: textes.filter((el) => el.matches(".tuile span, .repere span") && el.scrollHeight > el.clientHeight + 1).map((el) => el.textContent),
        deCote: document.documentElement.scrollWidth > document.documentElement.clientWidth,
      };
    }, agrandi);
  };
  const vus: Record<string, Awaited<ReturnType<typeof lire>>> = { mur: await lire() };
  const { deborde } = await lireLeMur(page);
  // Ce qui dépasse s'atteint, en défilant.
  await page.locator(".tuile").last().focus();
  await expect(page.locator(".tuile").last()).toBeInViewport({ ratio: 0.9 });
  await page.locator("#departements button").first().click();
  vus.liste = await lire();
  await page.locator(".option").first().click();
  vus.fiche = await lire();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await page.locator("#aide").click();
  vus.aide = await lire();
  await contexte.close();
  return { vus, deborde };
}

for (const taille of [[1280, 760], [1920, 1080], [2560, 1440], [3840, 2160]] as const)
  for (const plein of [false, true])
    test(`le texte agrandi à 200 %, ${plein ? "en plein écran" : "dans une fenêtre"} de ${taille.join(" × ")} : chaque texte double, rien ne se coupe`, async ({ browser }) => {
      const noms = { ...GRAND_MUR, produits: DEMO.map((p, i) => (i < LONGS.length ? { ...p, nom: LONGS[i] } : p)) };
      for (const [quoi, donnees] of [["le jeu inventé", undefined], ["des noms longs", noms], ["un grand mur", GRAND_MUR]] as const) {
        const avant = await lireAgrandi(browser, taille, plein, 1, donnees);
        const apres = await lireAgrandi(browser, taille, plein, 2, donnees);
        for (const etat of Object.keys(avant.vus)) {
          const [a, b] = [avant.vus[etat], apres.vus[etat]];
          expect(b.tailles.map(([nom]) => nom), `${quoi}, ${etat} : les mêmes textes`).toEqual(a.tailles.map(([nom]) => nom));
          expect(a.tailles.length).toBeGreaterThan(10);
          const petits = a.tailles.flatMap(([nom, t], i) => (b.tailles[i][1] < 2 * t - 0.1 ? [`${nom} : ${t} puis ${b.tailles[i][1]}`] : []));
          expect(petits, `${quoi}, ${etat} : ce qui ne double pas`).toEqual([]);
          expect([b.hors, b.deCote], `${quoi}, ${etat} : hors de la page`).toEqual([[], false]);
          expect(b.coupes.filter((nom) => !a.coupes.includes(nom)), `${quoi}, ${etat} : noms coupés`).toEqual([]);
        }
        expect(apres.deborde, `${quoi} : plus large que sa tuile`).toEqual([]);
      }
    });

/** Tout ce que la page dessine : la place et la taille de chaque élément. */
const dessin = async (page: Page) => {
  await page.evaluate(() => new Promise((fini) => requestAnimationFrame(() => requestAnimationFrame(fini))));
  return page.evaluate(() =>
    [...document.querySelectorAll("body *")].map((el) => {
      const { x, y, width, height } = el.getBoundingClientRect();
      return `${el.tagName} ${el.id} ${[x, y, width, height].map((n) => n.toFixed(1)).join(" ")} ${getComputedStyle(el).fontSize}`;
    }),
  );
};

test("la page change de largeur avant ou après le message de la coque : le résultat est le même", async ({ page }) => {
  const [large, serre] = [{ width: 1920, height: 1080 }, { width: 960, height: 540 }];
  await page.setViewportSize(large);
  await ouvrirParc(page, GRAND_MUR);
  const depart = await dessin(page);
  const passer = async (taille: typeof large, zoom: number, messageAvant: boolean) => {
    if (messageAvant) await direLaTaille(page, zoom);
    await page.setViewportSize(taille);
    await dessin(page);
    if (!messageAvant) await direLaTaille(page, zoom);
    return dessin(page);
  };
  const agrandi = await passer(serre, 2, true);
  expect(agrandi).not.toEqual(depart);
  expect(await passer(large, 1, true)).toEqual(depart);
  expect(await passer(serre, 2, false)).toEqual(agrandi);
  expect(await passer(large, 1, false)).toEqual(depart);
  // Ni un message à 100 %, ni une valeur absurde ne changent rien.
  for (const rien of [1, 0, -2, null, "2", Number.NaN]) {
    await direLaTaille(page, rien);
    expect(await dessin(page), String(rien)).toEqual(depart);
  }
});

test("mouvement réduit : la fiche s'ouvre et se ferme sans animation", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await ouvrirParc(page);
  await tuile(page, "Dune").click();
  expect(await page.evaluate(() => document.getAnimations().length)).toBe(0);
  await page.keyboard.press("Escape");
  await expect(page.locator("#voile")).toBeHidden();
  await expect(tuile(page, "Dune")).toBeFocused();
});

/** Les mots coupés sans trait d'union, parmi ces textes. */
const coupes = (page: Page, ou: string) =>
  page.locator(ou).evaluateAll((textes) =>
    textes.flatMap((texte) => {
      const noeud = texte.firstChild as Text;
      const mot = noeud.data;
      const lettre = document.createRange();
      let avant = 0;
      for (let i = 0; i < mot.length; i++) {
        if (/[\s\u00ad]/.test(mot[i])) continue;
        lettre.setStart(noeud, i);
        lettre.setEnd(noeud, i + 1);
        // Après un trait d'union, le premier cadre est encore sur la ligne d'avant.
        const { top, height } = [...lettre.getClientRects()].at(-1)!;
        if (i && top > avant + height / 2 && !/[\s\u00ad-]/.test(mot[i - 1])) return [`${mot.slice(0, i)} / ${mot.slice(i)}`];
        avant = top;
      }
      return [];
    }),
  );
const LONGS = ["Champignonnière", "HYDROMÉTÉOROLOGIE", "Constantinopolitaine", "Bourgmestre-greffier", "ANTHROPOPHAGIQUEMENT", "STRCHMPFTZWRGBKL", "Réf12345678901234567890"];

for (const [quoi, width, height] of [
  ["1920 × 1080", 1920, 1080],
  ["1920 × 1080 à 125 %", 1536, 864],
  ["1920 × 1080 à 150 %", 1280, 720],
  ["fenêtre moyenne", 1024, 600],
  ["petite fenêtre à 150 %", 686, 460],
  ["200 %", 480, 360],
  ["3840 × 2160", 3840, 2160],
] as const)
  test(`${quoi} : un mot ne se coupe jamais sans trait d'union`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const nommer = (produits: { nom: string }[]) => produits.map((p, i) => (i < LONGS.length ? { ...p, nom: LONGS[i] } : p));
    for (const produits of [DEMO, nommer(DEMO), GRAND_MUR.produits, nommer(GRAND_MUR.produits)]) {
      await page.unrouteAll();
      await ouvrirParc(page, { ...GRAND_MUR, produits });
      for (const plein of [false, true]) {
        await accorder(page, plein);
        expect(await coupes(page, ".tuile span, .repere span"), `${produits.length} produits, plein écran : ${plein}`).toEqual([]);
        expect(await page.locator("#mur").evaluate((el) => parseFloat(getComputedStyle(el).fontSize))).toBeGreaterThanOrEqual(14);
      }
      await page.locator("#departements button").first().click();
      expect(await coupes(page, ".option strong"), "la liste").toEqual([]);
      await page.locator(".option").first().click();
      expect(await coupes(page, "#panneau h2"), "la fiche").toEqual([]);
    }
  });

test("le bas des lettres (g, p, q) tient dans la tuile, avec la police de Windows aussi", async ({ page }) => {
  await ouvrirParc(page);
  // Segoe UI, en parts du corps : elle monte de 1,079 et descend de 0,251.
  const manques = await page.locator("#mur span").evaluateAll((textes) =>
    textes.map((texte) => {
      const style = getComputedStyle(texte);
      const corps = parseFloat(style.fontSize);
      const ligne = parseFloat(style.lineHeight) / corps;
      const sousLaLigne = (ligne + 1.079 - 0.251) / 2 + 0.251 - ligne;
      return sousLaLigne - parseFloat(style.paddingBottom) / corps;
    }),
  );
  expect(manques.length).toBeGreaterThan(20);
  expect(Math.max(...manques)).toBeLessThanOrEqual(0);
});
