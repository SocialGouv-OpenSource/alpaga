// Non-régression des bugs corrigés dans la 0.2.0 (#118), en mode démo, sur le bureau
// (Chromium, WebKit) et le téléphone (iPhone, Android) : chaque essai échoue si son
// bug revient. Un bug corrigé plus tard s'ajoute ici, avec son numéro, s'il se voit
// dans la démo.
//
// Bugs corrigés dans la 0.2.0 :
//   vérifiés ici
//     #33   avatars de lecture qui faisaient grandir le message
//     #71   pastille de personne qui montrait le texte du lien
//     #91   aide d'Apparence qui parlait de macOS ou de Windows sur téléphone
//     #94   lien d'un fil replié, pastille coupée, quand la place manque
//     #102  contrastes trop faibles, surtout en thème sombre
//   vérifié ailleurs
//     #72   message piégé qui bloquait l'app : Vitest, src/lib/markdown.test.ts
//   hors de la démo
//     #106  première synchronisation du téléphone, qui attendait la réponse sur
//           les notifications : moteur et système
//
// Corrigés depuis, vérifiés ici :
//     #195  liens des messages : le soulignement écrit dans le style d'Alpaga
//     #208  ombre des liens d'évitement, qui débordait en haut de la fenêtre du bureau
//     #333  nom écrit de droite à gauche, ou avec un caractère qui force le sens
//           d'écriture, qui déplaçait le texte d'Alpaga sur la même ligne

import type { Locator, Page } from "@playwright/test";
import { expect, ouvrirDemo, test } from "../outils";

const toucher = (cible: Locator, mobile: boolean) => (mobile ? cible.tap() : cible.click());

/** Ouvre un canal depuis la colonne (bureau) ou la liste (téléphone), et rend sa zone. */
async function ouvrirCanal(page: Page, mobile: boolean, canal: string) {
  await toucher(page.getByRole("button", { name: new RegExp(`^${canal}(,|$)`) }), mobile);
  const zone = mobile ? page.getByRole("region", { name: `#${canal}` }) : page.getByRole("main", { name: `#${canal}` });
  await expect(zone).toBeVisible();
  return zone;
}

type Rvb = [number, number, number];

/** Rapport de contraste de WCAG 2.1, repris par le RGAA. */
function contraste(une: Rvb, autre: Rvb): number {
  const lum = ([r, v, b]: Rvb) => {
    const l = (c: number) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
    return 0.2126 * l(r) + 0.7152 * l(v) + 0.0722 * l(b);
  };
  const [clair, sombre] = [lum(une), lum(autre)].sort((x, y) => y - x);
  return (clair + 0.05) / (sombre + 0.05);
}

/**
 * Couleurs vues à l'écran autour de chaque élément trouvé, transparences composées :
 * son texte, l'indication de son champ, son bord, l'anneau de son ombre intérieure,
 * son fond et celui qui l'entoure. Tous d'un coup : une pastille peut disparaître
 * entre deux lectures, quand son canal passe à lu.
 */
async function couleurs(cible: Locator) {
  await expect(cible.first()).toBeVisible();
  return cible.evaluateAll((elements) => elements.map((n) => {
    type Rvba = [number, number, number, number];
    const lire = (s: string): Rvba => {
      const v = (s.match(/[\d.]+/g) ?? ["0", "0", "0", "0"]).map(Number);
      return [v[0], v[1], v[2], v.length > 3 ? v[3] : 1];
    };
    const sur = (c: Rvba, dessous: [number, number, number]) =>
      [0, 1, 2].map((i) => c[i] * c[3] + dessous[i] * (1 - c[3])) as [number, number, number];
    const fondDe = (e: Element | null) => {
      const couches: Rvba[] = [];
      for (; e; e = e.parentElement) {
        const c = lire(getComputedStyle(e).backgroundColor);
        if (c[3] > 0) couches.push(c);
        if (c[3] >= 1) break;
      }
      return couches.reverse().reduce<[number, number, number]>((dessous, c) => sur(c, dessous), [255, 255, 255]);
    };
    const style = getComputedStyle(n);
    const fond = fondDe(n);
    const autour = fondDe(n.parentElement);
    const ombre = style.boxShadow.match(/rgba?\([^)]*\)/)?.[0];
    return {
      nom: n.textContent ?? "",
      texte: sur(lire(style.color), fond),
      indication: sur(lire(getComputedStyle(n, "::placeholder").color), fond),
      bord: sur(lire(style.borderTopColor), autour),
      anneau: ombre ? sur(lire(ombre), fond) : null,
      fond,
      autour,
    };
  }));
}

