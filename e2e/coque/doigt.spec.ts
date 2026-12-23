// Le PARC touché, sans souris ni clavier, comme sur un grand écran mural. Chromium seulement : c'est
// le moteur de Windows, où sont ces écrans. L'émulation envoie de vrais contacts, que le moteur
// transforme lui-même en appuis et en défilements. Elle ne dit rien du verre, ni du clavier à
// l'écran de Windows.

import { type Page } from "@playwright/test";
import { expect, test } from "./outils";
import { DEMO, GRAND_MUR, accorder, champ, etat, ouvrirParc, panneau, recus, tuile } from "./parc-page";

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
    const mêlées: string[] = [];
    // Le champ contient son bouton « Valider » ; la fiche passe devant le mur, qui est alors inerte.
    for (const [i, a] of boites.entries())
      for (const b of boites.slice(i + 1)) {
        const [l, h] = [Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left), Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top)];
        if (l > 0.5 && h > 0.5) mêlées.push(`${a.nom} / ${b.nom}`);
      }
    const coupees = boites.filter(({ r }) => r.left < -0.5 || r.right > innerWidth + 0.5).map(({ nom }) => nom);
    const tuile = Math.min(...[...document.querySelectorAll(".tuile")].map((el) => el.getBoundingClientRect().height));
    return { petites, mêlées, coupees, tuile, police: parseFloat(document.getElementById("mur")!.style.fontSize) };
  });
const RIEN = { petites: [], mêlées: [], coupees: [] };

for (const [largeur, hauteur] of [[1920, 1080], [3840, 2160]] as const)
  for (const volume of [32, 225])
    for (const plein of [true, false])
      test(`au doigt seul, ${largeur} × ${hauteur}, ${volume} produits, ${plein ? "plein écran" : "fenêtre"}`, async ({ page }) => {
        // Dans une fenêtre, il manque la barre des tâches, le titre et la barre d'onglets.
        await page.setViewportSize({ width: largeur, height: plein ? hauteur : hauteur - 120 });
        const lecture = { quand: Date.UTC(2026, 0, 5, 9), ignorees: 0, erreur: null };
        const donnees = { ...GRAND_MUR, ...(volume === 32 ? { produits: DEMO } : {}), lecture };
        const { erreurs } = await ouvrirParc(page, donnees);
        const relu = () => page.evaluate((d) => window.dispatchEvent(new CustomEvent("alpaga-parc", { detail: d })), donnees);
        await relu();
        if (plein) {
          await page.locator("#plein").tap();
          expect((await recus(page)).at(-1)).toBe("plein-ecran");
          await accorder(page, true);
        }
        const mur = await defauts(page);
        expect(mur).toMatchObject(RIEN);
        console.log(`${largeur} × ${hauteur}, ${volume}, ${plein ? "plein écran" : "fenêtre"} : tuile de ${mur.tuile.toFixed(1)} px, texte de ${mur.police} px`);
        await expect(etat(page)).toHaveText(/^Touchez un produit/);

        // Une fiche, la suivante d'un balayage, celle d'avant par son bouton, et le mur.
        await page.locator(".tuile").nth(9).tap();
        await expect(panneau(page)).toHaveClass("fiche");
        const titre = panneau(page).locator("h2");
        const premier = await titre.textContent();
        expect(await defauts(page)).toMatchObject(RIEN);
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
        expect(await defauts(page)).toMatchObject(RIEN);
        if (volume === 225) {
          await glisser(page, await milieu(page, "#panneau"), [-300, 0]);
          await expect(panneau(page)).toContainText("Page 2 sur 4");
          await panneau(page).getByRole("button", { name: "Suivant" }).tap();
          await expect(panneau(page)).toContainText("Page 3 sur 4");
        }
        await page.locator(".option").first().tap();
        await expect(panneau(page)).toHaveClass("fiche");
        await page.waitForTimeout(450);
        const voile = (await page.locator("#voile").boundingBox())!;
        await page.touchscreen.tap(voile.x + 12, voile.y + voile.height / 2);
        await expect(panneau(page)).not.toHaveClass("fiche");
        await page.locator("#accueil").tap();
        await expect(page.locator("#voile")).toBeHidden();

        // L'aide, un exemple, actualiser, et la sortie du plein écran.
        await page.locator("#aide").tap();
        expect(await defauts(page)).toMatchObject(RIEN);
        await page.getByRole("dialog").getByRole("button", { name: "Fermer l’aide" }).tap();
        await expect(page.getByRole("dialog")).toBeHidden();
        await page.locator("#actualiser").tap();
        expect(await page.evaluate(() => JSON.parse((window as unknown as { recu: string[] }).recu.at(-1)!).genre)).toBe("actualiser");
        await relu();
        await expect(etat(page)).toHaveText(new RegExp(`^Produits relus\\s?: ${volume} produits`));
        if (plein) {
          await page.locator("#plein").tap();
          expect((await recus(page)).at(-1)).toBe("fin-plein-ecran");
          await accorder(page, false);
          await expect(page.locator("html")).not.toHaveAttribute("data-plein");
        }
        expect(erreurs).toEqual([]);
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
  await expect(panneau(page)).toContainText("Produit 1 sur 226");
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
    const mur = await page.evaluate(() => {
      const [m, s] = [document.getElementById("mur")!, document.getElementById("scene")!.getBoundingClientRect()];
      const vues = [...m.querySelectorAll(".tuile")].filter((el) => el.getBoundingClientRect().bottom <= s.bottom + 1).length;
      return { vues, police: m.style.fontSize, haut: s.height };
    });
    console.log(`clavier, ${largeur} × ${hauteur / 2} : ${mur.vues} tuiles sur 225, texte de ${mur.police}, mur de ${Math.round(mur.haut)} px`);
    // La commande partie, la fiche se lit au-dessus du clavier, son bouton de fermeture compris.
    await champ(page).fill("zoome sur gué 2");
    await page.getByRole("button", { name: "Valider" }).tap();
    await page.waitForTimeout(500);
    await expect(panneau(page).getByRole("button", { name: /Remonter/ })).toBeInViewport({ ratio: 1 });
    await expect(panneau(page).locator("h2")).toBeInViewport({ ratio: 1 });
  });
