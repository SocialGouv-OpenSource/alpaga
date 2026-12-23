import { type Page, expect, test } from "@playwright/test";
import { commander, ouvrirParc, panneau } from "./parc-page";

// Relevé, sur cette branche d'essai seulement : un geste à deux doigts du pavé tactile, coup par coup.
// Aucune attente ici : chaque ligne dit ce que la page a reçu, et quand.
//   envoi     quand l'essai a demandé le coup
//   émis      l'heure que porte l'événement (`timeStamp`)
//   reçu      quand la page l'a traité
//   elan/fait ce que la page savait juste avant ce coup

const MINUTERIE = "    clearTimeout(silence);\n    silence = setTimeout(() => ([elan, fait] = [0, false]), 160);\n";
/** Le silence se juge à l'heure des coups, pas à une minuterie que la page, occupée, laisse passer devant. */
const HEURE = "    if (e.timeStamp - silence > 160) [elan, fait] = [0, false];\n    silence = e.timeStamp;\n";

type Mesure = { emis: number; recu: number; elan: number; fait: boolean };
type Fenetre = { mesures: Mesure[]; pas: string[]; images: number[] };

async function ouvrirAvec(page: Page, heure: boolean) {
  await ouvrirParc(page);
  let corps = await page.evaluate(() => fetch("mur.js").then((r) => r.text()));
  if (!corps.includes(MINUTERIE) || !corps.includes("let silence;")) throw new Error("code introuvable");
  if (heure) corps = corps.replace(MINUTERIE, HEURE).replace("let silence;", "let silence = 0;");
  corps += `
window.mesures = []; window.pas = []; window.images = [];
addEventListener("wheel", (e) => window.mesures.push({ emis: e.timeStamp, recu: performance.now(), elan, fait }), { capture: true, passive: true });
new MutationObserver(() => window.pas.push(Math.round(performance.now()) + " " + document.getElementById("panneau-titre")?.textContent)).observe(document.getElementById("panneau"), { childList: true });
let derniere = 0;
requestAnimationFrame(function image(t) { window.images.push(Math.round(t - derniere)); derniere = t; requestAnimationFrame(image); });`;
  // Posée après celle d'`ouvrirParc` : la dernière route posée passe la première.
  await page.route("**/mur.js", (route) => route.fulfill({ body: corps, contentType: "text/javascript; charset=utf-8" }));
  await page.reload();
  await page.locator("html[data-pret=oui]").waitFor();
}

for (const [quoi, heure] of [["page actuelle", false], ["heure des coups", true]] as const)
  for (const flux of ["coup par coup", "sans attendre la page", "d'un trait dans la page"] as const)
    test(`relevé, pavé tactile : ${quoi}, ${flux}`, async ({ page }) => {
      await ouvrirAvec(page, heure);
      // Les mêmes gestes que l'essai du balayage, jusqu'au pavé tactile.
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
      const origine = await page.evaluate(() => {
        const w = window as unknown as Fenetre;
        [w.mesures, w.pas, w.images] = [[], [], []];
        return performance.timeOrigin;
      });
      const envois: number[] = [];
      if (flux === "coup par coup")
        for (let i = 0; i < 12; i++) {
          envois.push(Date.now() - origine);
          await page.mouse.wheel(30, 0);
        }
      else if (flux === "sans attendre la page") {
        const tous: Promise<void>[] = [];
        for (let i = 0; i < 12; i++) {
          envois.push(Date.now() - origine);
          tous.push(page.mouse.wheel(30, 0));
          await new Promise((suite) => setTimeout(suite, 16));
        }
        await Promise.all(tous);
      } else
        await page.evaluate(([x, y]) => {
          const ou = document.elementFromPoint(x, y)!;
          for (let i = 0; i < 12; i++) ou.dispatchEvent(new WheelEvent("wheel", { deltaX: 30, bubbles: true, cancelable: true, clientX: x, clientY: y }));
        }, [x - 60, y] as const);
      await page.waitForTimeout(1500);
      const { mesures, pas, images } = await page.evaluate(() => {
        const w = window as unknown as Fenetre;
        return { mesures: w.mesures, pas: w.pas, images: w.images };
      });
      const ecarts = (quoi: "emis" | "recu") => mesures.slice(1).map((m, i) => Math.round(m[quoi] - mesures[i][quoi]));
      const lignes = mesures.map((m, i) => `coup ${i + 1} : envoi ${Math.round(envois[i] ?? 0)}, émis ${Math.round(m.emis)}, reçu ${Math.round(m.recu)}, elan ${m.elan}, fait ${m.fait}`);
      console.log(
        `\nRELEVE | pavé tactile : ${quoi}, ${flux} | ${pas.length} pas (1 attendu) | ${mesures.length} coups, plus grand écart émis ${Math.max(0, ...ecarts("emis"))} ms, reçu ${Math.max(0, ...ecarts("recu"))} ms, image la plus longue ${Math.max(0, ...images.slice(1))} ms\n  ${lignes.join("\n  ")}\n  pas : ${pas.join(" ; ")}`,
      );
    });
