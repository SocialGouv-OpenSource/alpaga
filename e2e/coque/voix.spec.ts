// Ce que la page du PARC dit pendant qu'une phrase attend son texte. Le micro est simulé, et
// l'essai répond à la place du moteur : rien n'est écouté ni reconnu.

import { type Page } from "@playwright/test";
import { contraste, expect, test } from "./outils";
import { DEMO, accorder, champ, commander, dicter, direLaTaille, etat, GRAND_MUR, guetter, messages, moteurDe, ouvrirParc, panneau, phrase, recharger, simulerLeMicro } from "./parc-page";

const ENTENDU = "Zoom sur, Bel vais d’air";
const VERIFIE = "Je vérifie le nom, un instant…";
const REFUSEE = "Phrase non lue\u00a0: j’en lis encore d’autres. Attendez un instant.";
const micro = (page: Page) => page.locator("#micro");

/** Aussi large que celle de Linux, sur tous les postes : celle du Mac cache ce qui déborde ailleurs. */
const LARGE = 'Verdana, "DejaVu Sans", sans-serif';

async function ecouter(page: Page, police = "") {
  await simulerLeMicro(page);
  await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix: true });
  await micro(page).click();
  await moteurDe(page)({ etat: "pret" });
  await expect(etat(page)).toContainText("À l’écoute");
  if (police) await page.evaluate((police) => void (document.body.style.fontFamily = police), police);
  // Ce que la page dit et refait à partir d'ici : ses messages, et chaque remplissage du panneau.
  await page.evaluate(() => {
    const vu = window as unknown as { dits: string[]; remplis: number };
    vu.dits.length = vu.remplis = 0;
    new MutationObserver(() => vu.remplis++).observe(document.getElementById("panneau")!, { childList: true });
  });
}
const dits = (page: Page) => page.evaluate(() => (window as unknown as { dits: string[] }).dits);
const remplis = (page: Page) => page.evaluate(() => (window as unknown as { remplis: number }).remplis);
/** Du son sans la pause qui finirait la phrase : un bruit, ou quelqu'un qui commence à parler. */
const commencer = (page: Page) =>
  page.evaluate(() => {
    const { port } = (window as unknown as { noeud: { port: { onmessage(e: { data: Float32Array }): void } } }).noeud;
    for (let i = 0; i < 2; i++) port.onmessage({ data: new Float32Array(1024).fill(0.2) });
  });
/** Une phrase, un premier texte qui ne donne rien, et la seconde lecture demandée. */
async function relire(page: Page, rang = 1) {
  await dicter(page);
  await moteurDe(page)({ etat: "texte", rang, texte: ENTENDU, seconde: false });
  expect((await messages(page)).at(-1)).toMatchObject({ genre: "relire", rang });
}