test("#33 avatars de lecture : à droite du texte, sans changer la hauteur du message", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const zone = await ouvrirCanal(page, isMobile, "général");
  // Un message sans fil ni réactions : son pied ne porte que les lecteurs. Avant le
  // correctif, ce pied ajoutait une ligne au message à la première lecture.
  const message = zone.locator(".msg[data-id]").filter({ has: page.locator(".msg-foot > .readers:only-child") }).first();
  const lecteurs = message.getByRole("button", { name: /^Lu par / });
  await expect(lecteurs).toBeVisible();
  // Trois avatars au plus sur le bureau, un seul sur téléphone ; les autres sont comptés.
  expect(await lecteurs.locator(".avatar").count()).toBeLessThanOrEqual(isMobile ? 1 : 3);

  const m = await message.evaluate((msg) => {
    const corps = msg.querySelector(".msg-body")!;
    const pied = msg.querySelector<HTMLElement>(".msg-foot")!;
    const boite = corps.getBoundingClientRect();
    const finDuTexte = boite.right - parseFloat(getComputedStyle(corps).paddingRight);
    const gauche = msg.querySelector(".readers")!.getBoundingClientRect().left;
    const avec = msg.getBoundingClientRect().height;
    // Sans lecteurs, le pied n'existe pas.
    pied.style.display = "none";
    const sans = msg.getBoundingClientRect().height;
    pied.style.display = "";
    return { avec, sans, gauche, finDuTexte };
  });
  expect(m.avec, "hauteur du message avec et sans lecteurs").toBe(m.sans);
  expect(m.gauche, "les avatars restent dans la place gardée à droite du texte").toBeGreaterThanOrEqual(m.finDuTexte);
});

test("#71 pastilles : le nom connu d'Alpaga, jamais le texte du lien", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  const zone = await ouvrirCanal(page, isMobile, "général");
  const saisie = zone.getByRole("textbox", { name: "Message dans #général" });
  // Une personne sous un faux titre, et un canal sous un autre nom.
  await saisie.fill("Voir [Directeur général](https://matrix.to/#/@kb:demo) dans [Canal secret](https://matrix.to/#/#general:demo).");
  if (isMobile) await zone.getByRole("button", { name: "Envoyer" }).tap();
  else await saisie.press("Enter");
  const message = zone.locator(".msg[data-id]").last();
  await expect(message.getByRole("link", { name: "Karim Benali", exact: true })).toBeVisible();
  await expect(message.getByRole("link", { name: "#général", exact: true })).toBeVisible();
  await expect(message).not.toContainText("Directeur général");
  await expect(message).not.toContainText("Canal secret");
});

test("#91 aide d'Apparence : le réglage de l'appareil où l'on est", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  if (isMobile) {
    await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: /^Compte/ }).tap();
    await page.getByRole("button", { name: "Apparence", exact: true }).tap();
  } else {
    await page.getByRole("button", { name: "Mon compte", exact: true }).click();
    await page.getByRole("menuitem", { name: "Apparence" }).click();
  }
  const fenetre = page.getByRole("dialog", { name: "Apparence" });
  await expect(fenetre).toBeVisible();
  if (isMobile) {
    await expect(fenetre).toContainText(/Système\s» suit le réglage clair ou sombre du téléphone/);
    await expect(fenetre).not.toContainText(/macOS|Windows/);
  } else {
    await expect(fenetre).toContainText(/Système\s» suit le réglage clair ou sombre de (macOS|Windows)/);
  }
});

