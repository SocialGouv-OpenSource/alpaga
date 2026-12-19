// « ↓ N nouveaux messages » (#358) : quand des messages arrivent pendant qu'on lit plus
// haut, un bouton le dit au-dessus de la zone de saisie et ramène en bas. Avec
// `?arrivees`, la démo fait écrire un collègue toutes les 4 secondes dans la conversation
// ouverte ; l'horloge de Playwright, arrêtée, les fait arriver une à une. L'essai attend
// chaque arrivée, et non un temps écoulé : il ne dépend ni de la vitesse de la machine,
// ni de l'instant où l'horloge s'est arrêtée (#446). Ni de l'heure du lancement : le
// bouton compte les messages des autres plus récents que le dernier vu en bas, et la démo
// date les siens d'aujourd'hui, de 8 h 30 à 11 h 32. Avant 11 h 32, les plus tardifs
// seraient encore à venir, et compteraient (#481) : l'horloge part donc d'un après-midi.
// Animations réduites : le bouton ramène en bas d'un coup, sans glissement à attendre.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

test.use({ reducedMotion: "reduce" });

/**
 * Le 15 décembre 2026 à 15 h, à l'heure de la machine, qui est aussi celle de la page :
 * après le dernier message de la démo (11 h 32), et loin de minuit.
 */
const APRES_MIDI = new Date(2026, 11, 15, 15, 0);

const avecArrivees = (depart: string) => `${depart}${depart.includes("?") ? "&" : "?"}arrivees`;
const bouton = (zone: Locator) => zone.getByRole("button", { name: /^\d+ nouveaux? messages?$/ });
const arrives = (zone: Locator) => zone.getByText(/^Message arrivé pendant la lecture/);

/**
 * Arrête l'horloge de la page : plus rien n'arrive sans `prochain`. Elle tourne encore
 * entre la lecture de l'heure et l'arrêt : sur une machine lente, plus que la marge, et
 * l'arrêt viserait un instant passé (#446). L'heure est alors relue, et l'arrêt redemandé.
 */
async function arreter(page: Page) {
  for (let essai = 1; ; essai++) {
    const maintenant = await page.evaluate(() => Date.now());
    try {
      await page.clock.pauseAt(maintenant + 50);
      return;
    } catch (erreur) {
      if (essai === 10 || !String(erreur).includes("Cannot fast-forward to the past")) throw erreur;
    }
  }
}

/** 500 ms par pas de 100 ms : ce que la démo fait tout de suite arrive, et la page le montre. */
async function laisserFaire(page: Page) {
  for (let pas = 0; pas < 5; pas++) await page.clock.runFor(100);
}

/**
 * Fait défiler `zone` tout en haut ou tout en bas, et attend que la page l'ait vu :
 * l'évènement de défilement arrive après le déplacement, à l'image suivante.
 */
async function defiler(zone: Locator, vers: "haut" | "bas") {
  await zone.evaluate(
    (z, vers) =>
      new Promise<void>((fini) => {
        // Le fil du canal est en colonne inversée : 0 en bas, négatif en remontant.
        const inverse = getComputedStyle(z).flexDirection === "column-reverse";
        const bas = inverse ? 0 : z.scrollHeight - z.clientHeight;
        const haut = inverse ? -(z.scrollHeight - z.clientHeight) : 0;
        const but = vers === "bas" ? bas : haut;
        if (Math.abs(z.scrollTop - but) < 1) return fini();
        z.addEventListener("scroll", () => fini(), { once: true });
        z.scrollTo({ top: but });
      }),
    vers,
  );
}

/**
 * Le prochain message du collègue dans `zone`, puis ce que l'app fait juste après. Le
 * temps passe par pas de 100 ms jusqu'à ce que le message soit affiché, 5 s au plus pour
 * un message toutes les 4 s : un seul arrive, où qu'en soit la minuterie.
 */