for (const [width, height] of [[1280, 760], [3840, 2160]] as const)
  test.describe(`${width} × ${height}`, () => {
    test.use({ viewport: { width, height } });

    test("la seconde lecture se dit, et ni un bruit ni une autre phrase ne l'efface", async ({ page }) => {
      await ecouter(page);
      const doux = await etat(page).evaluate((el) => getComputedStyle(el).color);
      const haut = () => page.locator("#mur").evaluate((el) => el.getBoundingClientRect().height);
      const avant = await haut();
      await relire(page);
      await expect(etat(page)).toHaveText(VERIFIE);
      // La couleur du texte principal, pas la douce ; et tout se lit, sans que le mur bouge.
      const couleurs = await etat(page).evaluate((el) => [getComputedStyle(el).color, getComputedStyle(document.body).color]);
      expect(couleurs[0]).toBe(couleurs[1]);
      expect(couleurs[0]).not.toBe(doux);
      expect(await contraste(etat(page))).toBeGreaterThanOrEqual(7);
      await expect(etat(page)).toBeInViewport({ ratio: 1 });
      expect(await haut()).toBe(avant);
      await commencer(page);
      await dicter(page);
      await expect(etat(page)).toHaveText(VERIFIE);
      await moteurDe(page)({ etat: "texte", rang: 1, texte: "Zoome sur Belvédère.", seconde: true });
      await expect(panneau(page)).toHaveAccessibleName("Belvédère");
      // L'attente s'annonce une fois. « Lecture de la phrase… » se lit, sans s'annoncer ; la fiche
      // aussi, que le focus annonce en y entrant.
      await expect(phrase(page)).toHaveText(/^Entendu «\s?Zoome sur Belvédère\.\s?»\. Fiche ouverte/);
      await expect(panneau(page)).toBeFocused();
      expect(await dits(page)).toEqual([VERIFIE]);
    });

    test("le bouton du micro montre l'attente par une forme, et garde son libellé", async ({ page }) => {
      await page.emulateMedia({ reducedMotion: "reduce" });
      await ecouter(page);
      const voyant = micro(page).locator("i");
      const forme = () =>
        voyant.evaluate((el) => {
          const { backgroundColor, borderTopWidth, animationName } = getComputedStyle(el);
          return { plein: backgroundColor !== "rgba(0, 0, 0, 0)", trait: parseFloat(borderTopWidth) > 0, animationName };
        });
      // Au pixel : WebKit arrondit les textes au soixante-quatrième.
      const cadre = async () => Object.values((await micro(page).boundingBox())!).map(Math.round);
      const taille = await cadre();
      expect(await forme()).toEqual({ plein: true, trait: false, animationName: "none" });
      await dicter(page);
      expect(await forme()).toEqual({ plein: false, trait: true, animationName: "none" });
      expect(await cadre()).toEqual(taille);
      await expect(micro(page)).toHaveAccessibleName("Micro ouvert, couper");
      await page.emulateMedia({ reducedMotion: "no-preference" });
      expect((await forme()).animationName).toBe("attente");
      // Toujours cliquable : il coupe, et n'attend plus rien.
      await micro(page).click();
      await expect(etat(page)).toHaveText("Micro coupé.");
      await expect(micro(page)).toHaveAccessibleName("Parler");
      await expect(micro(page)).not.toHaveAttribute("data-attente");
    });

    test("l'ordre répété pendant la seconde lecture n'ouvre la fiche qu'une fois", async ({ page }) => {
      await ecouter(page);
      const moteur = moteurDe(page);
      await relire(page);
      await dicter(page);
      await moteur({ etat: "texte", rang: 1, texte: "Zoome sur Belvédère.", seconde: true });
      await expect(panneau(page)).toHaveAccessibleName("Belvédère");
      const [ouverte, reponse] = [await remplis(page), await phrase(page).textContent()];
      expect(ouverte).toBe(1);
      // Mal entendu lui aussi, il se vérifie, puis la phrase d'avant revient.
      await moteur({ etat: "texte", rang: 2, texte: ENTENDU, seconde: false });
      await expect(etat(page)).toHaveText(VERIFIE);
      await moteur({ etat: "texte", rang: 2, texte: "Belvédère.", seconde: true });
      // Le focus est déjà dans la fiche : c'est l'état qui répond.
      await expect(etat(page)).toHaveText(reponse!);
      expect(await remplis(page)).toBe(1);
      await expect(panneau(page)).toHaveAccessibleName("Belvédère");
      // Redit plus tard, un autre ordre s'exécute comme avant.
      await dicter(page);
      await moteur({ etat: "texte", rang: 3, texte: "Zoome sur Bigorneau.", seconde: false });
      await expect(panneau(page)).toHaveAccessibleName("Bigorneau");
    });
  });

test("l'ordre répété, commencé avant que la fiche s'ouvre et fini après, ne la rouvre pas", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  await relire(page);
  await commencer(page);
  await moteur({ etat: "texte", rang: 1, texte: "Zoome sur Belvédère.", seconde: true });
  await expect(panneau(page)).toHaveAccessibleName("Belvédère");
  const reponse = await phrase(page).textContent();
  await dicter(page);
  await moteur({ etat: "texte", rang: 2, texte: "Zoome sur Belvédère.", seconde: false });
  await expect(etat(page)).toHaveText(reponse!);
  expect(await remplis(page)).toBe(1);
});

test("« suivant », dit deux fois de suite, avance deux fois", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  await dicter(page);
  await moteur({ etat: "texte", rang: 1, texte: "Suivant.", seconde: false });
  const premier = await panneau(page).getAttribute("aria-label") ?? (await panneau(page).textContent());
  await page.locator(".option").first().click();
  const depart = await panneau(page).locator("h2").textContent();
  await dicter(page);
  await dicter(page);
  await moteur({ etat: "texte", rang: 2, texte: "Suivant.", seconde: false });
  const apres = await panneau(page).locator("h2").textContent();
  await moteur({ etat: "texte", rang: 3, texte: "Suivant.", seconde: false });
  const enfin = await panneau(page).locator("h2").textContent();
  expect(new Set([premier, depart, apres, enfin]).size).toBe(4);
});

test("refusée faute de place : la page le dit, et la phrase d'avant garde sa seconde lecture", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  for (let i = 0; i < 4; i++) await dicter(page);
  await moteur({ etat: "texte", rang: 4, texte: "", trop: true });
  await expect(etat(page)).toHaveText(REFUSEE);
  // Ni un bruit, ni une phrase vide n'effacent ce message tant qu'une autre attend.
  await commencer(page);
  await moteur({ etat: "texte", rang: 1, texte: "", seconde: false });
  await expect(etat(page)).toHaveText(REFUSEE);
  await moteur({ etat: "texte", rang: 2, texte: "", seconde: false });
  await moteur({ etat: "texte", rang: 3, texte: ENTENDU, seconde: false });
  await expect(etat(page)).toHaveText(VERIFIE);
  await expect(micro(page)).toHaveAttribute("data-attente", "");
  await moteur({ etat: "texte", rang: 3, texte: "Zoome sur Belvédère.", seconde: true });
  await expect(panneau(page)).toHaveAccessibleName("Belvédère");
  await expect(micro(page)).not.toHaveAttribute("data-attente");
});

