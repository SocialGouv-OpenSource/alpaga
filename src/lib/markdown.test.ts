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

/** Le peu que les essais de temps prennent de Node, sans ajouter @types/node aux dépendances. */
declare const process: {
  /** Temps du processeur pris par ce processus, en µs : depuis le début, ou depuis `depuis`. */
  cpuUsage(depuis?: { user: number; system: number }): { user: number; system: number };
};

describe("messages piégés : le temps de calcul", () => {
  // Chaque forme est lue à deux longueurs : 10 000 caractères, juste sous le plafond
  // pour que le Markdown soit lu, et 625. Un texte long est comparé à 16 textes courts,
  // soit autant de caractères. Si le temps croît comme la longueur, les deux coûtent
  // autant : rapport vers 1. S'il croît comme son carré, le long coûte 16 fois plus.
  //
  // Le temps compté est celui du processeur pour ce processus, pas celui de l'horloge
  // (#421). Sur une machine chargée, l'essai attend son tour, et ces attentes tombaient
  // surtout dans la lecture longue : à l'horloge, le rapport montait jusqu'à 190 pour
  // une borne de 64. Le temps du processeur ne compte pas les attentes. Vitest lance
  // chaque fichier d'essais dans son propre processus (`pool: "forks"`, dans
  // vitest.config.ts) : les autres fichiers ne comptent pas non plus.
  //
  // Restent les à-coups qui coûtent vraiment au processeur : caches vidés par les autres
  // programmes, cœurs plus lents, ramasse-miettes. Les deux mesures alternent donc, et
  // chacune garde le meilleur de 7 essais. La mesure est refaite, 5 fois au plus, tant
  // que le rapport n'est pas du bon côté de la borne : un vrai retour en arrière la
  // dépasse à chaque fois (#212, #282).
  const LONG = 10_000;
  const COURT = LONG / 16;
  /** `motif` répété, sur moins de `n` caractères. */
  const repete = (motif: string) => (n: number) => motif.repeat(Math.floor(n / motif.length) - 1);
  // Délai de Vitest de ces essais seulement. Le temps du processeur ne dépend pas de la
  // charge, celui de l'horloge si : sous une charge de 400 pour 14 cœurs, une seconde de
  // processeur en prend 30 à l'horloge. Ce délai n'arrête qu'une lecture sans fin.
  const DELAI = 120_000;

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

  type Lecture = (texte: string) => unknown;

  /** Temps du processeur, en ms, de `fois` lectures du texte. */
  function lire(texte: string, fois: number, lecture: Lecture): number {
    const debut = process.cpuUsage();
    for (let k = 0; k < fois; k++) lecture(texte);
    const { user, system } = process.cpuUsage(debut);
    return (user + system) / 1000;
  }

  /** Meilleur temps d'une lecture du texte long, et son rapport à 16 textes courts. */
  function croissance(forme: (n: number) => string, lecture: Lecture): { rapport: number; long: number } {
    const long = forme(LONG);
    const court = forme(COURT);
    expect(long.length).toBeLessThanOrEqual(LONG);
    lire(long, 1, lecture);
    // Au moins 5 ms par mesure : en dessous, les appels et les à-coups pèsent trop. Le
    // nombre de lectures se règle sur la plus rapide de 3 : une seule lecture lente le
    // ferait trop petit.
    const unique = Math.min(lire(long, 1, lecture), lire(long, 1, lecture), lire(long, 1, lecture));
    const fois = Math.ceil(5 / Math.max(unique, 0.001));
    lire(court, 16 * fois, lecture);
    let tLong = Infinity;
    let tCourts = Infinity;
    for (let essai = 0; essai < 7; essai++) {
      tLong = Math.min(tLong, lire(long, fois, lecture));
      tCourts = Math.min(tCourts, lire(court, 16 * fois, lecture));
    }
    return { rapport: tLong / tCourts, long: tLong / fois };
  }

  /** Rapports mesurés jusqu'au premier qui convient (5 au plus), et meilleur temps long. */
  function mesurer(
    forme: (n: number) => string,
    lecture: Lecture,
    convient: (rapport: number) => boolean,
  ): { rapports: number[]; long: number } {
    const rapports: number[] = [];
    let long = Infinity;
    for (let tour = 0; tour < 5; tour++) {
      const mesure = croissance(forme, lecture);
      rapports.push(mesure.rapport);
      long = Math.min(long, mesure.long);
      if (convient(mesure.rapport)) break;
    }
    return { rapports, long };
  }

  /** Les rapports mesurés, pour le message d'un échec. */
  const lus = (rapports: number[]) => rapports.map((r) => r.toFixed(2).replace(".", ",")).join(" ; ");

  // Le cube de la longueur donnerait un rapport de 256 : la borne de 64 sépare le carré
  // (16) du cube, et celle de 4 la longueur (1) du carré. Une seconde de processeur au
  // plafond laisse une marge large : les formes les plus lentes y prennent moins de
  // 100 ms sur un Mac sans charge.
  it.each(formes.filter(([, , carre]) => !carre))(
    "%s : temps qui croît comme la longueur",
    (_, forme) => {
      const { rapports, long } = mesurer(forme, parseMarkdown, (r) => r < 4);
      expect(Math.min(...rapports), `rapports mesurés : ${lus(rapports)}`).toBeLessThan(4);
      expect(long).toBeLessThan(1000);
    },
    DELAI,
  );

  // Les formes pour lesquelles le Markdown s'arrête à 10 000 caractères.
  it.each(formes.filter(([, , carre]) => carre))(
    "%s : pas pire que le carré de la longueur, et moins d'une seconde",
    (_, forme) => {
      const { rapports, long } = mesurer(forme, parseMarkdown, (r) => r < 64);
      expect(Math.min(...rapports), `rapports mesurés : ${lus(rapports)}`).toBeLessThan(64);
      expect(long).toBeLessThan(1000);
    },
    DELAI,
  );

  // Contre-essais : la même mesure voit toujours une lecture qui croît comme le carré de
  // la longueur, ou comme son cube. Chacune fait `longueur ** puissance / diviseur` tours
  // d'une boucle simple, quelques dizaines de millisecondes pour le texte long.
  /** Où les contre-essais rangent leur résultat : une boucle sans effet pourrait être retirée. */
  const puits = new Int32Array(1);
  const enPuissance =
    (puissance: number, diviseur: number): Lecture =>
    (texte) => {
      const tours = Math.floor(texte.length ** puissance / diviseur);
      let somme = 0;
      for (let i = 0; i < tours; i++) somme = (somme + texte.charCodeAt(i % texte.length) * i) | 0;
      puits[0] ^= somme;
    };

  it.each([
    ["une lecture qui croît comme le carré de la longueur dépasse la borne de 4", enPuissance(2, 4), 4],
    ["une lecture qui croît comme le cube de la longueur dépasse la borne de 64", enPuissance(3, 40_000), 64],
  ] as const)(
    "contre-essai : %s",
    (_, lecture, borne) => {
      const { rapports } = mesurer(repete("a"), lecture, (r) => r > borne);
      expect(Math.max(...rapports), `rapports mesurés : ${lus(rapports)}`).toBeGreaterThan(borne);
    },
    DELAI,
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

describe("cellules d'un tableau", () => {
  /** Le texte des cellules, ligne par ligne. */
  const lignes = (markdown: string) =>
    elements(parseMarkdown(markdown))
      .filter((e) => e.tag === "tr")
      .map((ligne) => ligne.children.map((cellule) => text([cellule])));

  it.each([
    ["a|b\n-|-\n1|2", [["a", "b"], ["1", "2"]]],
    ["|a|b|\n|-|-|\n||2|", [["a", "b"], ["", "2"]]],
    ["a\\|b|c\n-|-\n1|2\\|3", [["a|b", "c"], ["1", "2|3"]]],
    ["a|b\n-|-\n\\|\\||\\|", [["a", "b"], ["||", "|"]]],
    ["a|b\\|\n-|-", [["a", "b|"]]],
  ])("%j", (markdown, attendu) => {
    expect(lignes(markdown)).toEqual(attendu);
  });
});