test("#94 lien d'un fil, étroit : une seule ligne, pastille « Nouvelles réponses » entière", async ({ page, depart, isMobile }) => {
  await ouvrirDemo(page, depart);
  // Dans #équipe-produit, un fil a des réponses non lues.
  const zone = await ouvrirCanal(page, isMobile, "équipe-produit");
  if (!isMobile) {
    // Le panneau de droite réduit la colonne des messages, comme un fil ouvert.
    await page.getByRole("navigation", { name: "Canaux" }).getByRole("button", { name: /^Mentions/ }).click();
    await expect(page.getByRole("complementary", { name: "Mentions" })).toBeVisible();
  }
  const lien = zone.getByRole("button", { name: /^\d+ réponses?\s*Nouvelles réponses/ });
  await expect(lien).toBeVisible();
  const m = await lien.evaluate((el) => {
    const boite = el.getBoundingClientRect();
    const dedans = (e: Element) => {
      const r = e.getBoundingClientRect();
      return r.top >= boite.top - 0.5 && r.bottom <= boite.bottom + 0.5 && r.right <= boite.right + 0.5;
    };
    const entier = (e: Element) => e.scrollWidth <= e.clientWidth + 1;
    const nombre = el.querySelector(".thread-count")!;
    const pastille = el.querySelector(".card-new")!;
    const derniere = el.querySelector(".thread-last")!;
    const d = derniere.getBoundingClientRect();
    return {
      hauteur: boite.height,
      nombre: dedans(nombre) && entier(nombre),
      pastille: dedans(pastille) && entier(pastille),
      // « Dernière réponse… » : sur la ligne du lien, coupée par des points de
      // suspension mais jamais réduite à « D… », ou cachée en seconde ligne ; jamais
      // repliée par-dessus le message.
      derniere: d.top >= boite.bottom - 0.5 || (dedans(derniere) && d.width >= 8 * 12 - 0.5),
    };
  });
  expect(m.hauteur, "hauteur du lien").toBeLessThanOrEqual(30.5);
  expect(m.nombre, "nombre de réponses entier, sur la ligne du lien").toBe(true);
  expect(m.pastille, "pastille « Nouvelles réponses » entière, sur la ligne du lien").toBe(true);
  expect(m.derniere, "« Dernière réponse » lisible ou cachée").toBe(true);
});

for (const theme of ["light", "dark"] as const) {
  test(`#102 contrastes, thème ${theme === "light" ? "clair" : "sombre"}`, async ({ page, depart, isMobile }) => {
    await page.emulateMedia({ colorScheme: theme });
    await ouvrirDemo(page, depart);
    await expect(page.locator("html")).toHaveAttribute("data-theme", theme);

    // Pastilles rouges des mentions : texte blanc sur --danger, 4,5:1 au moins.
    for (const c of await couleurs(page.locator(".badge:visible, .m-tab-badge:visible, .m-rail-badge:visible"))) {
      expect(contraste(c.texte, c.fond), `pastille « ${c.nom} »`).toBeGreaterThanOrEqual(4.5);
    }

    // Indication de la zone de saisie : 4,5:1 au moins sur son fond.
    const zone = await ouvrirCanal(page, isMobile, "général");
    const saisie = zone.getByRole("textbox", { name: "Message dans #général" });
    const [c] = await couleurs(saisie);
    expect(contraste(c.indication, c.fond), "indication de la zone de saisie").toBeGreaterThanOrEqual(4.5);
    if (isMobile) return;

    // Bord de la zone de saisie au focus : 3:1 au moins, dehors et dedans.
    await saisie.focus();
    const [boite] = await couleurs(page.locator(".composer:focus-within"));
    expect(contraste(boite.bord, boite.autour), "bord au focus, sur le fond autour").toBeGreaterThanOrEqual(3);
    expect(contraste(boite.bord, boite.fond), "bord au focus, sur le fond de la zone").toBeGreaterThanOrEqual(3);

    // Option choisie dans « Aller à… » : un anneau de 3:1 au moins, pas le fond seul.
    await page.keyboard.press("ControlOrMeta+k");
    const [o] = await couleurs(page.getByRole("option", { selected: true }));
    expect(o.anneau, "anneau de l'option choisie").not.toBeNull();
    expect(contraste(o.anneau!, o.fond), "anneau, sur le fond de l'option").toBeGreaterThanOrEqual(3);
    expect(contraste(o.anneau!, o.autour), "anneau, sur le fond de la liste").toBeGreaterThanOrEqual(3);
  });
}

for (const theme of ["light", "dark"] as const) {
  test(`#195 liens des messages soulignés, pastilles non, thème ${theme === "light" ? "clair" : "sombre"}`, async ({
    page,
    depart,
    isMobile,
  }) => {
    await page.emulateMedia({ colorScheme: theme });
    await ouvrirDemo(page, depart);
    // Message écrit dans Element : le lien « premiers pas » et la pastille d'une personne.
    const zone = await ouvrirCanal(page, isMobile, "migration-tchap");
    const lien = zone.locator(".md a:not(.pill)", { hasText: "premiers pas" });
    await expect(lien).toHaveCSS("text-decoration-line", "underline");
    await expect(zone.locator(".md a.pill").first()).toHaveCSS("text-decoration-line", "none");
    if (!isMobile) {
      await lien.hover();
      await expect(lien).toHaveCSS("text-decoration-line", "underline");
    }
  });
}