/** Tout ce que la page porte, vu ou non : son code, ses champs, ce qu'elle garde, ce qu'elle annonce. */
const porte = (page: Page) =>
  page.evaluate(() => {
    window.dispatchEvent(new Event("pagehide"));
    const champs = [...document.querySelectorAll("input")].map((champ) => champ.value);
    return [document.title, document.documentElement.outerHTML, ...champs, JSON.stringify(sessionStorage), ...(window as unknown as { dits: string[] }).dits].join("\n");
  });

test("sans ordre compris, aucun mot entendu n'est dans la page", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  const MOTS = /philom|girafe|trombone/i;
  let rang = 0;
  const dire = async (texte: string, seconde = false) => {
    if (!seconde) {
      await dicter(page);
      rang += 1;
    }
    await moteur({ etat: "texte", rang, texte, seconde });
    expect(await porte(page), texte).not.toMatch(MOTS);
  };
  // Quelques mots, ou un verbe d'ordre : la page fait relire, puis dit qu'elle n'a pas compris.
  for (const texte of ["Philomène, la girafe.", "Ouvre donc le trombone de Philomène à la girafe"]) {
    await dire(texte);
    await expect(etat(page)).toHaveText(VERIFIE);
    await dire(texte, true);
    await expect(etat(page)).toHaveText("Je n’ai pas compris l’ordre.");
    await expect(phrase(page)).toHaveAttribute("data-genre", "erreur");
  }
  // Une conversation.
  await dire("Philomène a rangé la girafe près du trombone hier soir.");
  await expect(phrase(page)).toHaveText("À l’écoute.");
  // Un nom à confirmer : la page cite le produit proposé, pas les mots entendus.
  await dire("Belvedaire");
  await moteur({ etat: "texte", rang, texte: "Belvedaire", seconde: true });
  await expect(etat(page)).toHaveText(/^Vouliez-vous dire…/);
  expect(await porte(page)).not.toMatch(/Belvedaire/);
  await expect(panneau(page).getByRole("button", { name: /Belvédère/ })).toBeVisible();
  // Écrite, une commande inconnue garde sa phrase, et reste dans le champ.
  await commander(page, "girafe");
  await expect(etat(page)).toHaveText(/^Aucun résultat\. Essayez/);
  await expect(champ(page)).toHaveValue("girafe");
});

test("la fiche dictée : le focus l'annonce, l'état se tait ; l'aide ouverte, ou depuis le champ, l'état la dit", async ({ page }) => {
  await ecouter(page);
  const { annonces } = await guetter(page);
  let rang = 0;
  const ouvre = async (nom: string) => {
    const avant = (await annonces()).length;
    await dicter(page);
    await moteurDe(page)({ etat: "texte", rang: ++rang, texte: `Zoome sur ${nom}.`, seconde: false });
    await expect(panneau(page)).toHaveAccessibleName(nom);
    await expect(phrase(page)).toHaveText(new RegExp(`^Entendu «\\s?Zoome sur ${nom}\\.\\s?»\\. Fiche ouverte\\s?: ${nom}`));
    return (await annonces()).slice(avant);
  };
  const dite = (nom: string) => [expect.stringMatching(new RegExp(`^Entendu .*Fiche ouverte\\s?: ${nom}`))];
  expect(await ouvre("Belvédère")).toEqual([]);
  await expect(panneau(page)).toBeFocused();
  // Le focus est déjà dans le panneau : il n'annonce plus rien.
  expect(await ouvre("Bigorneau")).toEqual(dite("Bigorneau"));
  await champ(page).focus();
  expect(await ouvre("Clairière")).toEqual(dite("Clairière"));
  await page.locator("#aide").click();
  await expect(page.locator("#guide")).toBeVisible();
  expect(await ouvre("Belvédère")).toEqual(dite("Belvédère"));
});

test("un refus dicté deux fois s'annonce deux fois, même si la seconde phrase attendait déjà", async ({ page }) => {
  await ecouter(page);
  const { annonces } = await guetter(page);
  const refus = "Je n’ai pas compris l’ordre.";
  const texte = "Ouvre la girafe du trombone";
  await dicter(page);
  await dicter(page);
  for (const rang of [1, 2]) {
    await moteurDe(page)({ etat: "texte", rang, texte, seconde: true });
    await expect.poll(annonces).toEqual(Array(rang).fill(refus));
  }
  await expect(phrase(page)).toHaveText(refus);
});

