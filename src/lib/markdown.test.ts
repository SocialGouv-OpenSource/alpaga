// Rendu des messages : Markdown, adresses web et liens, sans navigateur.
// Les cas des messages piégés viennent de la revue du rendu (#36). Le HTML
// reçu (`parseHtml`) a besoin d'un DOM : ses tests sont à part (#109).

import { afterEach, describe, expect, it, vi } from "vitest";
import { messageLinks, parseMarkdown, type RichElement, type RichNode } from "./markdown";

/** Toutes les balises de l'arbre, à plat. */
function elements(nodes: RichNode[]): RichElement[] {
  return nodes.flatMap((n) => (typeof n === "string" ? [] : [n, ...elements(n.children)]));
}

/** Texte de l'arbre, sans les balises. */
function text(nodes: RichNode[]): string {
  return nodes.map((n) => (typeof n === "string" ? n : text(n.children))).join("");
}

/** Plus grand nombre de balises `tags` imbriquées les unes dans les autres. */
function depth(nodes: RichNode[], tags: string[]): number {
  let max = 0;
  for (const n of nodes) {
    if (typeof n === "string") continue;
    max = Math.max(max, depth(n.children, tags) + (tags.includes(n.tag) ? 1 : 0));
  }
  return max;
}

/** Adresses des liens web (`a`) d'un texte lu comme du Markdown. */
const hrefs = (markdown: string) =>
  elements(parseMarkdown(markdown))
    .filter((e) => e.tag === "a")
    .map((e) => e.attrs?.href);

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("messages piégés : la pile", () => {
  it("60 000 « > » restent du texte brut", () => {
    const body = ">".repeat(60_000);
    const nodes = parseMarkdown(body);
    expect(depth(nodes, ["blockquote"])).toBe(0);
    expect(text(nodes)).toBe(body);
  });

  it("30 000 caractères de « - » restent du texte brut", () => {
    // Sous le plafond, cette ligne serait un séparateur (`hr`), sans texte.
    const body = "- ".repeat(15_000);
    const nodes = parseMarkdown(body);
    expect(depth(nodes, ["ul", "ol"])).toBe(0);
    expect(text(nodes)).toBe(body);
  });

  it("9 990 « > » sous le plafond : 16 citations imbriquées au plus", () => {
    const levels = depth(parseMarkdown(">".repeat(9_990)), ["blockquote"]);
    expect(levels).toBeGreaterThan(0);
    expect(levels).toBeLessThanOrEqual(16);
  });

  it("listes imbriquées sous le plafond : 16 niveaux au plus", () => {
    const levels = depth(parseMarkdown("- ".repeat(4_995) + "x"), ["ul", "ol"]);
    expect(levels).toBeGreaterThan(0);
    expect(levels).toBeLessThanOrEqual(16);
  });

  it("citations et listes mêlées : 16 niveaux au plus en tout", () => {
    const levels = depth(parseMarkdown("> - ".repeat(2_400) + "x"), ["blockquote", "ul", "ol"]);
    expect(levels).toBeGreaterThan(0);
    expect(levels).toBeLessThanOrEqual(16);
  });
});

