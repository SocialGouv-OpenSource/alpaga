// La fiche d'une personne au téléphone (#531), en mode démo : ses canaux en commun (#1815),
// dans la feuille du bas ; toucher l'un d'eux ferme la feuille et l'ouvre.
import { ciblesPetites, contrastesFaibles, expect, immobile, ouvrirDemo, sansNom, test } from "../outils";

test("toucher un canal en commun ferme la fiche et l'ouvre (#1815)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page
    .getByRole("region", { name: "Canaux" })
    .getByRole("button", { name: /^général(,|$)/ })
    .tap();
  const canal = page.getByRole("region", { name: "#général" });
  await canal.getByRole("button", { name: "Karim Benali", exact: true }).first().tap();
  const feuille = page.getByRole("dialog", { name: "Fiche de la personne" });
  const liste = feuille.getByRole("list").getByRole("button");
  await expect(liste.first()).toBeVisible();
  await expect(feuille.getByRole("heading", { level: 3 })).toHaveText(`Canaux en commun (${await liste.count()})`);

  const autre = liste.filter({ hasNotText: "général" }).first();
  const nom = await autre.locator(".person-card-channel-name").innerText();
  expect((await autre.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await autre.tap();
  await expect(feuille).toBeHidden();
  await expect(page.getByRole("region", { name: `#${nom}` })).toBeVisible();
});

const PERSONNE = "Sophie Martin";

test("« Envoyer un message » à une personne sans conversation : le premier message la crée (#2025)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const canaux = page.getByRole("region", { name: "Canaux" });
  await canaux.getByRole("button", { name: /^migration-tchap(,|$)/ }).tap();
  const canal = page.getByRole("region", { name: "#migration-tchap" });
  const ecrire = async () => {
    await canal.getByRole("button", { name: PERSONNE, exact: true }).first().tap();
    await page
      .getByRole("dialog", { name: "Fiche de la personne" })
      .getByRole("button", { name: "Envoyer un message" })
      .tap();
  };
  await ecrire();
  const debut = page.getByRole("region", { name: `Nouvelle conversation avec ${PERSONNE}` });
  await expect(debut.getByRole("heading", { level: 1 })).toBeFocused();
  await expect(page).toHaveTitle(new RegExp(`^${PERSONNE} `));
  await expect(canal, "le canal dessous ne se lit plus").toHaveAttribute("inert");

  // L’écran glisse encore : un bouton de 44 px s’y mesure à 43,99998.
  await immobile(page);
  expect(await sansNom(page)).toEqual([]);
  expect(await ciblesPetites(debut, 44)).toEqual([]);
  expect(await contrastesFaibles(page, ".m-channel:not([inert])")).toEqual([]);

  // Retour : la flèche, puis celui du système, ramènent au canal. Le texte commencé attend.
  const saisie = debut.getByRole("textbox", { name: `Message à ${PERSONNE}` });
  await saisie.fill("Bonjour Sophie.");
  await debut.getByRole("button", { name: "Retour", exact: true }).tap();
  await expect(debut).toBeHidden();
  await expect(canal.getByRole("heading", { level: 1 })).toBeFocused();
  await ecrire();
  await expect(saisie).toHaveValue("Bonjour Sophie.");
  await page.goBack();
  await expect(debut).toBeHidden();
  await expect(canal).not.toHaveAttribute("inert");

  await ecrire();
  await debut.getByRole("button", { name: "Envoyer", exact: true }).tap();
  const conversation = page.getByRole("region", { name: PERSONNE, exact: true });
  await expect(conversation.locator(".msg[data-id]")).toContainText("Bonjour Sophie.");
  await expect(debut).toBeHidden();
  await conversation.getByRole("button", { name: "Retour aux canaux" }).tap();
  await expect(canaux.getByRole("button", { name: PERSONNE, exact: true })).toBeVisible();
});

test("la recherche de personnes ouvre aussi la conversation à commencer, et Retour y revient (#2025)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: "Rechercher" }).tap();
  await page.getByRole("searchbox").or(page.getByRole("combobox")).first().fill("Sophie Mar");
  const personne = page.getByRole("button", { name: new RegExp(`${PERSONNE}.*Écrire`) });
  await personne.tap();
  const debut = page.getByRole("region", { name: `Nouvelle conversation avec ${PERSONNE}` });
  await expect(debut.getByRole("textbox", { name: `Message à ${PERSONNE}` })).toBeVisible();
  await expect(page.locator(".m-page"), "la recherche dessous ne se lit plus").toHaveAttribute("inert");
  await debut.getByRole("button", { name: "Retour", exact: true }).tap();
  await expect(debut).toBeHidden();
  await expect(personne).toBeFocused();
});