test("« plus d'un million » : un ordre ouvre la liste, une conversation ne change pas l'écran", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  let rang = 0;
  const dire = async (texte: string) => {
    await dicter(page);
    rang += 1;
    await moteur({ etat: "texte", rang, texte, seconde: false });
  };
  const ouvert = () => panneau(page).evaluate((el) => !el.closest("#voile")!.hasAttribute("hidden"));
  for (const texte of [
    "Philomène dit que la girafe a coûté plus d’un million au trombone",
    "On a dépensé plus d’un million d’euros l’an dernier",
    "Il y a plus de 100 000 personnes dans la salle d’à côté",
  ]) {
    await dire(texte);
    await expect(phrase(page), texte).toHaveText("À l’écoute.");
    expect(await ouvert(), texte).toBe(false);
  }
  // Une fiche ouverte reste, elle aussi.
  await dire("Clairière");
  await expect(panneau(page).getByRole("heading", { name: "Clairière" })).toBeVisible();
  await dire("La girafe a coûté plus d’un million au trombone");
  await expect(phrase(page)).toHaveText("À l’écoute.");
  await expect(panneau(page).getByRole("heading", { name: "Clairière" })).toBeVisible();
  await dire("Plus d’un million d’utilisateurs");
  await expect(etat(page)).toHaveText(/^Entendu «\sPlus d’un million d’utilisateurs\s»\. Plus d’un million d’utilisateurs par an/);
  await dire("Montre les produits de plus de 100 000");
  await expect(etat(page)).toHaveText(/^Entendu «\sMontre les produits de plus de 100 000\s»\. Plus de 100 000 utilisateurs par an/);
  // Au clavier, ces mots suffisent, où qu'ils soient.
  await commander(page, "la girafe a coûté plus d’un million au trombone");
  await expect(etat(page)).toHaveText(/^Plus d’un million d’utilisateurs par an/);
});

test("plus rien n'attend : la page ne dit plus qu'elle lit", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  await dicter(page);
  await expect(phrase(page)).toHaveText("Lecture de la phrase…");
  await moteur({ etat: "texte", rang: 1, texte: "Je te rappelle dans cinq minutes, promis.", seconde: false });
  await expect(phrase(page)).toHaveText("À l’écoute.");
  // La seconde lecture qui ne donne qu'une conversation, ou rien.
  for (const [rang, texte] of [[2, "Je te rappelle dans cinq minutes, promis."], [3, ""]] as const) {
    await relire(page, rang);
    await moteur({ etat: "texte", rang, texte, seconde: true });
    await expect(etat(page)).toHaveText("Je n’ai pas entendu d’ordre.");
  }
  await expect(page.locator("#voile")).toBeHidden();
});

test("un bruit ou une conversation n'annoncent rien ; un ordre, un refus et une coupure, si", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  for (let rang = 1; rang <= 3; rang++) {
    await commencer(page);
    await expect(phrase(page)).toHaveText("Je vous écoute…");
    await dicter(page);
    await expect(phrase(page)).toHaveText("Lecture de la phrase…");
    await expect(phrase(page)).toHaveAttribute("data-genre", "attente");
    await moteur({ etat: "texte", rang, texte: "Je te rappelle dans cinq minutes, promis.", seconde: false });
    await expect(phrase(page)).toHaveText("À l’écoute.");
  }
  expect(await dits(page)).toEqual([]);
  await expect(etat(page)).toBeEmpty();
  // Le même ordre, dit deux fois de suite : le focus annonce la fiche en y entrant ; il y est
  // déjà la seconde fois, et c'est l'état qui répond.
  for (const rang of [4, 5]) {
    await dicter(page);
    await moteur({ etat: "texte", rang, texte: "Zoome sur Belvédère.", seconde: false });
  }
  await dicter(page);
  await moteur({ etat: "texte", rang: 6, texte: "", seconde: false });
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre", ecoute: (await messages(page)).find((m) => m.contenu === "ouvrir").rang });
  const ouverte = expect.stringMatching(/^Entendu «\s?Zoome sur Belvédère\.\s?»\. Fiche ouverte/);
  expect(await dits(page)).toEqual([ouverte, "Je n’ai pas entendu d’ordre.", "Micro coupé\u00a0: trois minutes sans ordre."]);
});

const VAIN = "Je n’ai pas entendu d’ordre.";
const BIENTOT = "Le micro se coupe dans moins de trente secondes, sans ordre compris. «\u00a0Continuer l’écoute\u00a0» le garde ouvert.";
const continuer = (page: Page) => page.getByRole("button", { name: "Continuer l’écoute" });
/** Le numéro que la page a donné à son écoute : le moteur le lui rend. */
const numero = async (page: Page) => (await messages(page)).filter((m) => m.contenu === "ouvrir").at(-1).rang as number;

test("« Je n'ai pas entendu d'ordre. » : annoncé une fois pour un bruit, puis seulement écrit", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  let rang = 0;
  const bruit = async () => {
    await dicter(page);
    await moteur({ etat: "texte", rang: ++rang, texte: " ", seconde: false });
    await expect(phrase(page)).toHaveText(VAIN);
    await expect(phrase(page)).toHaveAttribute("data-genre", "erreur");
  };
  for (let i = 0; i < 3; i++) await bruit();
  expect(await dits(page)).toEqual([VAIN]);
  // Après la seconde lecture d'un nom, quelqu'un essayait vraiment : toujours annoncé.
  await relire(page, ++rang);
  await moteur({ etat: "texte", rang, texte: "", seconde: true });
  expect((await dits(page)).slice(1)).toEqual([VERIFIE, VAIN]);
  await bruit();
  expect((await dits(page)).length).toBe(3);
  // Un ordre compris, ou le micro rouvert : le bruit suivant s'annonce de nouveau.
  await dicter(page);
  await moteur({ etat: "texte", rang: ++rang, texte: "Zoome sur Belvédère.", seconde: false });
  await bruit();
  await bruit();
  expect((await dits(page)).slice(3)).toEqual([VAIN]);
  await micro(page).click();
  await micro(page).click();
  await moteur({ etat: "pret" });
  await expect(etat(page)).toContainText("À l’écoute");
  const avant = (await dits(page)).length;
  await bruit();
  await bruit();
  expect((await dits(page)).slice(avant)).toEqual([VAIN]);
});

