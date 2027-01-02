// Les membres d'un canal (#941) : les voir, changer un rôle, retirer quelqu'un, inviter une
// personne par l'annuaire ou par son adresse e-mail. Les droits suivent ceux de Tchap : dans la
// démo, vous êtes administrateur partout, sauf dans « annonces », où vous êtes simple membre.
import type { Locator, Page } from "@playwright/test";
import { expect, guetter, ouvrirDemo, test } from "../outils";

async function ouvrirCanal(page: Page, nom: string) {
  await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: new RegExp(`^${nom}(,|$)`) }).click();
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(nom) })).toBeVisible();
}

/** Ouvre le panneau « Membres » du canal ouvert, par le nombre de membres de l'en-tête. */
async function ouvrirMembres(page: Page) {
  await page.getByRole("main").getByRole("button", { name: /^Membres du canal/ }).click();
  const panneau = page.getByRole("complementary", { name: "Membres" });
  await expect(panneau.getByRole("listitem").first()).toBeVisible();
  return panneau;
}

/** Ouvre « Inviter des personnes » par le menu du canal ouvert. */
async function ouvrirInviter(page: Page) {
  await page.getByTitle("Gérer le canal").click();
  await page.getByRole("menuitem", { name: "Inviter des personnes" }).click();
  const fenetre = page.getByRole("dialog", { name: "Inviter des personnes" });
  await expect(fenetre.getByRole("searchbox", { name: "Nom ou adresse e-mail" })).toBeFocused();
  return fenetre;
}

const membre = (panneau: Locator, nom: string) => panneau.getByRole("listitem").filter({ hasText: nom });

test("le panneau « Membres » : vous, les rôles, le filtre (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const panneau = await ouvrirMembres(page);
  await expect(panneau).toContainText("#général");
  const presents = panneau.getByRole("list", { name: "7 membres" });
  await expect(presents.getByRole("listitem")).toHaveCount(7);
  await expect(presents.getByRole("listitem").first()).toContainText("Vous (vous)");
  await expect(membre(panneau, "Vous").locator(".role-tag")).toHaveText("Admin");
  await expect(membre(panneau, "Julie Moreau").locator(".role-tag")).toHaveText("Modérateur");
  await expect(membre(panneau, "Karim Benali").locator(".role-tag")).toHaveCount(0);
  // On ne se gère pas soi-même.
  await expect(panneau.getByRole("button", { name: "Gérer Vous" })).toHaveCount(0);

  const filtre = panneau.getByRole("searchbox", { name: "Filtrer les membres" });
  await filtre.fill("lefevre");
  await expect(panneau.getByRole("listitem")).toHaveCount(1);
  await expect(panneau.getByRole("listitem")).toContainText("Marie Lefèvre");
  await filtre.fill("personne de ce nom");
  await expect(panneau.getByText("Aucun membre ne correspond.")).toBeVisible();
});

test("changer un rôle : modérateur d'un clic, administrateur après confirmation, et sans retour (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const panneau = await ouvrirMembres(page);
  const karim = membre(panneau, "Karim Benali");
  const gerer = panneau.getByRole("button", { name: "Gérer Karim Benali" });
  await expect(gerer).toHaveAttribute("aria-expanded", "false");
  await gerer.click();
  await expect(gerer).toHaveAttribute("aria-expanded", "true");
  // Simple membre : les deux autres rôles sont proposés, pas le sien.
  await expect(karim.getByRole("button", { name: "Repasser simple membre" })).toHaveCount(0);
  await karim.getByRole("button", { name: "Nommer modérateur" }).click();
  await expect(karim.locator(".role-tag")).toHaveText("Modérateur");
  // Les actions se referment une fois le rôle changé.
  await expect(gerer).toHaveAttribute("aria-expanded", "false");

  await gerer.click();
  await expect(karim.getByRole("button", { name: "Repasser simple membre" })).toBeVisible();
  await karim.getByRole("button", { name: "Nommer administrateur" }).click();
  // Premier clic : rien n'est fait, la conséquence est dite.
  await expect(karim).toContainText("Sans retour pour vous : un administrateur ne peut pas en rétrograder un autre.");
  await expect(karim.locator(".role-tag")).toHaveText("Modérateur");
  await karim.getByRole("button", { name: "Confirmer : nommer administrateur" }).click();
  await expect(karim.locator(".role-tag")).toHaveText("Admin");
  // Comme annoncé : un administrateur ne se gère plus.
  await expect(gerer).toHaveCount(0);
});

