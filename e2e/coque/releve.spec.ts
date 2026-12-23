// Branche d'essai seulement : ce que la page reçoit quand un doigt balaie la fiche, puis touche
// « Précédent ». Rien n'est jugé ici : chaque cas écrit une ligne « RELEVE » et ses événements.

import { type Page } from "@playwright/test";
import { test } from "./outils";
import { GRAND_MUR, accorder, ouvrirParc, panneau, viser } from "./parc-page";

test.use({ hasTouch: true, isMobile: true, deviceScaleFactor: 1 });
test.skip(({ browserName }) => browserName !== "chromium", "le moteur de Windows");

type Fenetre = { releve: string[]; lireRetenu?: () => number };

/** Note chaque événement du doigt, avant la page (phase de capture) et, pour deux d'entre eux, après elle. */
const ecouter = (page: Page) =>
  page.addInitScript(() => {
    const w = window as unknown as Fenetre;
    w.releve = [];
    let bouge = "";
    const ligne = (quand: string, brut: Event) => {
      const e = brut as PointerEvent;
      const t = performance.now();
      const cible = e.target instanceof HTMLElement ? e.target.id || e.target.textContent!.trim().slice(0, 10) || e.target.tagName : "page";
      const retenu = w.lireRetenu ? Math.max(0, Math.round(w.lireRetenu() - t)) : "-";
      return `${Math.round(t)} ${quand}${e.type} [${cible}] id=${e.pointerId ?? "-"} principal=${e.isPrimary ?? "-"} detail=${e.detail ?? "-"} retenu=${retenu} bouge=${document.querySelector(".bouge") ? "oui" : "non"}`;
    };
    // Du doigt qui glisse, seul le dernier mouvement est gardé.
    window.addEventListener("pointermove", (e) => (bouge = ligne("dernier ", e)), true);
    for (const type of ["pointerdown", "pointerup", "pointercancel", "touchstart", "touchend", "touchcancel", "mousedown", "click", "scroll"]) {
      window.addEventListener(type, (e) => {
        if (bouge) w.releve.push(bouge);
        bouge = "";
        w.releve.push(ligne("", e));
      }, true);
      if (type === "click" || type === "pointerdown") window.addEventListener(type, (e) => w.releve.push(ligne("après la page : ", e)));
    }
  });

type Point = { x: number; y: number };
type Geste = { attente?: number; balayage?: boolean; deux?: boolean };
/** Le balayage, puis l'appui, puis un second ; `lire` dit où en est la page après chacun. */
async function jouer(page: Page, nom: string, depart: Point, bouton: Point, lire: () => Promise<string | null>, { attente = 0, balayage = true, deux = false }: Geste) {
  await page.evaluate(() => void ((window as unknown as Fenetre).releve = []));
  const doigt = await page.context().newCDPSession(page);
  const contact = (type: string, touchPoints: object[]) => doigt.send("Input.dispatchTouchEvent", { type, touchPoints } as never);
  if (balayage) {
    await contact("touchStart", [depart]);
    for (let i = 1; i <= 12; i++) {
      await contact("touchMove", [{ x: depart.x - 25 * i, y: depart.y + (10 * i) / 12 }]);
      await page.waitForTimeout(12);
    }
    await contact("touchEnd", []);
    await page.waitForTimeout(attente);
  }
  const suite = [await lire()];
  await page.touchscreen.tap(bouton.x, bouton.y);
  if (!deux) {
    await page.waitForTimeout(700);
    suite.push(await lire());
  }
  await page.touchscreen.tap(bouton.x, bouton.y);
  await page.waitForTimeout(700);
  suite.push(await lire());
  const releve = await page.evaluate(() => (window as unknown as Fenetre).releve ?? []);
  console.log(`\nRELEVE | ${nom} | ${suite.join(" -> ")}\n  ${releve.join("\n  ")}`);
}

type Cas = Geste & { nom: string; ajout: string; reduit?: boolean; muet?: boolean };

