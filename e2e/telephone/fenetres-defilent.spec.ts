// Fenêtres plus hautes que l'écran (#1467, RGAA 10.4 et 13.9) : au doigt, on atteint leur bas.
// Chaque fenêtre s'ouvre par son bouton, dans trois écrans : petit téléphone, paysage, et petit
// téléphone clavier ouvert (la zone visible rétrécit, --app-h la suit). Dans Chromium, un vrai
// toucher fait défiler. Le WebKit des essais n'en a pas : on y déroule ce qu'un doigt peut
// dérouler (`auto` ou `scroll`), jamais `hidden`, qui trompait les essais précédents.
import type { CDPSession, Page } from "@playwright/test";
import { expect, immobile, ouvrirDemo, test } from "../outils";

const ECRANS = {
  "petit téléphone": { width: 375, height: 667 },
  paysage: { width: 740, height: 360 },
  "clavier ouvert": { width: 375, height: 330 },
};

const compte = (nom: string) => async (page: Page) => {
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
  await page.getByRole("region", { name: "Compte" }).getByRole("button", { name: nom }).tap();
};
const equipe = (nom: string) => async (page: Page) => {
  await page.locator(".m-head-team").tap();
  await page.locator(".m-sheet").getByRole("button", { name: nom }).tap();
};
const ouvrirCanal = async (page: Page) => {
  await page.getByRole("button", { name: /^migration-tchap(,|$)/ }).first().tap();
  await expect(page.locator(".m-channel")).toBeVisible();
};
const canal = (nom: string) => async (page: Page) => {
  await ouvrirCanal(page);
  await page.locator(".m-head-room").tap();
  await page.locator(".m-sheet").getByRole("button", { name: nom }).tap();
};
const message = (nom: string) => async (page: Page) => {
  await ouvrirCanal(page);
  await page.locator(".m-channel .msg[data-id]").last().getByRole("button", { name: "Plus d’actions" }).focus();
  await page.keyboard.press("Enter");
  await page.locator(".m-sheet").getByRole("button", { name: nom }).tap();
};

/** Ce qui ouvre chaque fenêtre du téléphone, depuis la liste des canaux. */
const FENETRES: Record<string, (page: Page) => Promise<void>> = {
  "Aller à…": (page) => page.locator(".m-jump").tap(),
  "Mon compte": compte("Mon compte"),
  Notifications: compte("Notifications"),
  Apparence: compte("Apparence"),
  "À propos d’Alpaga": compte("À propos d’Alpaga"),
  "Parcourir les canaux": equipe("Parcourir les canaux"),
  "Nouveau canal": equipe("Créer un canal"),
  "Inviter dans l’équipe": equipe("Inviter des personnes"),
  "Paramètres de l’équipe": equipe("Paramètres de l’équipe"),
  "Tout marquer comme lu": equipe("Tout marquer comme lu"),
  "Paramètres du canal": canal("Paramètres du canal"),
  "Quitter le canal": canal("Quitter le canal"),
  "Nouvelle section": async (page) => {
    await canal("Ranger dans…")(page);
    await page.locator(".m-sheet").getByRole("button", { name: "Nouvelle section…" }).tap();
  },
  "Transférer le message": message("Transférer…"),
  "Me le rappeler": message("Me le rappeler…"),
  "Signaler le message": message("Signaler…"),
  "Supprimer le message": message("Supprimer"),
  "Créer un sondage": async (page) => {
    await ouvrirCanal(page);
    await page.locator(".m-channel").getByRole("button", { name: "Créer un sondage" }).tap();
  },
};

/** De combien de pixels le bas de la fenêtre dépasse de l'écran, hors des listes qui défilent seules. */
const reste = (page: Page) =>
  page.evaluate(() => {
    const defile = (e: Element) => /auto|scroll/.test(getComputedStyle(e).overflowY);
    const fenetre = document.querySelector(".overlay .dialog")!;
    let bas = fenetre.getBoundingClientRect().bottom;
    for (const e of fenetre.querySelectorAll("*")) {
      let liste = e.parentElement!;
      while (liste !== fenetre && !defile(liste)) liste = liste.parentElement!;
      if (liste === fenetre && e.getClientRects().length && !e.closest(".sr-only"))
        bas = Math.max(bas, e.getBoundingClientRect().bottom);
    }
    return Math.max(0, Math.round(bas - document.querySelector(".overlay")!.getBoundingClientRect().bottom));
  });