async function prochain(page: Page, zone: Locator) {
  const avant = await arrives(zone).count();
  for (let pas = 0; pas < 50 && (await arrives(zone).count()) === avant; pas++) await page.clock.runFor(100);
  await laisserFaire(page);
}

/**
 * Ouvre #migration-tchap, l'horloge partie de `APRES_MIDI` puis arrêtée : la minuterie
 * des arrivées part de l'arrêt, et rien n'arrive avant le premier `prochain`.
 */
async function ouvrirCanal(page: Page, depart: string) {
  await page.clock.install({ time: APRES_MIDI });
  await ouvrirDemo(page, avecArrivees(depart));
  await arreter(page);
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  await laisserFaire(page);
  const canal = page.getByRole("main", { name: "#migration-tchap" });
  await expect(canal).toBeVisible();
  return canal;
}

test("dans le canal : rien tant qu'on est en bas ; plus haut, le bouton compte les arrivées et ramène en bas", async ({
  page,
  depart,
}) => {
  const canal = await ouvrirCanal(page, depart);
  const zone = canal.locator(".scroller");
  // En bas, le message arrive sous les yeux : pas de bouton.
  await prochain(page, canal);
  await expect(arrives(canal)).toHaveCount(1);
  await expect(bouton(page.locator("body"))).toHaveCount(0);
  // Plus haut dans la conversation.
  await defiler(zone, "haut");
  await prochain(page, canal);
  await expect(bouton(page.locator("body"))).toHaveText("1 nouveau message");
  await prochain(page, canal);
  await expect(bouton(page.locator("body"))).toHaveText("2 nouveaux messages");
  await bouton(page.locator("body")).click();
  await expect(bouton(page.locator("body"))).toHaveCount(0);
  await expect.poll(() => zone.evaluate((z) => Math.abs(z.scrollTop))).toBe(0);
  await expect(canal.getByRole("textbox", { name: "Message dans #migration-tchap" })).toBeFocused();
  // Revenu en bas à la main, le bouton s'en va aussi.
  await defiler(zone, "haut");
  await prochain(page, canal);
  await expect(bouton(page.locator("body"))).toHaveText("1 nouveau message");
  await defiler(zone, "bas");
  await expect(bouton(page.locator("body"))).toHaveCount(0);
});

test("ses propres messages ne comptent pas", async ({ page, depart }) => {
  const canal = await ouvrirCanal(page, depart);
  const zone = canal.locator(".scroller");
  await defiler(zone, "haut");
  const saisie = canal.getByRole("textbox", { name: "Message dans #migration-tchap" });
  await saisie.fill("Je regarde ça tout de suite.");
  await saisie.press("Enter");
  await laisserFaire(page);
  await expect(canal.getByText("Je regarde ça tout de suite.")).toHaveCount(1);
  await expect(bouton(page.locator("body"))).toHaveCount(0);
});

test("dans un fil : le bouton compte les réponses arrivées pendant qu'on lit plus haut", async ({ page, depart }) => {
  const canal = await ouvrirCanal(page, depart);
  await canal.getByRole("button", { name: /^4 réponses/ }).click();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await expect(fil).toBeVisible();
  // Le fil s'allonge sous les yeux, assez pour remonter.
  for (let i = 0; i < 6; i++) await prochain(page, fil);
  await expect(arrives(fil)).toHaveCount(6);
  await expect(bouton(fil)).toHaveCount(0);
  const zone = fil.locator(".rhs-list");
  await defiler(zone, "haut");
  await prochain(page, fil);
  await expect(bouton(fil)).toHaveText("1 nouveau message");
  await bouton(fil).click();
  await expect(bouton(fil)).toHaveCount(0);
  await expect(fil.getByRole("textbox", { name: "Répondre dans le fil" })).toBeFocused();
  await expect
    .poll(() => zone.evaluate((z) => z.scrollHeight - z.scrollTop - z.clientHeight))
    .toBeLessThan(60);
});
