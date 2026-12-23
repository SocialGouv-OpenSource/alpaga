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
    for (const phrase of ["Zoome sur le PHARE", "phare", "Zoome sur, Phare.", "montrez-moi le phare", "le phare s’il vous plaît", "Zoomez sur l’application Phare"])
      expect(noms(phrase.replace("s’il vous plaît", "s'il vous plaît")), phrase).toEqual(["Phare"]);
    expect(normaliser("Œuf à la « coque »")).toBe("oeufalacoque");
    // Un article collé fait partie du nom.
    expect(noms("Lisière")).toEqual(["Lisière"]);
  });

  it("un nom partagé donne un choix, une version précise n'en donne pas", () => {
    expect(noms("Écorce")).toEqual(["Écorce v2", "Écorce v3"]);
    for (const phrase of ["écorce v3", "Zoome sur écorce version trois", "ecorce v 3"]) expect(noms(phrase), phrase).toEqual(["Écorce v3"]);
  });

  it("un sigle développé ouvre son produit ; partagé, il donne un choix", () => {
    const long = "Portail d’harmonisation des avis et relevés";
    for (const phrase of [long, `Zoome sur le ${long}`, "ouvre portail d'harmonisation des avis et releves"]) expect(noms(phrase), phrase).toEqual(["Phare"]);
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
    expect(noms("plus de 100 000")).toEqual(produits.filter((p) => [3, 4].includes(p.audience)).map((p) => p.nom));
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

  it("une faute de frappe propose le nom le plus proche, à confirmer", () => {
    expect(lire("Belvedaire")).toMatchObject({ confirmer: true, titre: "Vouliez-vous dire…" });
    expect(noms("Belvedaire")).toEqual(["Belvédère"]);
  });

  it("dit quand il manque le nom, ou qu'il n'existe pas", () => {
    expect(lire("Zoome sur")).toEqual({ action: "vide" });
    expect(lire("quelque chose d’autre")).toEqual({ action: "inconnu" });
    expect(creerCommandes([])("phare")).toEqual({ action: "inconnu" });
  });
});
