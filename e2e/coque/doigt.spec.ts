// Le PARC touché, sans souris ni clavier, comme sur un grand écran mural. Chromium seulement : c'est
// le moteur de Windows, où sont ces écrans. L'émulation envoie de vrais contacts, que le moteur
// transforme lui-même en appuis et en défilements. Elle ne dit rien du verre, ni du clavier à
// l'écran de Windows.

import { type Page } from "@playwright/test";
import { expect, test } from "./outils";
import { DEMO, GRAND_MUR, accorder, champ, etat, lus, messages, QUATRE_PAGES, ouvrirParc, panneau, recus, rendre, viser } from "./parc-page";

test.use({ hasTouch: true, isMobile: true, deviceScaleFactor: 1 });
test.skip(({ browserName }) => browserName !== "chromium", "le moteur de Windows");

type Point = [number, number];
/** Un doigt posé, déplacé, levé : au rythme d'une main. */
async function glisser(page: Page, [x, y]: Point, [dx, dy]: Point, pas = 12) {
  const doigt = await page.context().newCDPSession(page);
  const contact = (type: string, points: object[]) => doigt.send("Input.dispatchTouchEvent", { type, touchPoints: points } as never);
  await contact("touchStart", [{ x, y }]);
  for (let i = 1; i <= pas; i++) {
    await contact("touchMove", [{ x: x + (dx * i) / pas, y: y + (dy * i) / pas }]);
    await page.waitForTimeout(12);
  }
  await contact("touchEnd", []);
  await doigt.detach();
}
const milieu = async (page: Page, ou: string): Promise<Point> => {
  const boite = (await page.locator(ou).boundingBox())!;
  return [boite.x + boite.width / 2, boite.y + boite.height / 2];
};

/** Les cibles à l'écran : trop petites, coupées par leur cadre, ou qui se recouvrent. */
const defauts = (page: Page) =>
  page.evaluate(async () => {
    await Promise.all(document.getAnimations().map((a) => a.finished.catch(() => {})));
    const devant = document.querySelector("dialog[open]") ?? document;
    const cibles = [...devant.querySelectorAll<HTMLElement>("button, input")].filter((el) => el.getClientRects().length && !el.closest("[inert]"));
    const nom = (el: HTMLElement) => el.id || el.getAttribute("aria-label") || el.textContent!;
    const boites = cibles.map((el) => ({ nom: nom(el), dans: el, r: el.getBoundingClientRect() }));
    const petites = boites.filter(({ r }) => Math.min(r.width, r.height) < 43.9).map(({ nom, r }) => `${nom} ${r.width} × ${r.height}`);
    // Un mur plus haut que l'écran défile : ce qui en dépasse est caché, et ne se touche pas.
    const visible = ({ dans, r }: { dans: HTMLElement; r: DOMRect }) => {
      const cadre = dans.closest("#mur, #panneau")?.getBoundingClientRect() ?? r;
      return { left: Math.max(r.left, cadre.left), right: Math.min(r.right, cadre.right), top: Math.max(r.top, cadre.top), bottom: Math.min(r.bottom, cadre.bottom) };
    };
    const mêlées: string[] = [];
    // Le champ contient son bouton « Valider » ; la fiche passe devant le mur, qui est alors inerte.
    for (const [i, a] of boites.entries())
      for (const b of boites.slice(i + 1)) {
        const [u, v] = [visible(a), visible(b)];
        const [l, h] = [Math.min(u.right, v.right) - Math.max(u.left, v.left), Math.min(u.bottom, v.bottom) - Math.max(u.top, v.top)];
        if (l > 0.5 && h > 0.5) mêlées.push(`${a.nom} / ${b.nom}`);
      }
    const coupees = boites.filter(({ r }) => r.left < -0.5 || r.right > innerWidth + 0.5).map(({ nom }) => nom);
    return { petites, mêlées, coupees };
  });
const RIEN = { petites: [], mêlées: [], coupees: [] };

