// Branche d'essai seulement : ce que la page reçoit quand un doigt balaie la fiche, puis touche
// « Précédent ». Rien n'est jugé ici : chaque cas écrit une ligne « RELEVE » et ses événements.

import { type Page } from "@playwright/test";
import { test } from "./outils";
import { ouvrirParc, panneau, viser } from "./parc-page";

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
type Geste = { attente?: number; arret?: number; balayage?: boolean; deux?: boolean };
/** Le balayage, puis l'appui, puis un second ; `lire` dit où en est la page après chacun. */
async function jouer(page: Page, nom: string, depart: Point, bouton: Point, lire: () => Promise<string | null>, { attente = 0, arret = 0, balayage = true, deux = false }: Geste) {
  await page.evaluate(() => void ((window as unknown as Fenetre).releve = []));
  const doigt = await page.context().newCDPSession(page);
  const contact = (type: string, touchPoints: object[]) => doigt.send("Input.dispatchTouchEvent", { type, touchPoints } as never);
  if (balayage) {
    await contact("touchStart", [depart]);
    for (let i = 1; i <= 12; i++) {
      await contact("touchMove", [{ x: depart.x - 25 * i, y: depart.y + (10 * i) / 12 }]);
      await page.waitForTimeout(12);
    }
    if (arret) await page.waitForTimeout(arret);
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

type Cas = Geste & { nom: string; css?: string; reduit?: boolean; muet?: boolean; code?: [string, string]; surLePanneau?: boolean };
const CAS: Cas[] = [
  { nom: "témoin : sans balayage", balayage: false },
  { nom: "appui aussitôt" },
  { nom: "appui 400 ms après", attente: 400 },
  { nom: "appui 1 s après", attente: 1000 },
  { nom: "appui 2,5 s après", attente: 2500 },
  { nom: "deux appuis de suite", deux: true },
  { nom: "animations réduites", reduit: true },
  { nom: "doigt arrêté 200 ms avant de se lever", arret: 200 },
  // Le relevé écoute le toucher, ce que la page ne fait pas : ce cas dit s'il change quelque chose.
  { nom: "sans aucune écoute", muet: true },
  // Le balayage remplace la fiche pendant que le doigt se lève : l'élément touché disparaît.
  { nom: "doigt posé sur le panneau, qui reste", surLePanneau: true },
  { nom: "fiche remplacée après le geste", attente: 120, code: ["bouger(dx < 0 ? 1 : -1);", "setTimeout(() => bouger(dx < 0 ? 1 : -1), 60);"] },
  { nom: "touch-action: none", css: "#scene,#mur,#panneau,#panneau *{touch-action:none!important}" },
  { nom: "touch-action: pan-y partout", css: "#panneau *{touch-action:pan-y!important}" },
  { nom: "panneau sans défilement", css: "#panneau{overflow:hidden!important}" },
];

for (const { nom, css, reduit, muet, code, surLePanneau, ...geste } of CAS)
  test(`relevé, le PARC : ${nom}`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 960 });
    if (reduit) await page.emulateMedia({ reducedMotion: "reduce" });
    if (!muet) await ecouter(page);
    await ouvrirParc(page);
    // La même page, qui laisse lire sa garde contre le clic d'un balayage.
    let corps = await page.evaluate(() => fetch("mur.js").then((r) => r.text()));
    if (code) {
      if (!corps.includes(code[0])) throw new Error("code introuvable");
      corps = corps.replace(...code);
    }
    corps += "\nwindow.lireRetenu = () => retenu;\n";
    // Posée après celle d'`ouvrirParc` : la dernière route posée passe la première.
    await page.route("**/mur.js", (route) => route.fulfill({ body: corps, contentType: "text/javascript; charset=utf-8" }));
    await page.reload();
    await page.locator("html[data-pret=oui]").waitFor();
    if (css) await page.evaluate((regle) => { const s = new CSSStyleSheet(); s.replaceSync(regle); document.adoptedStyleSheets = [s]; }, css);

    await page.locator(".tuile").nth(9).tap();
    const [bx, by] = await viser(page, "Précédent");
    const b = (await panneau(page).boundingBox())!;
    const depart = { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    if (surLePanneau) {
      // Un point du panneau lui-même, entre deux de ses blocs.
      const y = await page.evaluate(([x, haut, bas]) => {
        for (let y = haut + 20; y < bas; y++) if (document.elementFromPoint(x, y)?.id === "panneau") return y;
        return null;
      }, [depart.x, b.y, b.y + b.height] as const);
      if (y === null) throw new Error("aucun point nu");
      depart.y = y + 2;
    }
    await jouer(page, `le PARC : ${nom}`, depart, { x: bx, y: by }, () => panneau(page).locator(".pages span").textContent(), geste);
  });

// Une page nue, sans notre code : un bloc qui se balaie, un bouton qui compte ses clics, et les mêmes
// `touch-action`. « remplacé » : le bloc touché est changé au lever du doigt, comme la fiche.
for (const remplace of [false, true])
  for (const [quand, attente] of [["aussitôt", 0], ["1 s après", 1000]] as const)
    test(`relevé, page nue : bloc ${remplace ? "remplacé" : "gardé"}, appui ${quand}`, async ({ page }) => {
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
            ${remplace ? 'addEventListener("pointerup", (e) => { if (e.target.id !== "bloc") return; const neuf = e.target.cloneNode(true); e.target.replaceWith(neuf); });' : ""}</script>`,
        }),
      );
      await page.goto("http://nu.localhost/");
      const milieu = async (ou: string) => {
        const r = (await page.locator(ou).boundingBox())!;
        return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
      };
      await jouer(page, `page nue : bloc ${remplace ? "remplacé" : "gardé"}, appui ${quand}`, await milieu("#bloc"), await milieu("#bouton"), () => page.locator("#bouton").textContent(), { attente });
    });