describe("messages piégés : le temps de calcul", () => {
  // Chaque forme est lue à deux longueurs : 10 000 caractères, juste sous le plafond
  // pour que le Markdown soit lu, et 625. Un texte long est comparé à 16 textes courts,
  // soit autant de caractères. Si le temps croît comme la longueur, les deux coûtent
  // autant : rapport vers 1. S'il croît comme son carré, le long coûte 16 fois plus.
  //
  // Les deux mesures alternent, pour subir la même charge, et chacune garde le meilleur
  // de 7 essais : une machine chargée en ralentit certains, rarement tous. Une borne
  // de 200 ms seule échouait à tort sur un Mac chargé (239 ms, #212), et laissait
  // passer une forme devenue quadratique tant qu'elle restait en dessous.
  //
  // Sur les runners partagés de la CI, le rapport dépassait encore la borne de temps
  // en temps, sans que le code y soit pour rien (5,43 puis 11,11 pour une borne de 4,
  // #282). La mesure est donc refaite, 5 fois au plus, tant qu'il la dépasse : un vrai
  // retour en arrière la dépasse à chaque fois.
  const LONG = 10_000;
  const COURT = LONG / 16;
  /** `motif` répété, sur moins de `n` caractères. */
  const repete = (motif: string) => (n: number) => motif.repeat(Math.floor(n / motif.length) - 1);

  // [cas, texte d'au plus `n` caractères, temps qui croît comme le carré de la longueur]
  const formes: [string, (n: number) => string, boolean][] = [
    ["« *a » sans fermeture", repete("*a"), false],
    ["« _a » sans fermeture", repete("_a"), false],
    ["« ~~a » sans fermeture", repete("~~a"), false],
    ["« ` » sans fermeture", repete("`a"), false],
    ["« [ » répétés", repete("["), true],
    ["« ![ » répétés", repete("!["), true],
    ["« [x]( » sans fermeture", repete("[x]("), true],
    ["« < » d'autoliens sans fermeture", repete("<https://"), false],
    ["adresse suivie de points", (n) => "https://exemple.fr/" + ".".repeat(n - 30), false],
    ["adresse suivie de « ) »", (n) => "https://exemple.fr/" + ")".repeat(n - 30), false],
    ["clôture ``` piégée", (n) => "```" + "a ".repeat(n / 2 - 10) + "`", false],
    ["titre suivi d'espaces", (n) => "# titre" + " ".repeat(n - 20) + "x", true],
    ["« # » suivi d'espaces", (n) => "#" + " ".repeat(n - 10) + "#x", false],
  ];

  /** Durée, en ms, de `fois` lectures du texte. */
  function lire(texte: string, fois: number): number {
    const debut = performance.now();
    for (let k = 0; k < fois; k++) parseMarkdown(texte);
    return performance.now() - debut;
  }

  /** Meilleur temps d'une lecture du texte long, et son rapport à 16 textes courts. */
  function croissance(forme: (n: number) => string): { rapport: number; long: number } {
    const long = forme(LONG);
    const court = forme(COURT);
    expect(long.length).toBeLessThanOrEqual(LONG);
    lire(long, 1);
    // Au moins 5 ms par mesure : en dessous, l'horloge, les appels et les à-coups d'une
    // machine partagée pèsent trop. Le nombre de lectures se règle sur la plus rapide
    // de 3 : une seule lecture lente le ferait trop petit.
    const unique = Math.min(lire(long, 1), lire(long, 1), lire(long, 1));
    const fois = Math.ceil(5 / Math.max(unique, 0.001));
    lire(court, 16 * fois);
    let tLong = Infinity;
    let tCourts = Infinity;
    for (let essai = 0; essai < 7; essai++) {
      tLong = Math.min(tLong, lire(long, fois));
      tCourts = Math.min(tCourts, lire(court, 16 * fois));
    }
    return { rapport: tLong / tCourts, long: tLong / fois };
  }

  /** Rapports mesurés, jusqu'au premier sous la borne (5 au plus), et meilleur temps long. */
  function sousLaBorne(forme: (n: number) => string, borne: number): { rapports: number[]; long: number } {
    const rapports: number[] = [];
    let long = Infinity;
    for (let tour = 0; tour < 5; tour++) {
      const mesure = croissance(forme);
      rapports.push(mesure.rapport);
      long = Math.min(long, mesure.long);
      if (mesure.rapport < borne) break;
    }
    return { rapports, long };
  }

  /** Le meilleur rapport, sous la borne, avec tous les rapports mesurés en cas d'échec. */
  function attendreSous(rapports: number[], borne: number) {
    const lus = rapports.map((r) => r.toFixed(2).replace(".", ",")).join(" ; ");
    expect(Math.min(...rapports), `rapports mesurés : ${lus}`).toBeLessThan(borne);
  }

  // Le cube de la longueur donnerait un rapport de 256 : la borne de 64 sépare le carré
  // (16) du cube, et celle de 4 la longueur (1) du carré. Une seconde au plafond laisse
  // une marge large : les formes les plus lentes y prennent moins de 100 ms sur un Mac
  // sans charge.
  it.each(formes.filter(([, , carre]) => !carre))(
    "%s : temps qui croît comme la longueur",
    (_, forme) => {
      const { rapports, long } = sousLaBorne(forme, 4);
      attendreSous(rapports, 4);
      expect(long).toBeLessThan(1000);
    },
    30_000,
  );

  // Les formes pour lesquelles le Markdown s'arrête à 10 000 caractères.
  it.each(formes.filter(([, , carre]) => carre))(
    "%s : pas pire que le carré de la longueur, et moins d'une seconde",
    (_, forme) => {
      const { rapports, long } = sousLaBorne(forme, 64);
      attendreSous(rapports, 64);
      expect(long).toBeLessThan(1000);
    },
    30_000,
  );
});

describe("plafond de 10 000 caractères", () => {
  it("au-delà, le texte reste brut, avec ses liens", () => {
    const body = "**gras** https://exemple.fr/page " + "a".repeat(10_000);
    const nodes = parseMarkdown(body);
    expect(elements(nodes).some((e) => e.tag === "strong")).toBe(false);
    expect(text(nodes)).toBe(body);
    expect(hrefs(body)).toEqual(["https://exemple.fr/page"]);
  });

  it("en deçà, la mise en forme s'applique", () => {
    const body = "**gras**" + " a".repeat(4_990);
    expect(body.length).toBeLessThan(10_000);
    expect(elements(parseMarkdown(body)).some((e) => e.tag === "strong")).toBe(true);
  });
});