test("avant la coupure : une annonce, un bouton à part, et le focus ne bouge pas", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await ecouter(page);
  const moteur = moteurDe(page);
  const ecoute = await numero(page);
  await expect(continuer(page)).toBeHidden();
  await champ(page).focus();
  // Celui d'une écoute d'avant ne compte pas.
  await moteur({ etat: "bientot", ecoute: ecoute - 1 });
  await expect(continuer(page)).toBeHidden();
  await moteur({ etat: "bientot", ecoute });
  await expect(etat(page)).toHaveText(BIENTOT);
  await expect(continuer(page)).toBeVisible();
  await expect(champ(page)).toBeFocused();
  expect((await continuer(page).boundingBox())!.height).toBeGreaterThanOrEqual(43.9);
  // Un bruit ou une conversation : la phrase reste à lire, sans se redire.
  await dicter(page);
  await expect(phrase(page)).toHaveText(BIENTOT);
  await moteur({ etat: "texte", rang: 1, texte: "Je te rappelle dans cinq minutes, promis.", seconde: false });
  await expect(phrase(page)).toHaveText(BIENTOT);
  expect(await dits(page)).toEqual([BIENTOT]);
  // La page demande, et attend la réponse du moteur pour le croire.
  await continuer(page).focus();
  await page.keyboard.press("Enter");
  expect((await messages(page)).at(-1)).toMatchObject({ genre: "ecoute", rang: ecoute, contenu: "continuer" });
  await expect(continuer(page)).toBeFocused();
  await moteur({ etat: "prolonge", ecoute });
  await expect(continuer(page)).toBeHidden();
  await expect(micro(page)).toBeFocused();
  await expect(micro(page)).toHaveAccessibleName("Micro ouvert, couper");
  expect(await dits(page)).toEqual([BIENTOT, "L’écoute continue."]);
  // Prévenue de nouveau : le bouton du micro coupe toujours.
  await moteur({ etat: "bientot", ecoute });
  await micro(page).click();
  await expect(etat(page)).toHaveText("Micro coupé.");
  await expect(continuer(page)).toBeHidden();
  expect((await messages(page)).at(-1)).toMatchObject({ contenu: "fermer" });
});

test("un ordre compris retire l'avertissement sans un mot de plus ; la coupure le retire aussi", async ({ page }) => {
  await ecouter(page);
  const moteur = moteurDe(page);
  const ecoute = await numero(page);
  await moteur({ etat: "bientot", ecoute });
  await dicter(page);
  await moteur({ etat: "texte", rang: 1, texte: "Zoome sur Belvédère.", seconde: false });
  await moteur({ etat: "prolonge", ecoute });
  await expect(continuer(page)).toBeHidden();
  expect(await dits(page)).toEqual([BIENTOT]);
  await moteur({ etat: "bientot", ecoute });
  await continuer(page).focus();
  await moteur({ etat: "coupe", raison: "trois minutes sans ordre", ecoute });
  await expect(continuer(page)).toBeHidden();
  await expect(micro(page)).toBeFocused();
  await expect(etat(page)).toHaveText("Micro coupé\u00a0: trois minutes sans ordre.");
});

test("sous Windows, la coupure recharge la page : le focus du bouton revient au micro", async ({ page }) => {
  await ecouter(page);
  await moteurDe(page)({ etat: "bientot", ecoute: await numero(page) });
  await continuer(page).focus();
  await recharger(page);
  await expect(continuer(page)).toBeHidden();
  await expect(micro(page)).toBeFocused();
});

for (const [nom, police] of [["", ""], [", police large", LARGE]] as const)
  for (const [width, height] of [[1280, 720], [640, 480], [320, 560]] as const)
    test(`à ${width} × ${height}${nom}, « Continuer l'écoute » laisse sa place au champ, sans défilement de côté`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      await ecouter(page, police);
      await moteurDe(page)({ etat: "bientot", ecoute: await numero(page) });
      await expect(continuer(page)).toBeVisible();
      expect((await champ(page).boundingBox())!.width).toBeGreaterThan(150);
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      expect((await signe(page)).entier).toBe(true);
      expect(await contraste(phrase(page))).toBeGreaterThanOrEqual(7);
    });

