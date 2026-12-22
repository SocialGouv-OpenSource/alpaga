// ⌥ ↓ et ⌥ ↑ (Alt ↓ et Alt ↑ sous Windows et Linux) : le canal suivant ou précédent de la
// liste, comme dans Mattermost ; avec Maj, le prochain canal non lu (#648). Aucun essai de
// navigateur ne les jouait (#943). En démo, la liste de l'équipe ouverte se lit ainsi : cinq
// non-lus en tête (équipe-produit, incidents-prod, Marie Lefèvre, support-utilisateurs,
// annonces), puis migration-tchap, général, ouvert au lancement, café, prestataires, et
// trois conversations privées, Nadia Haddad en dernier.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const titre = (page: Page) => page.getByRole("heading", { level: 1 });
const saisie = (page: Page) => page.getByRole("textbox", { name: /^Message dans / });
const nonLus = (page: Page) =>
  canaux(page)
    .locator(".section")
    .filter({ has: page.getByRole("button", { name: "Non lus", exact: true }) });

test("⌥ ↓ et ⌥ ↑ : le canal suivant, puis le précédent, dans l'ordre de la liste, en bouclant aux deux bouts (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await expect(titre(page)).toHaveText(/général/);
  await page.keyboard.press("Alt+ArrowDown");
  await expect(titre(page)).toHaveText(/café/);
  await page.keyboard.press("Alt+ArrowDown");
  await expect(titre(page)).toHaveText(/prestataires/);
  await page.keyboard.press("Alt+ArrowUp");
  await expect(titre(page)).toHaveText(/café/);

  // Du dernier de la liste, ⌥ ↓ revient au premier ; du premier, ⌥ ↑ repart au dernier.
  await canaux(page).getByRole("button", { name: "Nadia Haddad", exact: true }).click();
  await expect(titre(page)).toHaveText(/Nadia Haddad/);
  await page.keyboard.press("Alt+ArrowDown");
  await expect(titre(page)).toHaveText(/équipe-produit/);
  await page.keyboard.press("Alt+ArrowUp");
  await expect(titre(page)).toHaveText(/Nadia Haddad/);
});

test("avec Maj : le canal non lu d'avant ou d'après, mentions et messages directs compris, sans s'arrêter sur les canaux lus (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await expect(titre(page)).toHaveText(/général/);
  // Vers le haut : migration-tchap, lu, est sauté.
  await page.keyboard.press("Alt+Shift+ArrowUp");
  await expect(titre(page)).toHaveText(/annonces/);
  await page.keyboard.press("Alt+Shift+ArrowUp");
  await expect(titre(page)).toHaveText(/support-utilisateurs/);
  await page.keyboard.press("Alt+Shift+ArrowUp");
  await expect(titre(page)).toHaveText(/Marie Lefèvre/);
  await page.keyboard.press("Alt+Shift+ArrowUp");
  await expect(titre(page)).toHaveText(/incidents-prod/);
  await page.keyboard.press("Alt+Shift+ArrowUp");
  await expect(titre(page)).toHaveText(/équipe-produit/);

  // Tout est lu : équipe-produit garde sa place en tête jusqu'au prochain canal ouvert (#857),
  // et les autres ont rejoint leur section, Marie Lefèvre la première, dans « Favoris ».
  await expect(nonLus(page).locator(".srow")).toHaveCount(1);
  await expect(nonLus(page).getByRole("button", { name: /, \d+ (non lus?|mentions?)$/ })).toHaveCount(0);
  // ⌥ ⇧ ↓ ne mène alors nulle part : le ⌥ ↓ qui suit part bien d'équipe-produit.
  await page.keyboard.press("Alt+Shift+ArrowDown");
  await page.keyboard.press("Alt+ArrowDown");
  await expect(titre(page)).toHaveText(/Marie Lefèvre/);
});

test("avec Maj, vers le bas : la liste boucle jusqu'au premier canal non lu (#943)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await expect(titre(page)).toHaveText(/général/);
  // Après général, plus aucun non-lu jusqu'au bout de la liste : on repart du début.
  await page.keyboard.press("Alt+Shift+ArrowDown");
  await expect(titre(page)).toHaveText(/équipe-produit/);
  await page.keyboard.press("Alt+Shift+ArrowDown");
  await expect(titre(page)).toHaveText(/incidents-prod/);
});

test("depuis la zone de saisie : seulement si elle est vide, et le focus y reste dans le canal d'arrivée (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await expect(saisie(page)).toBeFocused();
  await page.keyboard.type("Bonjour");
  // Du texte : ⌥ ↓ reste à la zone de saisie, où il déplace le curseur sur Mac.
  await page.keyboard.press("Alt+ArrowDown");
  await expect(titre(page)).toHaveText(/général/);
  await expect(saisie(page)).toHaveValue("Bonjour");

  // Vidée, le raccourci passe : on arrive dans café, le canal qui suit général, et pas plus
  // loin, ce qui serait le cas si le premier ⌥ ↓ avait changé de canal.
  await saisie(page).fill("");
  await page.keyboard.press("Alt+ArrowDown");
  await expect(titre(page)).toHaveText(/café/);
  await expect(saisie(page)).toBeFocused();
  await expect(saisie(page)).toHaveAccessibleName(/café/);
});