/** La page du PARC, avec ce code en plus à la fin du sien, et sa garde contre le clic d'un balayage lisible. */
async function ouvrirAvec(page: Page, ajout: string, donnees?: unknown) {
  await ouvrirParc(page, donnees);
  const corps = await page.evaluate(() => fetch("mur.js").then((r) => r.text()));
  // Posée après celle d'`ouvrirParc` : la dernière route posée passe la première.
  await page.route("**/mur.js", (route) =>
    route.fulfill({ body: `${corps}\nwindow.lireRetenu = () => retenu;\n${ajout}\n`, contentType: "text/javascript; charset=utf-8" }),
  );
  await page.reload();
  await page.locator("html[data-pret=oui]").waitFor();
}
// Deux façons de ne plus perdre l'appui, essayées ici avant d'en mettre une dans la page.
/** Empêcher l'élan : un doigt qui glisse de côté ne laisse pas le moteur défiler. */
const SANS_ELAN = `
let depuis = null;
addEventListener("touchstart", (e) => (depuis = e.touches.length === 1 ? e.touches[0] : null), { passive: true });
addEventListener("touchmove", (e) => {
  if (!depuis || !e.cancelable) return;
  const [dx, dy] = [e.touches[0].clientX - depuis.clientX, e.touches[0].clientY - depuis.clientY];
  if (Math.abs(dx) > Math.abs(dy)) e.preventDefault();
}, { passive: false });`;
/** Rendre le clic perdu : un appui au doigt sur un bouton, juste après un balayage, et sans clic. */
const CLIC_RENDU = `
let pose = null, balaye = -1e9, clics = 0;
addEventListener("click", () => clics++, true);
addEventListener("pointerdown", (e) => (pose = { x: e.clientX, y: e.clientY, ou: e.target.closest?.("button") }), true);
addEventListener("pointerup", (e) => {
  if (e.pointerType !== "touch" || !pose) return;
  const loin = Math.hypot(e.clientX - pose.x, e.clientY - pose.y);
  if (loin > 60) balaye = performance.now();
  if (loin > 10 || !pose.ou || performance.now() - balaye > 1000) return;
  const [bouton, avant] = [pose.ou, clics];
  setTimeout(() => clics === avant && bouton.isConnected && bouton.click(), 60);
}, true);`;
/** La page d'aujourd'hui, en témoin, puis chacune des deux corrections. */
const VERSIONS = [["page actuelle", ""], ["sans élan", SANS_ELAN], ["clic rendu", CLIC_RENDU]] as const;
const CAS: Cas[] = VERSIONS.flatMap(([quoi, ajout]) => [
  { nom: `${quoi}, sans balayage`, ajout, balayage: false },
  { nom: `${quoi}, appui aussitôt`, ajout },
  { nom: `${quoi}, appui 400 ms après`, ajout, attente: 400 },
  { nom: `${quoi}, deux appuis de suite`, ajout, deux: true },
  { nom: `${quoi}, animations réduites`, ajout, reduit: true },
  { nom: `${quoi}, sans aucune écoute`, ajout, muet: true },
]);

for (const { nom, reduit, muet, ajout, ...geste } of CAS)
  test(`relevé, le PARC : ${nom}`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 960 });
    if (reduit) await page.emulateMedia({ reducedMotion: "reduce" });
    if (!muet) await ecouter(page);
    await ouvrirAvec(page, ajout);

    await page.locator(".tuile").nth(9).tap();
    const [bx, by] = await viser(page, "Précédent");
    const b = (await panneau(page).boundingBox())!;
    const depart = { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    await jouer(page, `le PARC : ${nom}`, depart, { x: bx, y: by }, () => panneau(page).locator(".pages span").textContent(), geste);
  });