describe("adresses web dans le texte", () => {
  it.each([
    ["Voir https://exemple.fr/page.", "https://exemple.fr/page"],
    ["Voir https://exemple.fr/page… et la suite", "https://exemple.fr/page"],
    ["C'est ici : https://exemple.fr/?q=1 !?", "https://exemple.fr/?q=1"],
    ["C'est ici : https://exemple.fr/?q=1!?", "https://exemple.fr/?q=1"],
    ["(voir https://exemple.fr/page)", "https://exemple.fr/page"],
    ["https://fr.wikipedia.org/wiki/Alpaga_(animal)", "https://fr.wikipedia.org/wiki/Alpaga_(animal)"],
    ["(https://fr.wikipedia.org/wiki/Alpaga_(animal)).", "https://fr.wikipedia.org/wiki/Alpaga_(animal)"],
    ["«https://exemple.fr»", "https://exemple.fr"],
  ])("%s → %s", (body, href) => {
    expect(hrefs(body)).toEqual([href]);
  });

  it("une adresse collée à un mot ou à un chemin ne devient pas un lien", () => {
    expect(hrefs("dossier/https://exemple.fr")).toEqual([]);
    expect(hrefs("mothttps://exemple.fr")).toEqual([]);
  });
});

describe("liens Markdown", () => {
  it.each(["[x](javascript:alert(1))", "[x](JavaScript:alert(1))", "[x](data:text/html,bonjour)", "[x](file:///etc/hosts)"])(
    "%s → le texte seul",
    (body) => {
      const nodes = parseMarkdown(body);
      expect(hrefs(body)).toEqual([]);
      expect(text(nodes)).toBe("x");
    },
  );

  it("une image extérieure n'est jamais chargée : elle devient un lien", () => {
    const found = elements(parseMarkdown("![logo](https://exemple.fr/logo.png)"));
    expect(found.some((e) => e.tag === "img")).toBe(false);
    const link = found.find((e) => e.tag === "a");
    expect(link?.attrs?.href).toBe("https://exemple.fr/logo.png");
    expect(text(link?.children ?? [])).toBe("logo");
  });

  it("autoliens web et courriel", () => {
    expect(hrefs("<https://exemple.fr>")).toEqual(["https://exemple.fr"]);
    const mail = elements(parseMarkdown("<mailto:contact@exemple.fr>")).find((e) => e.tag === "a");
    expect(mail?.attrs?.href).toBe("mailto:contact@exemple.fr");
    expect(text(mail?.children ?? [])).toBe("contact@exemple.fr");
  });

  it("le titre d'un lien est ignoré", () => {
    expect(hrefs('[Plan](https://docs.exemple.fr/plan "titre")')).toEqual(["https://docs.exemple.fr/plan"]);
  });

  it("un lien vers une personne ou un salon devient une pastille", () => {
    const person = elements(parseMarkdown("[Alice](https://matrix.to/#/@alice:example.org)"));
    expect(person.find((e) => e.tag === "mention")?.attrs).toMatchObject({ kind: "user", id: "@alice:example.org" });
    const room = elements(parseMarkdown("https://matrix.to/#/%23accueil:example.org"));
    expect(room.find((e) => e.tag === "mention")?.attrs).toMatchObject({ kind: "room", id: "#accueil:example.org" });
  });
});

describe("liens d'un message (messageLinks)", () => {
  it("dans l'ordre, sans doublon, avec l'intitulé quand il dit autre chose que l'adresse", () => {
    const body =
      "Voir [le plan](https://docs.exemple.fr/plan) et https://exemple.fr/page, puis [le plan](https://docs.exemple.fr/plan).";
    expect(messageLinks(body)).toEqual([
      { href: "https://docs.exemple.fr/plan", label: "le plan" },
      { href: "https://exemple.fr/page", label: null },
    ]);
  });

  it("un intitulé qui n'est qu'une adresse ne compte pas", () => {
    expect(messageLinks("[exemple.fr](https://exemple.fr)")).toEqual([{ href: "https://exemple.fr", label: null }]);
  });

  it("ni courriels ni pastilles", () => {
    expect(messageLinks("<mailto:contact@exemple.fr> https://matrix.to/#/@alice:example.org")).toEqual([]);
  });
});

describe("repli en texte brut", () => {
  it("si l'analyse du HTML échoue, le message reste lisible et rien ne remonte", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    vi.stubGlobal(
      "DOMParser",
      class {
        parseFromString(): never {
          throw new Error("analyse impossible");
        }
      },
    );
    const html = '<p>Voir <a href="https://exemple.fr">exemple</a></p>';
    // Texte brut : aucun lien n'en est tiré, et l'erreur est notée.
    expect(messageLinks("Voir https://exemple.fr", html)).toEqual([]);
    expect(warn).toHaveBeenCalledOnce();
  });
});
