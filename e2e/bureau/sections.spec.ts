// Sections personnelles de la liste des canaux, comme les catégories de Mattermost : en créer
// une, vide ou avec un canal, la renommer, la supprimer. Aucune n'avait d'essai de
// navigateur (#943) ; leur tri a le sien (`tri-sections.spec.ts`), le glisser aussi
// (`glisser-canal.spec.ts`). En démo, « Migration Mattermost » est une section personnelle.
import type { Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const canaux = (page: Page) => page.getByRole("navigation", { name: "Canaux" });
const section = (page: Page, nom: string) =>
  canaux(page)
    .locator(".section")
    .filter({ has: page.getByRole("button", { name: nom, exact: true }) });
const titres = (page: Page) => canaux(page).getByRole("heading", { level: 3 });
const fenetre = (page: Page, nom: string) => page.getByRole("dialog", { name: nom });
/** Ce qui est dit aux lecteurs d'écran sans se voir (#1922). */
const annonce = (page: Page) => page.locator(".live-region .sr-only");
const options = (page: Page, nom: string) =>
  canaux(page).getByRole("button", { name: `Options de la section ${nom}`, exact: true });

test("« Nouvelle section… » du bouton « Créer » : le nom est obligatoire, la section arrive au-dessus de « Canaux » (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: "Créer", exact: true }).click();
  await page.getByRole("menu", { name: "Créer" }).getByRole("menuitem", { name: "Nouvelle section…" }).click();
  const nom = fenetre(page, "Nouvelle section").getByRole("textbox", { name: "Nom de la section" });
  const creer = fenetre(page, "Nouvelle section").getByRole("button", { name: "Créer" });
  await expect(nom).toBeFocused();
  await expect(creer).toBeDisabled();
  // Des espaces ne font pas un nom.
  await nom.fill("   ");
  await expect(creer).toBeDisabled();
  await nom.fill("Projets");
  await creer.click();
  await expect(fenetre(page, "Nouvelle section")).toBeHidden();
  await expect(annonce(page)).toHaveText("Section « Projets » créée.");

  // Vide, elle se voit quand même, avec ses propres actions, juste avant « Canaux ».
  await expect(section(page, "Projets").locator(".srow")).toHaveCount(0);
  await expect(titres(page)).toHaveText(["Non lus", "Migration Mattermost", "Projets", "Canaux", "Messages directs"]);
  await options(page, "Projets").click();
  await expect(
    page.getByRole("menu", { name: "Section Projets" }).getByRole("menuitem", { name: "Renommer…" }),
  ).toBeVisible();
});

test("« Nouvelle section… » du menu d'un canal : la fenêtre dit quel canal y sera rangé, et il y est (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await canaux(page).getByRole("button", { name: "Options de café" }).click();
  await page.getByRole("menuitem", { name: "Nouvelle section…" }).click();
  await expect(fenetre(page, "Nouvelle section")).toContainText("café y sera rangé.");
  await fenetre(page, "Nouvelle section").getByRole("textbox", { name: "Nom de la section" }).fill("Détente");
  // Entrée vaut « Créer ».
  await page.keyboard.press("Enter");
  await expect(fenetre(page, "Nouvelle section")).toBeHidden();
  await expect(annonce(page)).toHaveText("Section « Détente » créée. café y est rangé.");
  await expect(section(page, "Détente").getByRole("button", { name: "café", exact: true })).toBeVisible();
  await expect(section(page, "Canaux").getByRole("button", { name: "café", exact: true })).toHaveCount(0);
});

test("« Renommer… » : le nom actuel est proposé, rien à enregistrer tant qu'il n'a pas changé, puis la section garde ses canaux (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await options(page, "Migration Mattermost").click();
  await page
    .getByRole("menu", { name: "Section Migration Mattermost" })
    .getByRole("menuitem", { name: "Renommer…" })
    .click();
  const nom = fenetre(page, "Renommer la section").getByRole("textbox", { name: "Nom de la section" });
  const enregistrer = fenetre(page, "Renommer la section").getByRole("button", { name: "Enregistrer" });
  await expect(nom).toHaveValue("Migration Mattermost");
  await expect(enregistrer).toBeDisabled();
  await nom.fill("Bascule vers Tchap");
  await enregistrer.click();
  await expect(fenetre(page, "Renommer la section")).toBeHidden();
  await expect(annonce(page)).toHaveText("Section « Migration Mattermost » renommée « Bascule vers Tchap ».");

  await expect(titres(page).filter({ hasText: "Migration Mattermost" })).toHaveCount(0);
  await expect(
    section(page, "Bascule vers Tchap").getByRole("button", { name: /^migration-tchap(,|$)/ }),
  ).toBeVisible();
  // Son menu suit le nouveau nom.
  await options(page, "Bascule vers Tchap").click();
  await expect(page.getByRole("menu", { name: "Section Bascule vers Tchap" })).toBeVisible();
});

test("« Supprimer la section… » : « Annuler » la garde ; supprimée, ses canaux retournent dans « Canaux » (#943)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const ouvrir = async () => {
    await options(page, "Migration Mattermost").click();
    await page
      .getByRole("menu", { name: "Section Migration Mattermost" })
      .getByRole("menuitem", { name: "Supprimer la section…" })
      .click();
  };
  const fen = fenetre(page, "Supprimer la section");

  await ouvrir();
  await expect(fen.getByRole("heading", { name: "Supprimer la section ?" })).toBeVisible();
  await expect(fen).toContainText("Migration Mattermost");
  await expect(fen).toContainText("Ses canaux retournent dans Canaux");
  await fen.getByRole("button", { name: "Annuler" }).click();
  await expect(fen).toBeHidden();
  await expect(
    section(page, "Migration Mattermost").getByRole("button", { name: /^migration-tchap(,|$)/ }),
  ).toBeVisible();

  await ouvrir();
  await fen.getByRole("button", { name: "Supprimer", exact: true }).click();
  await expect(fen).toBeHidden();
  await expect(annonce(page)).toHaveText("Section « Migration Mattermost » supprimée.");
  await expect(titres(page)).toHaveText(["Non lus", "Canaux", "Messages directs"]);
  await expect(section(page, "Canaux").getByRole("button", { name: /^migration-tchap(,|$)/ })).toBeVisible();
  // Son canal non lu reste en tête, dans « Non lus », et rejoint « Canaux » une fois lu.
  await expect(section(page, "Non lus").getByRole("button", { name: "support-utilisateurs, 2 non lus" })).toBeVisible();
});

test("« Descendre » puis « Monter » : la section change de place, et c'est dit (#1922)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const choisir = async (geste: string) => {
    await options(page, "Migration Mattermost").click();
    await page
      .getByRole("menu", { name: "Section Migration Mattermost" })
      .getByRole("menuitem", { name: geste, exact: true })
      .click();
  };
  await choisir("Descendre");
  await expect(titres(page)).toHaveText(["Non lus", "Canaux", "Migration Mattermost", "Messages directs"]);
  await expect(annonce(page)).toHaveText("Section « Migration Mattermost » descendue d’un cran.");
  await choisir("Monter");
  await expect(titres(page)).toHaveText(["Non lus", "Migration Mattermost", "Canaux", "Messages directs"]);
  await expect(annonce(page)).toHaveText("Section « Migration Mattermost » montée d’un cran.");
});