// Une page nue, sans notre code : un bloc qui se balaie, un bouton qui compte ses clics, et les mêmes
// `touch-action`. « remplacé » : le bloc touché est changé au lever du doigt, comme la fiche.
for (const [quoi, ajout] of VERSIONS)
  for (const [remplace, attente, quand] of [[false, 0, "aussitôt"], [false, 400, "400 ms après"], [true, 0, "aussitôt"]] as const)
    test(`relevé, page nue, ${quoi} : bloc ${remplace ? "remplacé" : "gardé"}, appui ${quand}`, async ({ page }) => {
      await page.setViewportSize({ width: 1920, height: 960 });
      await ecouter(page);
      await page.route("http://nu.localhost/", (route) =>
        route.fulfill({
          contentType: "text/html; charset=utf-8",
          body: `<!doctype html><meta name="viewport" content="width=device-width"><style>
            main{position:absolute;inset:200px 300px;overflow:auto;touch-action:pan-y;background:#ccc}
            #bloc{height:300px;background:#9cf}button{touch-action:manipulation;width:200px;height:60px}</style>
            <main id="cadre"><div id="bloc">bloc</div><button id="bouton">0</button></main>
            <script>bouton.onclick = () => (bouton.textContent = Number(bouton.textContent) + 1);
            ${remplace ? 'addEventListener("pointerup", (e) => { if (e.target.id !== "bloc") return; const neuf = e.target.cloneNode(true); e.target.replaceWith(neuf); });' : ""}
            ${ajout}</script>`,
        }),
      );
      await page.goto("http://nu.localhost/");
      const milieu = async (ou: string) => {
        const r = (await page.locator(ou).boundingBox())!;
        return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
      };
      await jouer(page, `page nue, ${quoi} : bloc ${remplace ? "remplacé" : "gardé"}, appui ${quand}`, await milieu("#bloc"), await milieu("#bouton"), () => page.locator("#bouton").textContent(), { attente });
    });

// Le défilement vertical du mur ne doit pas changer : la même distance qu'avec la page actuelle, et
// le même effet pour l'appui qui suit. « de travers » : le doigt part un peu de côté avant de monter.
for (const [quoi, ajout] of VERSIONS)
  for (const [nom, travers, attente] of [["seul", false, null], ["de travers, seul", true, null], ["puis appui aussitôt", false, 0], ["puis appui 1 s après", false, 1000]] as const)
    test(`relevé, défilement vertical : ${quoi}, ${nom}`, async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 620 });
      await ecouter(page);
      await ouvrirAvec(page, ajout, GRAND_MUR);
      await accorder(page, true);
      await page.waitForTimeout(300);
      const mur = (await page.locator("#mur").boundingBox())!;
      const [x, y] = [mur.x + mur.width / 2, mur.y + mur.height * 0.8];
      const lire = () => page.evaluate(() => `défilé de ${Math.round(document.getElementById("mur")!.scrollTop)}, ${document.getElementById("voile")!.hidden ? "rien d'ouvert" : "une fiche ouverte"}`);
      const doigt = await page.context().newCDPSession(page);
      const contact = (type: string, touchPoints: object[]) => doigt.send("Input.dispatchTouchEvent", { type, touchPoints } as never);
      await page.evaluate(() => void ((window as unknown as Fenetre).releve = []));
      await contact("touchStart", [{ x, y }]);
      for (let i = 1; i <= 12; i++) {
        await contact("touchMove", [{ x: x + (travers ? Math.min(i, 3) * 4 : 0), y: y - (travers ? Math.max(0, i - 2) : i) * 15 }]);
        await page.waitForTimeout(12);
      }
      await contact("touchEnd", []);
      if (attente !== null) {
        await page.waitForTimeout(attente);
        const cible = await page.evaluate(() => {
          const r = [...document.querySelectorAll(".tuile")].map((t) => t.getBoundingClientRect()).find((r) => r.top > 150 && r.left > 300)!;
          return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
        });
        await page.touchscreen.tap(cible.x, cible.y);
      }
      await page.waitForTimeout(1500);
      const fin = await lire();
      const releve = await page.evaluate(() => (window as unknown as Fenetre).releve.filter((l) => !/ scroll /.test(l)));
      console.log(`\nRELEVE | défilement vertical : ${quoi}, ${nom} | ${fin}\n  ${releve.join("\n  ")}`);
    });