for (const [largeur, hauteur] of [[1920, 1080], [3840, 2160]] as const)
  for (const volume of [32, 240])
    for (const plein of [true, false])
      test(`au doigt seul, ${largeur} × ${hauteur}, ${volume} produits, ${plein ? "plein écran" : "fenêtre"}`, async ({ page }) => {
        // Dans une fenêtre, il manque la barre des tâches, le titre et la barre d'onglets.
        await page.setViewportSize({ width: largeur, height: plein ? hauteur : hauteur - 120 });
        const donnees = { ...GRAND_MUR, ...(volume === 32 ? { produits: DEMO } : {}) };
        const { erreurs } = await ouvrirParc(page, donnees);
        if (plein) {
          await page.locator("#plein").tap();
          expect((await recus(page)).at(-1)).toBe("plein-ecran");
          await accorder(page, true);
        }
        expect(await defauts(page)).toEqual(RIEN);
        await expect(etat(page)).toHaveText(/^Touchez un produit/);

        // Une fiche, la suivante d'un balayage, celle d'avant par son bouton, et le mur.
        await page.locator(".tuile").nth(9).tap();
        await expect(panneau(page)).toHaveClass("fiche");
        const titre = panneau(page).locator("h2");
        const premier = await titre.textContent();
        expect(await defauts(page)).toEqual(RIEN);
        const centre = await milieu(page, "#panneau");
        await glisser(page, centre, [-300, 10]);
        await expect(panneau(page)).toContainText(`Produit 11 sur ${volume}`);
        await panneau(page).getByRole("button", { name: "Précédent" }).tap();
        await expect(titre).toHaveText(premier!);
        await panneau(page).getByRole("button", { name: /Remonter/ }).tap();
        await expect(page.locator("#voile")).toBeHidden();
        // Un appui ne laisse pas la tuile grossie ni colorée : le doigt n'a pas de survol.
        await page.evaluate(() => (document.activeElement as HTMLElement).blur());
        await page.waitForTimeout(250);
        expect(await page.locator(".tuile").nth(9).evaluate((el) => getComputedStyle(el).transform)).toBe("none");

        // Un département, la page d'à côté, une fiche de la liste, puis à côté de la fiche.
        await page.locator("#departements button").first().tap();
        expect(await defauts(page)).toEqual(RIEN);
        if (volume === 240) {
          await glisser(page, await milieu(page, "#panneau"), [-300, 0]);
          await expect(panneau(page)).toContainText("Page 2 sur 4");
          await panneau(page).getByRole("button", { name: "Suivant" }).tap();
          await expect(panneau(page)).toContainText("Page 3 sur 4");
        }
        await page.locator(".option").first().tap();
        await expect(panneau(page)).toHaveClass("fiche");
        await viser(page, /Remonter/);
        const voile = (await page.locator("#voile").boundingBox())!;
        await page.touchscreen.tap(voile.x + 12, voile.y + voile.height / 2);
        await expect(panneau(page)).not.toHaveClass("fiche");
        await page.locator("#accueil").tap();
        await expect(page.locator("#voile")).toBeHidden();

        // L'aide, et la sortie du plein écran.
        await page.locator("#aide").tap();
        expect(await defauts(page)).toEqual(RIEN);
        await page.getByRole("dialog").getByRole("button", { name: "Fermer l’aide" }).tap();
        await expect(page.getByRole("dialog")).toBeHidden();
        if (plein) {
          await page.locator("#plein").tap();
          expect((await recus(page)).at(-1)).toBe("fin-plein-ecran");
          await accorder(page, false);
          await expect(page.locator("html")).not.toHaveAttribute("data-plein");
        }
        expect(erreurs).toEqual([]);
      });

for (const mouvement of ["no-preference", "reduce"] as const)
  test(`au doigt, sans attendre, ${mouvement === "reduce" ? "animations réduites" : "avec les animations"} : « Suivant » répété, et un bouton touché après un balayage`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 960 });
    await page.emulateMedia({ reducedMotion: mouvement });
    const rang = panneau(page).locator(".pages span");
    const toucher = async ([x, y]: readonly [number, number]) => {
      for (let i = 0; i < 4; i++) {
        await page.touchscreen.tap(x, y);
        await page.waitForTimeout(90);
      }
    };
    await ouvrirParc(page);
    await page.locator(".tuile").nth(9).tap();
    await toucher(await viser(page, "Suivant"));
    await expect(rang).toHaveText("Produit 14 sur 32");
    // Le balayage retient le clic qui le suit ; pas celui du doigt qui se repose aussitôt.
    const precedent = await viser(page, "Précédent");
    await glisser(page, await milieu(page, "#panneau"), [-300, 10]);
    await page.touchscreen.tap(...precedent);
    await expect(rang).toHaveText("Produit 14 sur 32");
    await expect(page.locator("#voile")).toBeVisible();

    await ouvrirParc(page, QUATRE_PAGES);
    await page.locator("#departements button").first().tap();
    await toucher(await viser(page, "Suivant"));
    await expect(rang).toHaveText("Page 1 sur 4");
  });

test("le doigt fait défiler le mur et une longue fiche, sans rien ouvrir ni changer de fiche", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 620 });
  const long = { nom: "Observatoire des marées et des courants ".repeat(9).trim(), departement: "D1", phase: 1, audience: 1 };
  await ouvrirParc(page, { ...GRAND_MUR, produits: [long, ...GRAND_MUR.produits] });
  await accorder(page, true);
  const defile = (ou: string) => page.locator(ou).evaluate((el) => el.scrollTop);
  await glisser(page, await milieu(page, "#mur"), [6, -220]);
  await page.waitForTimeout(400);
  expect(await defile("#mur")).toBeGreaterThan(120);
  await expect(page.locator("#voile")).toBeHidden();
  await glisser(page, await milieu(page, "#mur"), [0, 400]);
  await page.waitForTimeout(400);
  expect(await defile("#mur")).toBe(0);
  await page.locator(".tuile").first().tap();
  await page.waitForTimeout(500);
  await glisser(page, await milieu(page, "#panneau"), [-10, -160]);
  await page.waitForTimeout(400);
  expect(await defile("#panneau")).toBeGreaterThan(80);
  await expect(panneau(page)).toContainText("Produit 1 sur 241");
});