/**
 * Un vrai doigt qui glisse de bas en haut. Pas `Input.synthesizeScrollGesture`, plus court : il ne
 * fait rien défiler dans le Chromium de Linux, celui de la CI.
 */
async function glisser(doigt: CDPSession, x: number, de: number, a: number) {
  const toucher = (type: "touchStart" | "touchMove" | "touchEnd", touchPoints: { x: number; y: number }[]) =>
    doigt.send("Input.dispatchTouchEvent", { type, touchPoints });
  await toucher("touchStart", [{ x, y: de }]);
  for (let i = 1; i <= 10; i++) await toucher("touchMove", [{ x, y: de + ((a - de) * i) / 10 }]);
  await toucher("touchEnd", []);
}

/** Déroule jusqu'en bout tout ce qui défile dans la fenêtre. */
const auBout = (page: Page) =>
  page.evaluate(() => {
    for (const e of document.querySelectorAll(".overlay, .overlay *"))
      if (/auto|scroll/.test(getComputedStyle(e).overflowY)) e.scrollTop = e.scrollHeight;
  });

/** Fait défiler jusqu'au bout, au doigt, puis dit ce qui reste hors de l'écran. */
async function descendre(page: Page, doigt: CDPSession | null): Promise<number> {
  const { width, height } = page.viewportSize()!;
  if (doigt) {
    // Un vrai doigt (Chromium) : une liste sous le doigt défile d'abord ; le geste suivant fait
    // suivre la fenêtre. Les gestes prennent du temps, la mise en page a le temps de se poser.
    for (let i = 0; i < 20 && (await reste(page)) > 1; i++) await glisser(doigt, width / 2, height * 0.8, height * 0.2);
    return reste(page);
  }
  // WebKit (pas de vrai toucher) : on déroule en attendant que le bas devienne atteignable — pas 20
  // tours instantanés, qui passaient sur une mise en page encore en retard après le changement de
  // taille et manquaient le bas (#1579). La réussite du poll fait foi (ne pas re-mesurer après, la
  // page pourrait avoir bougé entre-temps) ; s'il expire, le bas reste vraiment hors d'atteinte (un
  // vrai défaut) et on rend ce qui manque.
  try {
    await expect
      .poll(async () => {
        await auBout(page);
        return reste(page);
      })
      .toBeLessThanOrEqual(1);
    return 0;
  } catch {
    return reste(page);
  }
}

for (const [ecran, taille] of Object.entries(ECRANS))
  test(`${ecran} : le bas de chaque fenêtre s'atteint au doigt`, async ({ page, depart, browserName }) => {
    test.slow();
    const doigt = browserName === "chromium" ? await page.context().newCDPSession(page) : null;
    const coupees: string[] = [];
    let longues = 0;
    for (const [nom, ouvrir] of Object.entries(FENETRES)) {
      await page.setViewportSize({ width: 375, height: 667 });
      await ouvrirDemo(page, depart);
      await ouvrir(page);
      await expect(page.locator(".overlay .dialog"), nom).toBeVisible();
      await page.setViewportSize(taille);
      await expect.poll(() => page.locator(".overlay").evaluate((e) => e.clientHeight), nom).toBe(taille.height);
      await immobile(page);
      if ((await reste(page)) > 1) longues++;
      const manque = await descendre(page, doigt);
      if (manque > 1) coupees.push(`${nom} : ${manque} px hors d'atteinte`);
    }
    expect(coupees).toEqual([]);
    // Sans aucune fenêtre longue, l'essai ne prouverait rien.
    expect(longues).toBeGreaterThan(0);
  });
