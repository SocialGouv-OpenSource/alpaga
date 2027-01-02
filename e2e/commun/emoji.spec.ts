// Sélecteur d'emoji (#264), en mode démo, sur le bureau (Chromium, WebKit) et le téléphone
// (iPhone, Android) : recherche en français, insertion à la place du curseur, récents.
import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());

/** Ouvre #général et met le focus dans sa zone de saisie. */
async function saisieDeGeneral(page: Page, mobile: boolean) {
  await toucher(page.getByRole("button", { name: /^général(,|$)/ }), mobile);
  const zone = mobile ? page.getByRole("region", { name: "#général" }) : page.getByRole("main", { name: "#général" });
  const saisie = zone.getByRole("textbox", { name: "Message dans #général" });
  await toucher(saisie, mobile);
  return { zone, saisie };
}

test("sélecteur d'emoji : chercher « pouce », l'insérer, puis le retrouver dans les récents", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const { zone, saisie } = await saisieDeGeneral(page, isMobile);
  await page.keyboard.type("Bravo ");
  const bouton = zone.getByRole("button", { name: "Insérer un emoji" });
  await toucher(bouton, isMobile);
  await expect(bouton).toHaveAttribute("aria-expanded", "true");
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  const recherche = selecteur.getByRole("combobox", { name: "Rechercher un emoji" });
  // Au bureau, la recherche a le focus ; au téléphone, le clavier cacherait la grille.
  if (isMobile) await recherche.tap();
  else await expect(recherche).toBeFocused();
  await page.keyboard.type("pouce");
  const premier = selecteur.getByRole("option").first();
  await expect(premier).toHaveAccessibleName("pouce vers le haut");
  // 🤏 (Emoji 12) aussi, après : un témoin gris (♟️) cachait sur Mac les emojis d’Emoji 11 et après.
  await expect(selecteur.getByRole("option", { name: "pouce et index rapprochés" })).toBeVisible();
  await expect(selecteur.getByRole("status")).toHaveText(/^\d+ emojis? trouvés?$/);
  await page.keyboard.press("Enter");
  await expect(selecteur).toBeHidden();
  await expect(saisie).toHaveValue("Bravo 👍");

  // À la réouverture, l'emoji est en tête, dans « Récents ».
  await toucher(bouton, isMobile);
  await expect(selecteur.getByRole("group", { name: "Récents" }).getByRole("option", { name: "pouce vers le haut" })).toBeVisible();
  if (isMobile) {
    // Un appui ailleurs le ferme.
    await saisie.tap();
    await expect(selecteur).toBeHidden();
  } else {
    // Au clavier : la flèche du bas passe à la ligne suivante, Échap ferme et rend le focus.
    await expect(recherche).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(recherche).toHaveAttribute("aria-activedescendant", /.+/);
    await page.keyboard.press("Escape");
    await expect(selecteur).toBeHidden();
    await expect(saisie).toBeFocused();
    await expect(bouton).toHaveAttribute("aria-expanded", "false");
  }
});

test("sélecteur d'emoji : un clic sur un emoji l'insère à la place du curseur", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const { zone, saisie } = await saisieDeGeneral(page, isMobile);
  await page.keyboard.type("ab");
  await page.keyboard.press("ArrowLeft");
  await toucher(zone.getByRole("button", { name: "Insérer un emoji" }), isMobile);
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  await toucher(selecteur.getByRole("button", { name: "Smileys et émotions" }), isMobile);
  await toucher(selecteur.getByRole("option", { name: "visage rieur", exact: true }), isMobile);
  await expect(selecteur).toBeHidden();
  await expect(saisie).toHaveValue("a😀b");
});