/** La hauteur d'une capitale du bouton, en points de l'écran, et sa place. */
const signe = (page: Page) =>
  micro(page).evaluate((el) => {
    const { fontWeight, fontSize, fontFamily } = getComputedStyle(el);
    const toile = document.createElement("canvas").getContext("2d")!;
    toile.font = `${fontWeight} ${fontSize} ${fontFamily}`;
    const { left, right, top, bottom } = el.getBoundingClientRect();
    const dedans = [...el.querySelectorAll("svg, span, i")].map((bout) => bout.getBoundingClientRect());
    return {
      police: parseFloat(fontSize),
      capitale: toile.measureText("M").actualBoundingBoxAscent,
      entier: left >= 0 && right <= innerWidth + 0.5 && dedans.every((b) => b.left >= left && b.right <= right && b.top >= top - 0.5 && b.bottom <= bottom + 0.5),
    };
  });
const ouvrirLAide = (page: Page) => page.getByRole("button", { name: "Aide et exemples" }).click();

test("micro ouvert : le signe se lit du fond de la salle, dans toutes les vues, et ne cache aucun produit", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await simulerLeMicro(page);
  await ouvrirParc(page, { ...GRAND_MUR, voix: true });
  await accorder(page, true);
  const arrets = () => page.locator("button:visible, input:visible").count();
  const [ferme, avant] = [await signe(page), await arrets()];
  await micro(page).click();
  await moteurDe(page)({ etat: "pret" });
  await expect(micro(page)).toHaveAccessibleName("Micro ouvert, couper");
  const lisible = async () => {
    const vu = await signe(page);
    expect(vu.entier).toBe(true);
    expect(vu.capitale).toBeGreaterThanOrEqual(38);
  };
  await lisible();
  expect(await arrets()).toBe(avant);
  expect(await page.locator("#mur").evaluate((mur) => mur.scrollHeight <= mur.clientHeight + 1)).toBe(true);
  const [bas, haut] = [await page.locator(".tuile").last().boundingBox(), await micro(page).boundingBox()];
  expect(bas!.y + bas!.height).toBeLessThanOrEqual(haut!.y);
  await page.locator(".tuile").first().click();
  await expect(panneau(page)).toBeFocused();
  await lisible();
  await micro(page).click();
  expect((await signe(page)).police).toBe(ferme.police);
});

for (const [nom, width, height, police] of [
  ["une fenêtre", 1280, 760, ""],
  ["un mur tactile", 1920, 1080, ""],
  ["une petite fenêtre", 800, 600, ""],
  ["un écran étroit", 320, 640, ""],
  ["un écran étroit, police large", 320, 640, LARGE],
] as const)
  test(`aide ouverte dans ${nom} : le bouton du micro se voit, et un appui le coupe`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await ecouter(page, police);
    await ouvrirLAide(page);
    const aide = page.getByRole("dialog");
    await expect(aide).toBeVisible();
    await micro(page).evaluate((el) => el.scrollIntoView({ block: "nearest" }));
    // La page qui défile prévient à l'image suivante.
    await page.evaluate(() => new Promise((fini) => requestAnimationFrame(() => requestAnimationFrame(fini))));
    const [b, a] = [(await micro(page).boundingBox())!, (await aide.boundingBox())!];
    expect(a.y + a.height).toBeLessThanOrEqual(b.y);
    // Le voile s'arrête au-dessus de lui.
    const voile = await aide.evaluate((el) => [getComputedStyle(el, "::backdrop").backgroundImage, el.style.getPropertyValue("--pied")]);
    expect(voile[0]).toContain("gradient");
    expect(height - parseFloat(voile[1])).toBeLessThanOrEqual(b.y);
    // À côté, ni dans l'aide ni ailleurs, un appui ne coupe rien.
    await page.mouse.click(a.x + 4, a.y + a.height / 2);
    await page.mouse.click(2, 2);
    await expect(micro(page)).toHaveAccessibleName("Micro ouvert, couper");
    await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
    await expect(etat(page)).toHaveText("Micro coupé.");
    await expect(micro(page)).toHaveAccessibleName("Parler");
    expect((await messages(page)).at(-1)).toMatchObject({ contenu: "fermer" });
    await expect(aide).toBeVisible();
    // Fermé, il est de nouveau sous le voile, et ne répond pas.
    const c = (await micro(page).boundingBox())!;
    await page.mouse.click(c.x + c.width / 2, c.y + c.height / 2);
    await expect(micro(page)).toHaveAccessibleName("Parler");
  });

test("aide ouverte : « Continuer l'écoute » répond aussi", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await ecouter(page);
  const ecoute = await numero(page);
  await ouvrirLAide(page);
  await moteurDe(page)({ etat: "bientot", ecoute });
  const { x, y, width, height } = (await page.locator("#continuer").boundingBox())!;
  await page.mouse.click(x + width / 2, y + height / 2);
  expect((await messages(page)).at(-1)).toMatchObject({ rang: ecoute, contenu: "continuer" });
  await expect(micro(page)).toHaveAccessibleName("Micro ouvert, couper");
});

const AVERTI = "Le micro se coupe dans moins de trente secondes, sans ordre compris. «\u00a0Continuer l’écoute\u00a0» le garde ouvert.";
/** Le bouton de l'aide qui a le focus. */
const dansLAide = (page: Page) => page.evaluate(() => (document.getElementById("guide")!.contains(document.activeElement) ? document.activeElement!.getAttribute("aria-label") ?? document.activeElement!.textContent : null));

