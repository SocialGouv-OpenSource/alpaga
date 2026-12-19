// Pièces jointes reçues (#210) et image en grand (#238), relues pour la grille RGAA de la
// 0.3.0 (#138) : les contrôles ont un nom, et les textes des cartes et de la visionneuse
// restent lisibles, en clair comme en sombre (RGAA 3.2). Les cartes viennent de
// #support-utilisateurs, dans la démo : une image avec sa légende, un PDF, un export
// encore en cours d'analyse et un classeur refusé par l'antivirus.
import type { Page } from "@playwright/test";
import { contrastesFaibles, expect, focusDans, ouvrirDemo, sansNom, test } from "../outils";

/** Ouvre #support-utilisateurs, et rend sa conversation une fois les cartes affichées. */
async function ouvrirSupport(page: Page, mobile: boolean) {
  const canal = page.getByRole("button", { name: /^support-utilisateurs(,|$)/ }).first();
  if (mobile) await canal.tap();
  else await canal.click();
  const zone = mobile
    ? page.getByRole("region", { name: "#support-utilisateurs" })
    : page.getByRole("main", { name: "#support-utilisateurs" });
  await expect(zone.locator(".attachment", { hasText: "suivi-canaux.xlsm" })).toBeVisible();
  return zone;
}

// Les textes mesurés : nom, type, taille et état de chaque pièce jointe. Le type en
// pastille, à gauche de la carte (« PDF »), répète celui de la ligne du dessous, ou
// l'extension du nom : décoratif et caché aux lecteurs d'écran, il n'entre pas dans la
// RGAA (3.2, texte purement décoratif). Il est mesuré quand même : une personne
// malvoyante le lit aussi (#434). Sur un fichier refusé, la pastille montre une icône,
// sans texte à mesurer.
const TEXTES = ".attachment-type, .attachment-text, .msg-image-meta";

for (const theme of ["light", "dark"] as const) {
  test.describe(theme === "light" ? "thème clair" : "thème sombre", () => {
    test.use({ colorScheme: theme });

    test("pièces jointes reçues : contrôles nommés, textes bien contrastés (#210)", async ({
      page,
      depart,
      isMobile,
    }) => {
      await ouvrirDemo(page, depart);
      const zone = await ouvrirSupport(page, isMobile);
      expect(await sansNom(zone)).toEqual([]);
      expect(await contrastesFaibles(page, TEXTES), "textes des pièces jointes").toEqual([]);
    });

    test("image en grand : nommée, bien contrastée, le focus reste dedans (#238)", async ({
      page,
      depart,
      isMobile,
      suivant,
    }) => {
      test.skip(isMobile, "au téléphone, l'image en grand se relit avec #411, qui l'ouvre au doigt");
      await ouvrirDemo(page, depart);
      const zone = await ouvrirSupport(page, false);
      await zone.getByRole("button", { name: "Ouvrir plan-de-bascule.png" }).click();
      const visionneuse = page.getByRole("dialog", { name: "plan-de-bascule.png" });
      await expect(visionneuse.getByRole("button", { name: "Fermer" })).toBeFocused();
      expect(await sansNom(visionneuse)).toEqual([]);
      expect(await contrastesFaibles(page, ".viewer-bar"), "nom, auteur, heure et taille").toEqual([]);
      // Tab fait le tour de ses boutons sans en sortir (RGAA 12.8).
      for (let i = 0; i < 4; i++) {
        await page.keyboard.press(suivant);
        expect(await focusDans(visionneuse), `après ${i + 1} appuis sur ${suivant}`).toBe(true);
      }
    });
  });
}