test("téléphone : le focus entre dans le sélecteur sans ouvrir le clavier, Échap le rend au bouton (#320)", async ({
  page,
  depart,
  isMobile,
}) => {
  test.skip(!isMobile, "au bureau, la recherche prend le focus : essais précédents");
  await ouvrirDemo(page, depart);
  const { zone } = await saisieDeGeneral(page, isMobile);
  // La saisie a le focus, clavier ouvert : le sélecteur le prend, et le clavier se ferme.
  const bouton = zone.getByRole("button", { name: "Insérer un emoji" });
  await bouton.tap();
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  await expect(selecteur).toBeVisible();
  // Le cadre a le focus : un lecteur d'écran annonce la fenêtre, et aucun champ n'ouvre le clavier.
  await expect(selecteur).toBeFocused();
  // Échap, d'un clavier branché, le ferme où que soit le focus dedans.
  await page.keyboard.press("Tab");
  await expect(selecteur.getByRole("combobox", { name: "Rechercher un emoji" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(selecteur).toBeHidden();
  await expect(bouton).toBeFocused();
  await expect(bouton).toHaveAttribute("aria-expanded", "false");
  // Rouvert, puis Échap depuis le cadre.
  await bouton.press("Enter");
  await expect(selecteur).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(selecteur).toBeHidden();
  await expect(bouton).toBeFocused();
});

test("codes :nom: : suggestions pendant la frappe, et un code complet devient son emoji (#286)", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const { saisie } = await saisieDeGeneral(page, isMobile);
  await page.keyboard.type("Bravo :pou");
  const liste = page.getByRole("listbox", { name: "Emojis" });
  const premier = liste.getByRole("option").first();
  await expect(premier).toHaveAccessibleName(/^pouce vers le haut/i);
  await expect(saisie).toHaveAttribute("aria-expanded", "true");
  if (isMobile) await premier.tap();
  else await page.keyboard.press("Enter");
  await expect(liste).toBeHidden();
  await expect(saisie).toHaveValue("Bravo 👍 ");

  // Un code complet devient son emoji au deux-points final, une fois la liste chargée.
  await page.keyboard.type("et :+1");
  await expect(liste).toBeVisible();
  await page.keyboard.type(": merci");
  await expect(saisie).toHaveValue("Bravo 👍 et 👍 merci");

  // Ni dans une heure ni dans une adresse.
  await page.keyboard.type(" à 10:30 sur https://exemple.fr");
  await expect(liste).toBeHidden();
  await expect(saisie).toHaveValue("Bravo 👍 et 👍 merci à 10:30 sur https://exemple.fr");
  if (!isMobile) {
    // Échap ferme la liste, qui ne revient qu'avec un autre code.
    await page.keyboard.type(" :coe");
    await expect(liste).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(liste).toBeHidden();
    await page.keyboard.type("u");
    await expect(liste).toBeHidden();
  }
});

test("une heure écrite avec une espace, « 14 :30 », n'ouvre pas la liste : Entrée envoie (#2051)", async ({ page, depart, isMobile }) => {
  test.skip(isMobile, "au téléphone, Entrée va à la ligne");
  await ouvrirDemo(page, depart);
  const { zone, saisie } = await saisieDeGeneral(page, isMobile);
  const liste = page.getByRole("listbox", { name: "Emojis" });
  // Témoin : la liste est prête, et s'ouvre pour un vrai nom, même en chiffres.
  await page.keyboard.type("Parfait :100");
  await expect(liste).toBeVisible();
  // Espace ordinaire, insécable, insécable étroite.
  for (const heure of ["14 :30", "15\u00a0:30", "16\u202f:30"]) {
    await saisie.fill("");
    await page.keyboard.type(`Point à ${heure}`);
    await expect(liste).toBeHidden();
    await page.keyboard.press("Enter");
    await expect(saisie).toHaveValue("");
    await expect(zone.locator(".msg[data-id]").last()).toContainText(`Point à ${heure}`);
  }
});

test("emoji, raccourci et mention insérés comme une frappe, que le clavier du téléphone suit (#298)", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirDemo(page, depart);
  const { saisie } = await saisieDeGeneral(page, isMobile);
  // Une insertion par l'édition du navigateur s'annonce par un événement « input », comme
  // une frappe : le clavier d'iOS le suit pour sa barre de suggestions. Écrire la valeur
  // directement ne l'émet pas, et iOS gardait l'ancien mot.
  await saisie.evaluate((el) => {
    const w = window as unknown as { insertions: string[] };
    w.insertions = [];
    el.addEventListener("input", (e) => {
      const frappe = e as InputEvent;
      // Plus d'une unité de texte : pas une touche tapée ici (rien que de l'ASCII), mais une insertion.
      if (frappe.inputType === "insertText" && (frappe.data ?? "").length > 1) w.insertions.push(frappe.data ?? "");
    });
  });
  const insertions = () => page.evaluate(() => (window as unknown as { insertions: string[] }).insertions);

  await page.keyboard.type("Bravo :pou");
  const emojis = page.getByRole("listbox", { name: "Emojis" });
  await expect(emojis.getByRole("option").first()).toHaveAccessibleName(/^pouce vers le haut/i);
  if (isMobile) await emojis.getByRole("option").first().tap();
  else await page.keyboard.press("Enter");
  await expect(saisie).toHaveValue("Bravo 👍 ");

  // Raccourci, puis Retour arrière qui rend le texte tapé (#258).
  await page.keyboard.type(":) ");
  await expect(saisie).toHaveValue("Bravo 👍 🙂 ");
  await page.keyboard.press("Backspace");
  await expect(saisie).toHaveValue("Bravo 👍 :) ");

  await page.keyboard.type("@soph");
  const personnes = page.getByRole("listbox", { name: "Personnes à mentionner" });
  const sophie = personnes.getByRole("option", { name: /Sophie Martin/ });
  if (isMobile) await sophie.tap();
  else await sophie.click();
  await expect(personnes).toBeHidden();
  await expect(saisie).toHaveValue("Bravo 👍 :) @Sophie Martin ");
  await expect(saisie).toBeFocused();
  expect(await insertions()).toEqual(["👍 ", "🙂", ":)", "@Sophie Martin "]);
  // La frappe continue derrière la mention.
  await page.keyboard.type("merci");
  await expect(saisie).toHaveValue("Bravo 👍 :) @Sophie Martin merci");
});

/**
 * Ce que fait le clavier du téléphone hors des touches (#227) : remplacer `debut`–`fin` par
 * `texte`, avec l’événement « input » qu’il envoie. La valeur passe par le prototype, que
 * React ne surveille pas : il voit le changement et appelle onChange, comme pour le clavier.
 */
async function clavier(saisie: Locator, debut: number, fin: number, texte: string, type: string) {
  await saisie.evaluate(
    (el, { debut, fin, texte, type }) => {
      const zone = el as HTMLTextAreaElement;
      const valeur = zone.value.slice(0, debut) + texte + zone.value.slice(fin);
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")?.set?.call(zone, valeur);
      zone.setSelectionRange(debut + texte.length, debut + texte.length);
      const data = type.startsWith("delete") ? null : texte;
      zone.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: type, data }));
    },
    { debut, fin, texte, type },
  );
}