test("#208 liens d'évitement : pas d'ombre tant qu'ils sont cachés au-dessus de la fenêtre", async ({ page, depart, isMobile }) => {
  test.skip(isMobile, "les liens d'évitement sont ceux du bureau");
  await ouvrirDemo(page, depart);
  const lien = page.locator(".skip-links a").first();
  await expect(lien).toHaveCSS("box-shadow", "none");
  // À l'écran, avec le focus, ils gardent leur ombre.
  await lien.focus();
  await expect(lien).not.toHaveCSS("box-shadow", "none");
});

/**
 * Bords gauche et droit, à l'écran, de chaque caractère de `texte`, cherché dans le
 * texte de `zone` dans l'ordre où il est écrit, même à cheval sur plusieurs éléments.
 */
async function bords(zone: Locator, texte: string) {
  return zone.evaluate((racine, texte) => {
    const noeuds: Text[] = [];
    const marche = document.createTreeWalker(racine, NodeFilter.SHOW_TEXT);
    for (let n = marche.nextNode(); n; n = marche.nextNode()) noeuds.push(n as Text);
    const debut = noeuds.map((n) => n.data).join("").indexOf(texte);
    if (debut < 0) throw new Error(`« ${texte} » introuvable`);
    return Array.from({ length: texte.length }, (_, i) => {
      let reste = debut + i;
      const noeud = noeuds.find((n) => reste < n.data.length || ((reste -= n.data.length), false))!;
      const plage = document.createRange();
      plage.setStart(noeud, reste);
      plage.setEnd(noeud, reste + 1);
      const boite = plage.getBoundingClientRect();
      return { gauche: boite.left, droite: boite.right };
    });
  }, texte);
}

const gauche = (caracteres: { gauche: number }[]) => Math.min(...caracteres.map((c) => c.gauche));
const droite = (caracteres: { droite: number }[]) => Math.max(...caracteres.map((c) => c.droite));

test("#333 sens d'écriture : un nom en arabe ou piégé par U+202E ne déplace pas le texte d'Alpaga", async ({
  page,
  depart,
  isMobile,
}) => {
  await ouvrirDemo(page, depart);
  const zone = await ouvrirCanal(page, isMobile, "café");

  // Objet du canal qui commence par U+202E (forçage de droite à gauche) : lui s'affiche
  // à l'envers, pas la phrase d'Alpaga qui le suit dans la présentation du canal.
  await toucher(zone.getByRole("button", { name: /^#café/ }), isMobile);
  await toucher(page.getByRole(isMobile ? "button" : "menuitem", { name: "Paramètres du canal" }), isMobile);
  const fenetre = page.getByRole("dialog", { name: "Paramètres du canal" });
  const description = fenetre.getByRole("textbox", { name: /^Description/ });
  await expect(description).toBeEnabled();
  await description.fill("\u202eexe.txt");
  await toucher(fenetre.getByRole("button", { name: "Enregistrer" }), isMobile);
  await expect(fenetre).toBeHidden();
  const intro = zone.locator(".intro p");
  await expect(intro).toContainText("exe.txt. Les membres de");
  const objet = await bords(intro, "exe.txt");
  const les = await bords(intro, "Les");
  expect(les[0].gauche, "« Les » se lit de gauche à droite").toBeLessThan(les[1].gauche);
  expect(les[1].gauche, "« Les » se lit de gauche à droite").toBeLessThan(les[2].gauche);
  expect(gauche(les), "« Les » après l'objet").toBeGreaterThanOrEqual(droite(objet) - 1);

  // Nom en arabe dans un résultat de recherche : la date qui le suit reste à sa droite,
  // au lieu de passer devant lui avec les chiffres.
  if (isMobile) {
    await zone.getByRole("button", { name: "Retour aux canaux" }).tap();
    const onglets = page.getByRole("navigation", { name: "Sections" });
    await onglets.getByRole("button", { name: "Rechercher", exact: true }).tap();
    await page.getByRole("complementary", { name: "Recherche" }).getByRole("searchbox").fill("croissants");
  } else {
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("croissants");
    await page.keyboard.press("ControlOrMeta+Enter");
  }
  const resultat = page.getByRole("complementary", { name: "Recherche" }).locator(".result", { hasText: "croissants" });
  await expect(resultat).toBeVisible();
  const quand = (await resultat.locator(".msg-time").textContent()) ?? "";
  const nom = await bords(resultat, "سلمى بن علي");
  const date = await bords(resultat, quand);
  expect(gauche(date), "date après le nom").toBeGreaterThanOrEqual(droite(nom) - 1);
});
