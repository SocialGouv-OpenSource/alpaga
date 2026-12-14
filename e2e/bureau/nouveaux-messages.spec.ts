// « ↓ N nouveaux messages » (#358) : quand des messages arrivent pendant qu'on lit plus
// haut, un bouton le dit au-dessus de la zone de saisie et ramène en bas. Avec
// `?arrivees`, la démo fait écrire un collègue toutes les 4 secondes dans la conversation
// ouverte ; l'horloge de Playwright, arrêtée, les fait arriver une à une. Animations
// réduites : le bouton ramène en bas d'un coup, sans glissement à attendre.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

test.use({ reducedMotion: "reduce" });

const avecArrivees = (depart: string) => `${depart}${depart.includes("?") ? "&" : "?"}arrivees`;
const bouton = (zone: Locator) => zone.getByRole("button", { name: /^\d+ nouveaux? messages?$/ });
const arrives = (zone: Locator) => zone.getByText(/^Message arrivé pendant la lecture/);

/** Arrête l'horloge de la page : plus rien n'arrive sans `prochain`. */
async function arreter(page: Page) {
  const maintenant = await page.evaluate(() => Date.now());
  await page.clock.pauseAt(maintenant + 50);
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

/** Le prochain message du collègue, et ce que la démo fait juste après. */
async function prochain(page: Page) {
  await page.clock.runFor(4000);
  for (let pas = 0; pas < 5; pas++) await page.clock.runFor(100);
}

async function ouvrirCanal(page: Page, depart: string) {
  await page.clock.install();
  await ouvrirDemo(page, avecArrivees(depart));
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^migration-tchap(,|$)/ }).click();
  const canal = page.getByRole("main", { name: "#migration-tchap" });
  await expect(canal).toBeVisible();
  await arreter(page);
  return canal;
}

test("dans le canal : rien tant qu'on est en bas ; plus haut, le bouton compte les arrivées et ramène en bas", async ({
  page,
  depart,
}) => {
  const canal = await ouvrirCanal(page, depart);
  const zone = canal.locator(".scroller");
  // En bas, le message arrive sous les yeux : pas de bouton.
  await prochain(page);
  await expect(arrives(canal)).toHaveCount(1);
  await expect(bouton(page.locator("body"))).toHaveCount(0);
  // Plus haut dans la conversation.
  await defiler(zone, "haut");
  await prochain(page);
  await expect(bouton(page.locator("body"))).toHaveText("1 nouveau message");
  await prochain(page);
  await expect(bouton(page.locator("body"))).toHaveText("2 nouveaux messages");
  await bouton(page.locator("body")).click();
  await expect(bouton(page.locator("body"))).toHaveCount(0);
  await expect.poll(() => zone.evaluate((z) => Math.abs(z.scrollTop))).toBe(0);
  await expect(canal.getByRole("textbox", { name: "Message dans #migration-tchap" })).toBeFocused();
  // Revenu en bas à la main, le bouton s'en va aussi.
  await defiler(zone, "haut");
  await prochain(page);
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
  for (let pas = 0; pas < 5; pas++) await page.clock.runFor(100);
  await expect(canal.getByText("Je regarde ça tout de suite.")).toHaveCount(1);
  await expect(bouton(page.locator("body"))).toHaveCount(0);
});

test("dans un fil : le bouton compte les réponses arrivées pendant qu'on lit plus haut", async ({ page, depart }) => {
  const canal = await ouvrirCanal(page, depart);
  await canal.getByRole("button", { name: /^4 réponses/ }).click();
  const fil = page.getByRole("complementary", { name: "Fil de discussion" });
  await expect(fil).toBeVisible();
  await arreter(page);
  // Le fil s'allonge sous les yeux, assez pour remonter.
  for (let i = 0; i < 6; i++) await prochain(page);
  await expect(arrives(fil)).toHaveCount(6);
  await expect(bouton(fil)).toHaveCount(0);
  const zone = fil.locator(".rhs-list");
  await defiler(zone, "haut");
  await prochain(page);
  await expect(bouton(fil)).toHaveText("1 nouveau message");
  await bouton(fil).click();
  await expect(bouton(fil)).toHaveCount(0);
  await expect(fil.getByRole("textbox", { name: "Répondre dans le fil" })).toBeFocused();
  await expect
    .poll(() => zone.evaluate((z) => z.scrollHeight - z.scrollTop - z.clientHeight))
    .toBeLessThan(60);
});