test("codes :nom: : ni la correction ni l’emoji du clavier du téléphone ne les gâchent (#227)", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirDemo(page, depart);
  const { saisie } = await saisieDeGeneral(page, isMobile);
  const liste = page.getByRole("listbox", { name: "Emojis" });
  const longueur = async () => (await saisie.inputValue()).length;

  // Gboard, au deux-points final : il efface « thumbsup » d’un coup, puis insère sa
  // correction et le deux-points ensemble.
  await page.keyboard.type("Bravo :thumbsup");
  await expect(liste).toBeVisible();
  await clavier(saisie, 7, 15, "", "deleteContentBackward");
  await clavier(saisie, 7, 7, "thumbs up:", "insertText");
  await expect(saisie).toHaveValue("Bravo 👍");

  // iPhone : la correction remplace le mot, puis le deux-points arrive seul.
  await page.keyboard.type(" et :thumbsup");
  await expect(liste).toBeVisible();
  let fin = await longueur();
  await clavier(saisie, fin - 8, fin, "thumbs up", "insertReplacementText");
  await page.keyboard.type(":");
  await expect(saisie).toHaveValue("Bravo 👍 et 👍");

  // Gboard, emoji de sa barre de suggestions : le deux-points d’ouverture ne reste pas devant lui.
  await page.keyboard.type(" :thumbsup");
  await expect(liste).toBeVisible();
  fin = await longueur();
  await clavier(saisie, fin - 8, fin, "", "deleteContentBackward");
  await clavier(saisie, fin - 8, fin - 8, " 👍", "insertText");
  await expect(saisie).toHaveValue("Bravo 👍 et 👍 👍");

  // Tapé tel quel, avec un blanc, « :thumbs up: » reste du texte.
  await page.keyboard.type(" :thumbs up:");
  await expect(saisie).toHaveValue("Bravo 👍 et 👍 👍 :thumbs up:");
});