test("retirer un membre : après confirmation, il sort de la liste et du compte de l'en-tête (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "incidents-prod");
  const compte = page.getByRole("main").getByRole("button", { name: /^Membres du canal/ });
  await expect(compte).toHaveAccessibleName("Membres du canal : 14 membres");
  const panneau = await ouvrirMembres(page);
  await expect(panneau.getByRole("list", { name: "7 membres" })).toBeVisible();
  const sophie = membre(panneau, "Sophie Martin");
  await panneau.getByRole("button", { name: "Gérer Sophie Martin" }).click();
  await sophie.getByRole("button", { name: "Retirer du canal" }).click();
  // Premier clic : la personne est toujours là.
  await expect(sophie.getByRole("button", { name: "Confirmer : retirer du canal" })).toBeVisible();
  await expect(compte).toHaveAccessibleName("Membres du canal : 14 membres");
  await sophie.getByRole("button", { name: "Confirmer : retirer du canal" }).click();
  await expect(sophie).toHaveCount(0);
  await expect(panneau.getByRole("list", { name: "6 membres" })).toBeVisible();
  await expect(compte).toHaveAccessibleName("Membres du canal : 13 membres");
});

test("au clavier : rôle changé ou membre retiré, le focus reste dans la liste et c'est annoncé (#1918)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "incidents-prod");
  const panneau = await ouvrirMembres(page);
  const dits = await guetter(page.locator('.live-region[role="status"]'));
  const presser = async (nom: string) => {
    await panneau.getByRole("button", { name: nom, exact: true }).focus();
    await page.keyboard.press("Enter");
  };

  await presser("Gérer Karim Benali");
  await presser("Nommer modérateur");
  await expect(membre(panneau, "Karim Benali").locator(".role-tag")).toHaveText("Modérateur");
  await expect(panneau.getByRole("button", { name: "Gérer Karim Benali" })).toBeFocused();
  await expect.poll(dits).toContainEqual(expect.stringMatching(/Nouveau rôle de Karim Benali\s: modérateur\./));

  await presser("Gérer Sophie Martin");
  await presser("Retirer du canal");
  await presser("Confirmer : retirer du canal");
  await expect(membre(panneau, "Sophie Martin")).toHaveCount(0);
  // Le voisin prend le focus : on continue sans retraverser la page.
  await expect(panneau.getByRole("button", { name: /^Gérer / }).and(page.locator(":focus"))).toHaveCount(1);
  await expect.poll(dits).toContainEqual(expect.stringContaining("Sophie Martin ne fait plus partie du canal."));
});

test("simple membre du canal : ni rôle à changer, ni personne à retirer, ni invitation (#941)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  await ouvrirCanal(page, "annonces");
  const panneau = await ouvrirMembres(page);
  await expect(membre(panneau, "Vous").locator(".role-tag")).toHaveCount(0);
  await expect(panneau.getByRole("button", { name: /^Gérer / })).toHaveCount(0);
  await expect(panneau.getByRole("button", { name: "Inviter" })).toHaveCount(0);
  await expect(panneau).toContainText("Seuls les modérateurs et les administrateurs de ce canal peuvent y inviter.");

  const fenetre = await ouvrirInviter(page);
  await expect(fenetre).toContainText(
    "Seuls les modérateurs et les administrateurs de ce canal peuvent y inviter des personnes.",
  );
  await fenetre.getByRole("searchbox", { name: "Nom ou adresse e-mail" }).fill("Camille");
  await expect(fenetre.locator(".browse-row").getByRole("button", { name: "Inviter" })).toBeDisabled();
});

test("inviter par l'annuaire : la personne passe dans « Invités, pas encore entrés », et l'invitation s'annule (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const fenetre = await ouvrirInviter(page);
  await expect(fenetre).toContainText("Dans #général");
  const recherche = fenetre.getByRole("searchbox", { name: "Nom ou adresse e-mail" });
  const rangees = fenetre.locator(".browse-row");

  // Sans rien taper : les personnes connues qui ne sont pas dans le canal (#1582).
  await expect(fenetre).toContainText("Personnes que vous connaissez");
  await expect(rangees).toHaveCount(1);
  await expect(rangees).toContainText("Nadia Haddad");

  // Quelqu'un du canal ne s'invite pas deux fois.
  await recherche.fill("Karim");
  await expect(rangees).toHaveCount(1);
  await expect(rangees).toContainText("Déjà membre");
  await expect(rangees.getByRole("button")).toHaveCount(0);

  await recherche.fill("inconnu au bataillon");
  await expect(fenetre.getByText("Personne ne correspond dans l’annuaire Tchap. Essayez avec son adresse e-mail.")).toBeVisible();

  await recherche.fill("camille");
  await expect(rangees).toHaveCount(1);
  await expect(rangees).toContainText("Camille Roux");
  await rangees.getByRole("button", { name: "Inviter" }).click();
  await expect(rangees).toContainText("Invité ✓");
  await expect(rangees.getByRole("button")).toHaveCount(0);
  await fenetre.getByRole("button", { name: "Terminé" }).click();
  await expect(fenetre).toBeHidden();

  const panneau = await ouvrirMembres(page);
  const invites = panneau.getByRole("list", { name: "Invités, pas encore entrés" });
  await expect(invites.getByRole("listitem")).toHaveCount(1);
  await expect(invites.getByRole("listitem")).toContainText("Camille Roux");
  // Une personne invitée n'est pas encore membre : le compte ne bouge pas.
  await expect(panneau.getByRole("list", { name: "7 membres" })).toBeVisible();

  // Rouverte, la fenêtre sait que l'invitation est partie.
  const rouverte = await ouvrirInviter(page);
  await rouverte.getByRole("searchbox", { name: "Nom ou adresse e-mail" }).fill("camille");
  await expect(rouverte.locator(".browse-row")).toContainText("Déjà invité");
  await rouverte.getByRole("button", { name: "Terminé" }).click();

  // Pour une invitée, pas de rôle à donner : seulement « Annuler l'invitation », confirmé.
  await panneau.getByRole("button", { name: "Gérer Camille Roux" }).click();
  const camille = membre(panneau, "Camille Roux");
  await expect(camille.getByRole("button", { name: /^Nommer / })).toHaveCount(0);
  await camille.getByRole("button", { name: "Annuler l’invitation" }).click();
  await camille.getByRole("button", { name: "Confirmer : annuler l’invitation" }).click();
  await expect(invites).toHaveCount(0);
  await expect(panneau.getByRole("list", { name: "7 membres" })).toBeVisible();
});