test("aide ouverte, au clavier : le micro se coupe, s'annonce une fois, et le focus reste dans l'aide", async ({ page, suivant }) => {
  await ecouter(page);
  const { annonces } = await guetter(page);
  await page.locator("#aide").focus();
  await page.keyboard.press("Enter");
  expect(await dansLAide(page)).toBe("Fermer l’aide");
  await page.keyboard.press(suivant);
  expect(await dansLAide(page)).toBe("Micro ouvert, couper");
  // Un bruit s'écrit dans le pied sans s'annoncer, ici non plus.
  await dicter(page);
  await expect(phrase(page)).toHaveText("Lecture de la phrase…");
  expect(await annonces()).toEqual([]);
  await page.keyboard.press("Enter");
  expect((await messages(page)).at(-1)).toMatchObject({ contenu: "fermer" });
  expect(await annonces()).toEqual(["Micro coupé."]);
  // Un second appui, de trop, ne lance pas un exemple.
  expect(await dansLAide(page)).toBe("Fermer l’aide");
  await expect(page.locator("#guide-micro")).toBeHidden();
  await page.keyboard.press(suivant);
  expect(await dansLAide(page)).toMatch(/^Zoome sur /);
  // Refermée puis rouverte, l'aide ne répète rien.
  await page.keyboard.press("Escape");
  await expect(page.locator("#guide")).toBeHidden();
  await page.keyboard.press("Enter");
  await expect(page.locator("#guide")).toBeVisible();
  await expect(page.locator("#guide-etat")).toHaveText("");
  expect(await annonces()).toEqual(["Micro coupé."]);
});

test("aide ouverte, au clavier : l'avertissement s'annonce une fois, et « Continuer l'écoute » s'atteint", async ({ page, suivant }) => {
  await ecouter(page);
  const ecoute = await numero(page);
  const { annonces } = await guetter(page);
  await ouvrirLAide(page);
  expect(await annonces()).toEqual([]);
  await moteurDe(page)({ etat: "bientot", ecoute });
  expect(await annonces()).toEqual([AVERTI]);
  for (const nom of ["Micro ouvert, couper", "Continuer l’écoute"]) {
    await page.keyboard.press(suivant);
    expect(await dansLAide(page)).toBe(nom);
  }
  await page.keyboard.press("Enter");
  expect((await messages(page)).at(-1)).toMatchObject({ rang: ecoute, contenu: "continuer" });
  await moteurDe(page)({ etat: "prolonge", ecoute });
  expect(await annonces()).toEqual([AVERTI, "L’écoute continue."]);
  // Il s'en va : le focus passe à celui d'à côté, comme dans le pied.
  expect(await dansLAide(page)).toBe("Micro ouvert, couper");
  await expect(page.locator("#guide .continuer")).toBeHidden();
});

test("aide ouverte, la coque coupe et recharge la page : la raison s'annonce dans l'aide, qui garde le focus", async ({ page, suivant }) => {
  await ecouter(page);
  const ecoute = await numero(page);
  await ouvrirLAide(page);
  await page.keyboard.press(suivant);
  expect(await dansLAide(page)).toBe("Micro ouvert, couper");
  await recharger(page);
  await expect(page.locator("#guide")).toBeVisible();
  expect(await dansLAide(page)).toBe("Fermer l’aide");
  const { annonces } = await guetter(page);
  await moteurDe(page)({ etat: "coupe", raison: "trois minutes sans ordre", ecoute });
  expect(await annonces()).toEqual(["Micro coupé\u00a0: trois minutes sans ordre."]);
  await expect(page.locator("#guide-micro")).toBeHidden();
});

for (const qui of ["la personne", "la coque"])
  test(`${qui} coupe aide ouverte, la page se recharge : Échap rend le focus à « Aide et exemples »`, async ({ page, suivant }) => {
    await ecouter(page);
    await page.locator("#aide").focus();
    await page.keyboard.press("Enter");
    await page.keyboard.press(suivant);
    expect(await dansLAide(page)).toBe("Micro ouvert, couper");
    if (qui === "la personne") await page.keyboard.press("Enter");
    await recharger(page);
    if (qui === "la coque") await moteurDe(page)({ etat: "coupe", raison: "trois minutes sans ordre" });
    await expect(etat(page)).toContainText("Micro coupé");
    expect(await dansLAide(page)).toBe("Fermer l’aide");
    await page.keyboard.press("Escape");
    await expect(page.locator("#guide")).toBeHidden();
    await expect(page.locator("#aide")).toBeFocused();
  });

test("l'aide laisse un lecteur d'écran dire l'état du micro avant son texte", async ({ page }) => {
  await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix: true });
  const aide = page.locator("#guide");
  // Sans ce rôle écrit, NVDA fait du texte de l'aide la description du dialogue, et la lit d'abord (#1509).
  await expect(aide).toHaveAttribute("role", "dialog");
  await expect(aide).not.toHaveAttribute("aria-describedby");
  // Il lit ensuite l'aide dans l'ordre de la page.
  expect(await aide.evaluate((el) => [...el.querySelectorAll("p, li, h3, #exemples")][0].id)).toBe("guide-etat");
});