test("un doigt qui glisse de côté ne lance pas d'élan ; de haut en bas, le moteur défile", async ({ page }) => {
  // L'élan ne se voit pas ici sur Mac : on regarde ce que la page laisse au moteur.
  await page.setViewportSize({ width: 1280, height: 620 });
  await ouvrirParc(page, GRAND_MUR);
  await accorder(page, true);
  await page.evaluate(() => {
    const w = window as unknown as { laisses: boolean[] };
    w.laisses = [];
    addEventListener("touchmove", (e) => e.cancelable && w.laisses.push(!e.defaultPrevented), { passive: true });
  });
  const laisses = () => page.evaluate(() => (window as unknown as { laisses: boolean[] }).laisses.splice(0));
  const cote = async (ou: string) => {
    await glisser(page, await milieu(page, ou), [-200, 10]);
    const vus = await laisses();
    expect(vus.length, ou).toBeGreaterThan(0);
    expect(vus, ou).not.toContain(true);
  };
  await glisser(page, await milieu(page, "#mur"), [6, -160]);
  const vus = await laisses();
  expect(vus.length).toBeGreaterThan(0);
  expect(vus).not.toContain(false);
  await cote("#mur");
  // Au mur, ce balayage ouvre le premier département.
  await page.locator(".option").first().tap();
  await expect(panneau(page)).toHaveClass("fiche");
  await viser(page, /Remonter/);
  await cote("#panneau");
});

test("deux appuis rapides ou un pincement n'agrandissent pas la page", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await ouvrirParc(page);
  const echelle = () => page.evaluate(() => visualViewport!.scale);
  const [x, y] = await milieu(page, "#entete");
  for (const [px, py] of [[x, y], [960, 1060], await milieu(page, "#mur")] as Point[]) {
    await page.touchscreen.tap(px, py);
    await page.touchscreen.tap(px, py);
    await page.waitForTimeout(400);
    expect(await echelle()).toBe(1);
  }
  await page.locator("#accueil").tap();
  const doigts = await page.context().newCDPSession(page);
  for (const [ou, id] of [["le mur", "#mur"], ["l'en-tête", "header"], ["le pied", "footer"]] as const) {
    const [cx, cy] = await milieu(page, id);
    await doigts.send("Input.synthesizePinchGesture", { x: cx, y: cy, scaleFactor: 2, gestureSourceType: "touch" });
    expect(await echelle(), ou).toBe(1);
  }
});

test("une fiche fermée au doigt ne rend pas le focus au champ : le clavier à l'écran reviendrait", async ({ page }) => {
  await ouvrirParc(page);
  await champ(page).tap();
  await page.keyboard.type("dune");
  await page.keyboard.press("Enter");
  await viser(page, /Remonter/);
  await panneau(page).getByRole("button", { name: /Remonter/ }).tap();
  await expect(page.locator("#voile")).toBeHidden();
  await expect(page.locator(".tuile", { hasText: "Dune" })).toBeFocused();
});

for (const [largeur, hauteur] of [[1920, 1080], [3840, 2160]] as const)
  test(`le clavier à l'écran prend la moitié de ${largeur} × ${hauteur} : le champ et le résultat restent visibles`, async ({ page }) => {
    await page.setViewportSize({ width: largeur, height: hauteur });
    await ouvrirParc(page, GRAND_MUR);
    await accorder(page, true);
    await champ(page).tap();
    await expect(champ(page)).toBeFocused();
    await page.setViewportSize({ width: largeur, height: hauteur / 2 });
    await expect(champ(page)).toBeInViewport({ ratio: 1 });
    await expect(etat(page)).toBeInViewport({ ratio: 1 });
    // La commande partie, la fiche se lit au-dessus du clavier, son bouton de fermeture compris.
    await champ(page).fill("zoome sur gué 2");
    await page.getByRole("button", { name: "Valider" }).tap();
    await page.waitForTimeout(500);
    await expect(panneau(page).getByRole("button", { name: /Remonter/ })).toBeInViewport({ ratio: 1 });
    await expect(panneau(page).locator("h2")).toBeInViewport({ ratio: 1 });
  });

test("« Actualiser » au doigt : une cible de 44 px, un appui, une demande", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await ouvrirParc(page, lus(DEMO));
  await rendre(page, lus(DEMO));
  expect(await defauts(page)).toEqual(RIEN);
  await page.touchscreen.tap(...(await milieu(page, "#actualiser")));
  await expect(etat(page)).toHaveText("Lecture des produits…");
  expect(await messages(page)).toHaveLength(2);
  await rendre(page, lus(DEMO.slice(0, 5)));
  await expect(etat(page)).toHaveText("Produits à jour\u00a0: 5 produits.");
});