test("inviter un externe : refusé dans un canal fermé, jusqu'à l'ouverture définitive du canal (#941)", async ({
  page,
  depart,
}) => {
  await ouvrirDemo(page, depart);
  const fenetre = await ouvrirInviter(page);
  await expect(fenetre).toContainText("Les règles d’accès de Tchap s’appliquent.");
  const recherche = fenetre.getByRole("searchbox", { name: "Nom ou adresse e-mail" });
  const rangees = fenetre.locator(".browse-row");
  await recherche.fill("durand");
  await expect(rangees).toContainText("Paul Durand (prestataire)");
  await expect(rangees.locator(".ext-tag")).toHaveText("EXT");
  await expect(rangees).toContainText("Fermé aux externes");
  await expect(rangees.getByRole("button")).toHaveCount(0);
  await expect(fenetre).toContainText("Ce canal est fermé aux externes. Vous pouvez l’ouvrir, mais c’est définitif");

  // Ouvrir le canal aux externes demande deux clics : le premier ne change rien.
  await fenetre.getByRole("button", { name: "Ouvrir le canal aux externes" }).click();
  await expect(rangees).toContainText("Fermé aux externes");
  await fenetre.getByRole("button", { name: "Confirmer : ouvrir définitivement" }).click();
  await expect(fenetre).toContainText("Canal ouvert aux externes.");
  await expect(fenetre.getByRole("button", { name: /externes/ })).toHaveCount(0);
  await rangees.getByRole("button", { name: "Inviter" }).click();
  await expect(rangees).toContainText("Invité ✓");

  // Une adresse hors de l'État, sans compte Tchap : l'invitation part par e-mail.
  await recherche.fill("partenaire@exemple.test");
  await expect(rangees).toHaveCount(1);
  await expect(rangees).toContainText("Pas encore de compte Tchap : l’invitation partira par e-mail");
  await rangees.getByRole("button", { name: "Inviter" }).click();
  await expect(rangees).toContainText("E-mail envoyé ✓");

  await fenetre.getByRole("button", { name: "Terminé" }).click();
  // L'en-tête du canal dit désormais qu'il accueille des externes.
  await expect(page.getByRole("main").locator("header")).toContainText("externes autorisés");
});

test("inviter : l'annuaire arrive sans déplacer les personnes connues, même avec un externe (#1582)", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = await ouvrirInviter(page);
  const rangee = (nom: string) => fenetre.locator(".browse-row").filter({ hasText: nom });
  await fenetre.getByRole("searchbox", { name: "Nom ou adresse e-mail" }).fill("le");
  await expect(rangee("Marie Lefèvre")).toBeVisible();
  const avant = await rangee("Marie Lefèvre").boundingBox();
  await expect(rangee("Nora Lemoine")).toContainText("Fermé aux externes");
  await expect(fenetre).toContainText("Ce canal est fermé aux externes.");
  expect(await rangee("Marie Lefèvre").boundingBox()).toEqual(avant);
});

test("inviter un externe : l'avertissement s'accorde avec le canal", async ({ page, depart }) => {
  await ouvrirDemo(page, depart);
  const fenetre = await ouvrirInviter(page);
  await fenetre.getByRole("searchbox", { name: "Nom ou adresse e-mail" }).fill("durand");
  await expect(fenetre).toContainText("Tchap ne permet pas de le refermer ensuite.");
});
