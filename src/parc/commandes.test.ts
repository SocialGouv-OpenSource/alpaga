// Les commandes écrites du PARC, sur le jeu inventé. Le module est celui que le moteur
// embarque pour la page (`src-tauri/src/parc/`).

import { describe, expect, it } from "vitest";
import { AUDIENCES, PHASES, creerCommandes, departementsDe, normaliser } from "../../src-tauri/src/parc/commandes.js";
import demonstration from "../../src-tauri/src/parc/demonstration.json";

const { produits } = demonstration;
const lire = creerCommandes(produits);
/** Les noms des produits qu'une commande désigne. */
const noms = (texte: string) => {
  const suite = lire(texte);
  return suite.action === "groupe" ? suite.ids.map((i) => produits[i].nom) : suite.action;
};

describe("commandes du PARC", () => {
  it("les listes ont sept rangs, comme le moteur les vérifie", () => {
    expect([PHASES.length, AUDIENCES.length]).toEqual([7, 7]);
    expect(departementsDe(produits)).toEqual(["Forêt", "Rivière", "Montagne", "Littoral", "Prairie"]);
  });

  it("chaque produit s'ouvre par son nom, seul ou après un verbe", () => {
    for (const { nom } of produits)
      for (const phrase of [nom, `Zoome sur ${nom}`, `ouvrez ${nom.toUpperCase()}`, `Affiche la fiche de ${nom}`])
        expect(noms(phrase), phrase).toEqual([nom]);
  });

  it("la casse, les accents, la ponctuation et l'article ne comptent pas", () => {
    for (const phrase of ["Zoome sur le BIGORNEAU", "bigorneau", "Zoome sur, Bigorneau.", "montrez-moi le bigorneau", "le bigorneau s’il vous plaît", "Zoomez sur l’application Bigorneau"])
      expect(noms(phrase.replace("s’il vous plaît", "s'il vous plaît")), phrase).toEqual(["Bigorneau"]);
    expect(normaliser("Œuf à la « coque »")).toBe("oeufalacoque");
    // Un article collé fait partie du nom.
    expect(noms("Lisière")).toEqual(["Lisière"]);
  });

  it("un nom partagé donne un choix, une version précise n'en donne pas", () => {
    expect(noms("Écorce")).toEqual(["Écorce v2", "Écorce v3"]);
    for (const phrase of ["écorce v3", "Zoome sur écorce version trois", "ecorce v 3"]) expect(noms(phrase), phrase).toEqual(["Écorce v3"]);
  });

  it("un sigle développé ouvre son produit ; partagé, il donne un choix", () => {
    const long = "Base d’inventaire des grèves et des oiseaux";
    for (const phrase of [long, `Zoome sur le ${long}`, "ouvre base d'inventaire des greves et des oiseaux"]) expect(noms(phrase), phrase).toEqual(["Bigorneau"]);
    expect(noms("affiche l’espace de correspondance")).toEqual(["Écorce v2", "Écorce v3"]);
    expect(lire("Guichet unique d’échanje")).toMatchObject({ confirmer: true });
    // Le nom exact d'un autre produit passe avant un alias.
    const deux = creerCommandes([
      { nom: "Dune", departement: "Littoral", phase: 0, audience: 0 },
      { nom: "Marée", departement: "Littoral", phase: 0, audience: 0, alias: ["Dune"] },
    ]);
    expect(deux("dune")).toMatchObject({ ids: [0] });
  });

  it("un département, une phase, une audience", () => {
    expect(lire("Ouvre le département rivière")).toMatchObject({ titre: "Rivière", departement: "Rivière" });
    expect(noms("FORET")).toHaveLength(8);
    const parPhase = (rang: number) => produits.filter((p) => p.phase === rang).map((p) => p.nom);
    expect(noms("En cadrage")).toEqual(parPhase(4));
    expect(noms("affiche en maintenance")).toEqual(parPhase(1));
    expect(noms("en sommeil")).toEqual(parPhase(5));
    expect(noms("Plus d’un million d’utilisateurs")).toEqual(produits.filter((p) => p.audience === 4).map((p) => p.nom));
    // Dicté, le nombre s'écrit de trois façons.
    for (const phrase of ["plus de 100 000", "Plus de cent mille utilisateurs", "Plus de 100 mille utilisateurs."])
      expect(noms(phrase), phrase).toEqual(produits.filter((p) => [3, 4].includes(p.audience)).map((p) => p.nom));
    expect(lire("plus de 100 millions")).toEqual({ action: "inconnu" });
  });

  it("dicté, un ordre d'audience se dit seul ; dans une conversation, il ne fait rien", () => {
    const [million, cent] = ["Plus d’un million d’utilisateurs par an", "Plus de 100 000 utilisateurs par an"];
    for (const [phrase, titre] of [
      ["Plus d’un million d’utilisateurs", million],
      ["plus d'1 million", million],
      ["Plus de 1 000 000 d’usagers par an.", million],
      ["Affiche-moi les applications qui ont plus d’un million d’utilisateurs, s'il vous plaît", million],
      ["Quels produits ont plus d’un million d’agents ?", million],
      ["Tous les produits avec plus d’un million d’utilisateurs", million],
      ["Montre ceux qui ont plus d’un million d’utilisateurs", million],
      ["Montre les produits de plus de 100 000", cent],
      ["Les produits à plus de cent mille utilisateurs", cent],
      ["Produits de plus de 100 mille personnes", cent],
    ] as const) {
      expect(lire(phrase, { dicte: true }), phrase).toMatchObject({ action: "groupe", titre });
      expect(lire(phrase), phrase).toMatchObject({ action: "groupe", titre });
    }
    for (const phrase of [
      "On a dépensé plus d’un million",
      "Plus d’un million d’euros",
      "Plus d’un million d’utilisateurs, c’est beaucoup",
      "Il y a plus d’un million d’utilisateurs",
      "qui ont plus d’un million d’utilisateurs",
      "Les produits ont coûté plus de 100 000",
      "Les produits qui ont plus de 100 000 bugs",
      "Ouvre une enveloppe de plus de 100 000 euros",
    ]) {
      expect(lire(phrase, { dicte: true }), phrase).toEqual({ action: "inconnu" });
      expect(lire(phrase), phrase).toMatchObject({ action: "groupe" });
    }
  });

  it("remonter, revenir au mur, passer au suivant", () => {
    for (const phrase of ["Dézoome", "dézoomer", "retour", "Fermez la fiche"]) expect(lire(phrase), phrase).toEqual({ action: "retour" });
    for (const phrase of ["Retour au mur", "accueil", "affiche tout", "vue d’ensemble", "dézoome complètement", "  "])
      expect(lire(phrase), phrase).toEqual({ action: "mur" });
    for (const phrase of ["Coupe le micro", "arrêtez le micro", "stop micro"]) expect(lire(phrase), phrase).toEqual({ action: "silence" });
    expect(lire("Fiche suivante")).toEqual({ action: "bouger", sens: 1 });
    expect(lire("page précédente")).toEqual({ action: "bouger", sens: -1 });
  });

  it("un rang choisit dans la liste affichée", () => {
    for (const [phrase, n] of [["La deuxième", 2], ["3", 3], ["la première", 1], ["choix numéro 11", 11], ["ouvre la seconde", 2], ["douzième", 12]] as const)
      expect(lire(phrase), phrase).toEqual({ action: "choisir", n });
    // Un produit qui a un nombre pour nom passe avant.
    const avecNombre = creerCommandes([{ nom: "18", departement: "Forêt", phase: 0, audience: 0 }]);
    expect(avecNombre("18")).toMatchObject({ action: "groupe", ids: [0] });
  });

  it("le nom exact d'un produit passe avant un mot réservé", () => {
    const reserves = ["Veille", "Stop micro", "Transfert", "Maintenance", "Accueil", "Suivant", "Retour", "Mur", "Plus d’un million", "Rivière"];
    const lire = creerCommandes([
      { nom: "Moulin", departement: "Rivière", phase: 5, audience: 4 },
      ...reserves.map((nom) => ({ nom, departement: "Prairie", phase: 0, audience: 0 })),
    ]);
    reserves.forEach((nom, i) => {
      for (const phrase of [nom, `Zoome sur ${nom}`, nom.toUpperCase(), `${nom}.`, `Zoom sur, ${nom}, s'il vous plaît.`]) expect(lire(phrase), phrase).toMatchObject({ action: "groupe", ids: [i + 1] });
    });
    // Le mot réservé reste : sous une autre forme, ou si l'on dit que c'est un département.
    expect(lire("en veille")).toMatchObject({ titre: "En sommeil", ids: [0] });
    expect(lire("retour au mur")).toEqual({ action: "mur" });
    for (const phrase of ["ouvre le département Rivière", "département rivière"]) expect(lire(phrase), phrase).toMatchObject({ departement: "Rivière", ids: [0] });
  });

  it("dicté, couper le micro passe avant tout, même avant un produit du même nom ; écrit, le nom exact", () => {
    const phrases = ["Coupe le micro", "Arrête le micro", "Stop micro"];
    const lire = creerCommandes(phrases.map((nom) => ({ nom, departement: "Prairie", phase: 0, audience: 0 })));
    phrases.forEach((phrase, i) => {
      for (const dite of [phrase, `${phrase}.`, `${phrase}, s'il vous plaît.`, `${phrase} s'il te plaît`]) expect(lire(dite, { dicte: true }), dite).toEqual({ action: "silence" });
      expect(lire(phrase), phrase).toMatchObject({ action: "groupe", ids: [i] });
    });
    // Sans produit de ce nom, l'écrire coupe aussi. Une phrase qui en parle, non.
    expect(creerCommandes(produits)("coupe le micro")).toEqual({ action: "silence" });
    expect(lire("Le micro coupe tout le temps", { dicte: true })).not.toEqual({ action: "silence" });
    // C'est la seule exception.
    expect(creerCommandes([{ nom: "Accueil", departement: "Prairie", phase: 0, audience: 0 }])("Accueil.", { dicte: true })).toMatchObject({ action: "groupe", ids: [0] });
  });

  it("« fais un zoom sur », à toutes les personnes", () => {
    for (const verbe of ["Fais", "Faites", "Faire"]) expect(noms(`${verbe} un zoom sur le bigorneau`), verbe).toEqual(["Bigorneau"]);
  });

  it("un texte plus long qu'un nom ne cherche pas de nom proche : une page de texte collée figerait la page", () => {
    const proche = (lettres: number) => creerCommandes([{ nom: "n".repeat(lettres), departement: "Forêt", phase: 0, audience: 0 }])(`${"n".repeat(lettres - 1)}x`);
    // Le moteur refuse un nom de plus de 80 lettres (`parc.rs`).
    expect(proche(80)).toMatchObject({ confirmer: true });
    expect(proche(84)).toEqual({ action: "inconnu" });
  });

  it("une faute de frappe propose le nom le plus proche, à confirmer", () => {
    expect(lire("Belvedaire")).toMatchObject({ confirmer: true, titre: "Vouliez-vous dire…" });
    expect(noms("Belvedaire")).toEqual(["Belvédère"]);
  });

  it("un reste d'une ou deux lettres ne désigne rien, sauf s'il est un nom ou un alias entier", () => {
    for (const phrase of ["Zoom sur B.", "Ouvrez-le", "Ouvre en.", "ma"]) expect(lire(phrase), phrase).toEqual({ action: "inconnu" });
    expect(noms("Zoome sur mar")).toEqual(["Marée"]);
    const courts = creerCommandes([
      { nom: "Or", departement: "Forêt", phase: 0, audience: 0 },
      { nom: "Orme", departement: "Forêt", phase: 0, audience: 0, alias: ["BO"] },
    ]);
    // Le nom entier d'abord, puis ceux qui le contiennent, comme pour un nom plus long.
    expect(courts("Ouvre Or")).toMatchObject({ ids: [0, 1] });
    expect(courts("Zoome sur BO")).toMatchObject({ ids: [1] });
    expect(courts("Zoome sur rm")).toEqual({ action: "inconnu" });
  });

  it("dit quand il manque le nom, ou qu'il n'existe pas", () => {
    expect(lire("Zoome sur")).toEqual({ action: "vide" });
    expect(lire("quelque chose d’autre")).toEqual({ action: "inconnu" });
    expect(creerCommandes([])("bigorneau")).toEqual({ action: "inconnu" });
  });
});