test("un lecteur d'écran trouve un seul bouton du micro et un seul état, aide ouverte ou non", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "Seul Chromium, le moteur de Windows, montre cet arbre.");
  await ecouter(page);
  const cdp = await page.context().newCDPSession(page);
  const exposes = async () => {
    const { nodes } = await cdp.send("Accessibility.getFullAXTree");
    const vus = nodes.filter((noeud) => !noeud.ignored).map((noeud) => [noeud.role?.value, noeud.name?.value]);
    return [vus.filter(([role, nom]) => role === "button" && nom === "Micro ouvert, couper").length, vus.filter(([role]) => role === "status").length];
  };
  expect(await exposes()).toEqual([1, 1]);
  await ouvrirLAide(page);
  expect(await exposes()).toEqual([1, 1]);
});

for (const [nom, voix] of [["micro fermé", true], ["sans la voix", false]] as const)
  test(`${nom}, l'aide n'a ni bouton ni place de plus`, async ({ page }) => {
    await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix });
    await ouvrirLAide(page);
    const places = () =>
      page.locator("#guide").evaluate((aide) =>
        [aide, ...aide.querySelectorAll("*:not(#guide-micro, #guide-micro *, #guide-etat)")].map((el) => [aide.scrollHeight, ...Object.values(el.getBoundingClientRect().toJSON())]),
      );
    const avec = await places();
    await expect(page.locator("#guide").getByRole("button", { name: /Micro|Continuer/ })).toHaveCount(0);
    await page.evaluate(() => ["guide-micro", "guide-etat"].forEach((id) => document.getElementById(id)!.remove()));
    expect(avec).toEqual(await places());
  });

for (const [nom, width, height, police] of [
  ["320 px", 320, 640, ""],
  ["320 px, police large", 320, 640, LARGE],
  ["1280 px, texte à 200 %", 640, 380, LARGE],
] as const)
  test(`à ${nom}, les boutons de l'aide tiennent dans sa largeur et se lisent`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await ecouter(page, police);
    if (width === 640) await direLaTaille(page, 2);
    await ouvrirLAide(page);
    await moteurDe(page)({ etat: "bientot", ecoute: await numero(page) });
    const aide = page.locator("#guide");
    expect(await aide.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    for (const bouton of await page.locator("#guide-micro button").all()) {
      await bouton.scrollIntoViewIfNeeded();
      await expect(bouton).toBeInViewport({ ratio: 1 });
      expect(await bouton.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
      expect((await bouton.boundingBox())!.height).toBeGreaterThanOrEqual(44);
      expect(await contraste(bouton)).toBeGreaterThanOrEqual(7);
    }
  });

for (const [nom, police] of [["", ""], [", police large", LARGE]] as const)
  for (const [largeur, hauteur] of [[1920, 1080], [1280, 760], [1100, 1000]] as const)
    test(`le signe double quand le texte est agrandi à 200 %, sur ${largeur} × ${hauteur}${nom}`, async ({ page }) => {
      await page.setViewportSize({ width: largeur, height: hauteur });
      await ecouter(page, police);
      const avant = await signe(page);
      await page.setViewportSize({ width: largeur / 2, height: hauteur / 2 });
      await direLaTaille(page, 2);
      await moteurDe(page)({ etat: "bientot", ecoute: await numero(page) });
      const apres = await signe(page);
      expect(apres.police * 2).toBeGreaterThanOrEqual(2 * avant.police - 0.1);
      expect(apres.entier).toBe(true);
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      expect((await champ(page).boundingBox())!.width).toBeGreaterThan(150);
    });

test("le signe garde sa forme : contrastes forcés, et sans mouvement", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce", forcedColors: "active" });
  await ecouter(page);
  await commencer(page);
  const forme = () =>
    micro(page).locator("i").evaluate((el) => {
      const [i, bouton] = [getComputedStyle(el), getComputedStyle(el.parentElement!)];
      return { bouge: i.transform !== "none", plein: ![bouton.backgroundColor, "rgba(0, 0, 0, 0)"].includes(i.backgroundColor), trait: parseFloat(bouton.borderTopWidth) };
    });
  const vu = await forme();
  expect(vu).toMatchObject({ bouge: false, plein: true });
  expect(vu.trait).toBeGreaterThan(1);
});

for (const voix of [true, false])
  test(`l'aide ${voix ? "dit la règle de la coupure" : "n'en dit rien sans la voix"}`, async ({ page }) => {
    await ouvrirParc(page, { ...GRAND_MUR, produits: DEMO, voix });
    await page.getByRole("button", { name: "Aide et exemples" }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
    await expect(page.getByText("se coupe après trois minutes sans ordre compris")).toBeVisible({ visible: voix });
    await expect(page.getByText("il écoute toute la salle")).toBeVisible({ visible: voix });
  });