test("codes :nom: : la composition du clavier du téléphone ne les gâche pas non plus (#227)", async ({
  page,
  depart,
  isMobile,
  browserName,
}) => {
  test.skip(browserName !== "chromium", "composition simulée par le protocole de Chromium");
  await ouvrirDemo(page, depart);
  const { saisie } = await saisieDeGeneral(page, isMobile);
  const liste = page.getByRole("listbox", { name: "Emojis" });
  // Gboard sur un vrai téléphone : le mot en cours de frappe est une composition, soulignée.
  // Les mêmes appels que lui passent par le moteur de saisie de Chromium.
  const cdp = await page.context().newCDPSession(page);
  const composer = async (...etapes: string[]) => {
    for (const texte of etapes) {
      await cdp.send("Input.imeSetComposition", { text: texte, selectionStart: texte.length, selectionEnd: texte.length });
    }
  };

  // L’emoji de sa barre de suggestions finit la composition à la place du mot.
  await page.keyboard.type("Bravo :");
  await composer("th", "thumbsup");
  await expect(liste).toBeVisible();
  await cdp.send("Input.insertText", { text: "👍" });
  await expect(saisie).toHaveValue("Bravo 👍");

  // Sa correction finit la composition, puis le deux-points arrive seul.
  await page.keyboard.type(" et :");
  await composer("th", "thumbsup", "thumbs up");
  await cdp.send("Input.insertText", { text: "thumbs up" });
  await page.keyboard.type(":");
  await expect(saisie).toHaveValue("Bravo 👍 et 👍");
});

test("au doigt : les catégories du sélecteur d’emoji font 44 px de haut, sans vide entre elles (#227)", async ({
  page,
  depart,
  isMobile,
}) => {
  test.skip(!isMobile, "le doigt, au téléphone");
  await ouvrirDemo(page, depart);
  const { zone } = await saisieDeGeneral(page, isMobile);
  await zone.getByRole("button", { name: "Insérer un emoji" }).tap();
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  const smileys = await selecteur.getByRole("button", { name: "Smileys et émotions" }).boundingBox();
  const personnes = await selecteur.getByRole("button", { name: "Personnes et corps" }).boundingBox();
  expect(smileys?.height).toBeGreaterThanOrEqual(44);
  expect(smileys?.width).toBeGreaterThanOrEqual(36);
  expect(Math.abs((personnes?.x ?? 0) - (smileys?.x ?? 0) - (smileys?.width ?? 0))).toBeLessThan(1);
});


test("sélecteur d'emoji : choisir une couleur de peau, retenue à la réouverture (#792)", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const { zone, saisie } = await saisieDeGeneral(page, isMobile);
  const bouton = zone.getByRole("button", { name: "Insérer un emoji" });
  await toucher(bouton, isMobile);
  const selecteur = page.getByRole("dialog", { name: "Emoji" });
  const teinte = selecteur.getByRole("button", { name: /^Couleur de peau/ });
  await expect(teinte).toHaveAccessibleName("Couleur de peau\u00a0: par défaut");
  await toucher(teinte, isMobile);
  await expect(teinte).toHaveAttribute("aria-expanded", "true");
  const rangee = selecteur.getByRole("group", { name: "Couleur de peau" });
  const mate = rangee.getByRole("button", { name: "Peau légèrement mate" });
  // Au clavier, le focus entre sur la teinte en cours.
  if (!isMobile) await expect(rangee.getByRole("button", { name: "Par défaut" })).toBeFocused();
  await toucher(mate, isMobile);
  await expect(rangee).toBeHidden();
  await expect(teinte).toHaveAccessibleName("Couleur de peau\u00a0: peau légèrement mate");
  if (!isMobile) await expect(teinte).toBeFocused();

  const recherche = selecteur.getByRole("combobox", { name: "Rechercher un emoji" });
  await toucher(recherche, isMobile);
  await page.keyboard.type("pouce");
  await expect(selecteur.getByRole("option").first()).toHaveAccessibleName("pouce vers le haut, peau légèrement mate");
  await toucher(selecteur.getByRole("option").first(), isMobile);
  await expect(saisie).toHaveValue("👍🏽");

  // Retenue : à la réouverture, la main est toujours de cette teinte.
  await toucher(bouton, isMobile);
  await expect(selecteur.getByRole("button", { name: /^Couleur de peau/ })).toHaveAccessibleName(
    "Couleur de peau\u00a0: peau légèrement mate",
  );
});
