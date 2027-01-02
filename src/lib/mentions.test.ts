// Mention en cours de saisie dans la zone de saisie (#22, #504).

import { describe, expect, it } from "vitest";
import { channelQuery, distinctLabel, distinctPerson, filterPeople, mentionQuery, mentionRanges, withMentions } from "./mentions";

const at = (text: string) => mentionQuery(text, text.length);

describe("mentionQuery", () => {
  it("suit ce qui est tapé depuis « @ », jusqu’à trois mots", () => {
    expect(at("Bonjour @mar")).toEqual({ start: 8, query: "mar" });
    expect(at("@marie lef")).toEqual({ start: 0, query: "marie lef" });
    expect(at("@jean-pierre l’hôte")).toEqual({ start: 0, query: "jean-pierre l’hôte" });
    expect(at("@marie.dupont")).toEqual({ start: 0, query: "marie.dupont" });
  });

  it("s’arrête à une espace finale, un retour à la ligne ou un « @ » collé", () => {
    expect(at("@marie ")).toBeNull();
    expect(at("@marie\nlef")).toBeNull();
    expect(at("adresse@exemple")).toBeNull();
  });

  it("s’arrête à la ponctuation : une question n’est pas une recherche (#504)", () => {
    expect(at("@Marie Dupont ?")).toBeNull();
    expect(at("@Marie Dupont?")).toBeNull();
    expect(at("@Marie Dupont !")).toBeNull();
    expect(at("@Marie Dupont :")).toBeNull();
    expect(at("@Marie, tu")).toBeNull();
  });
});

describe("channelQuery (#1812)", () => {
  const channelAt = (text: string) => channelQuery(text, text.length);

  it("suit ce qui est tapé depuis « # », dès une lettre", () => {
    expect(channelAt("Voir #gen")).toEqual({ start: 5, query: "gen" });
    expect(channelAt("#équipe-pro")).toEqual({ start: 0, query: "équipe-pro" });
    expect(channelAt("(#veille num")).toEqual({ start: 1, query: "veille num" });
  });

  it("laisse les titres, les numéros et les adresses", () => {
    for (const text of ["#", "# ", "# Titre", "## Titre", "##titre", "ticket #12", "page#accueil", "https://exemple.fr/#accueil"])
      expect(channelAt(text), text).toBeNull();
  });

  it("s’arrête à une espace finale, une ponctuation ou un retour à la ligne", () => {
    for (const text of ["#gen ", "#gen, voir", "#gen\nsuite"]) expect(channelAt(text), text).toBeNull();
  });
});

describe("canal cité (#1812)", () => {
  const href = "https://matrix.to/#/!salon:exemple.fr?via=exemple.fr&via=exemple.org";
  const general = { label: "#général", href };
  const marie = { label: "@Marie", userId: "@marie:exemple.fr" };

  it("part en lien, avec « #nom » dans le texte, et ne notifie personne", () => {
    expect(withMentions("Voir #général.", [general])).toEqual({
      markdown: `Voir [\\#général](<${href}>).`,
      mentions: { plain: "Voir #général.", userIds: [], room: false },
    });
    expect(withMentions("@Marie, voir #général", [general, marie]).mentions?.userIds).toEqual(["@marie:exemple.fr"]);
  });

  it("ni dans le code, ni sans avoir été choisi", () => {
    expect(withMentions("`#général`", [general]).mentions).toBeNull();
    expect(withMentions("#général", []).mentions).toBeNull();
  });
});

describe("canaux du même nom dans un message (#1910)", () => {
  const un = { label: "#général", href: "https://matrix.to/#/!un:exemple.fr?via=exemple.fr" };
  const deux = "https://matrix.to/#/!deux:exemple.fr?via=exemple.fr";
  const typed = "[#général](https://matrix.to/#/!tape:exemple.fr)";

  it("le second reçoit un texte à lui, et chacun garde son lien", () => {
    const label = distinctLabel("#général", deux, "Voir #général et ", [un]);
    expect(label).toBe("#général (2)");
    const { markdown } = withMentions(`Voir #général et ${label}.`, [un, { label, href: deux }]);
    expect(markdown).toBe(`Voir [\\#général](<${un.href}>) et [\\#général (2)](<${deux}>).`);
    expect(distinctLabel("#général (Studio)", deux, "#général (Studio)", [{ ...un, label: "#général (Studio)" }])).toBe("#général (Studio, 2)");
  });

  it("le même canal cité deux fois, ou un choix effacé, ne prend pas de numéro", () => {
    expect(distinctLabel("#général", "https://matrix.to/#/!un:exemple.fr", "#général", [un])).toBe("#général");
    expect(distinctLabel("#général", deux, "Voir ", [un])).toBe("#général");
    expect(distinctLabel("#général", deux, "#général et #général (2)", [un, { label: "#général (2)", href: deux }])).toBe("#général (2)");
  });

  it("un lien tapé à la main garde son adresse à côté du canal choisi", () => {
    const text = `${typed} et #général`;
    expect(withMentions(text, [un]).markdown).toBe(`${typed} et [\\#général](<${un.href}>)`);
    expect(mentionRanges(text, [un])).toEqual([[text.length - 8, text.length]]);
    const inside = "[voir #général ici](https://exemple.fr)";
    expect(withMentions(inside, [un])).toEqual({ markdown: inside, mentions: null });
  });
});

describe("personnes du même nom dans un message (#1981)", () => {
  const marie = (id: string, organisation = "") => ({ userId: `@${id}:exemple.fr`, name: `Marie Dupont${organisation && ` [${organisation}]`}` });
  const un = { label: "@Marie Dupont", userId: "@un:exemple.fr" };

  it("la seconde prend son organisation, ou un numéro si l’organisation ne dit rien", () => {
    const atlas = marie("deux", "Atlas");
    expect(distinctPerson(atlas, "", [un], [])).toBe("@Marie Dupont");
    expect(distinctPerson(atlas, "@Marie Dupont et ", [un], [atlas, marie("un", "Studio")])).toBe("@Marie Dupont (Atlas)");
    expect(distinctPerson(atlas, "@Marie Dupont et ", [un], [atlas, marie("un", "Atlas")])).toBe("@Marie Dupont (2)");
    expect(distinctPerson(marie("deux"), "@Marie Dupont et ", [un], [])).toBe("@Marie Dupont (2)");
    // Une troisième, de la même organisation que la seconde, qui n’est plus dans la liste.
    const refs = [un, { label: "@Marie Dupont (Atlas)", userId: atlas.userId }];
    expect(distinctPerson(marie("trois", "Atlas"), "@Marie Dupont et @Marie Dupont (Atlas)", refs, [])).toBe("@Marie Dupont (Atlas, 2)");
  });
});

describe("mentionRanges", () => {
  const refs = [
    { label: "@Marie Dupont", userId: "@marie:exemple" },
    { label: "@Marie", userId: "@autre:exemple" },
  ];

  it("repère chaque mention choisie, la plus longue d’abord", () => {
    const text = "Bonjour @Marie Dupont et @Marie !";
    expect(mentionRanges(text, refs)).toEqual([
      [8, 21],
      [25, 31],
    ]);
  });

  it("ni dans un mot plus long, ni dans le code", () => {
    expect(mentionRanges("@Marie-Claire et `@Marie` puis @Marie", refs)).toEqual([[31, 37]]);
  });

  it("rien sans mention choisie", () => {
    expect(mentionRanges("@Marie", [])).toEqual([]);
  });
});

describe("filterPeople", () => {
  const person = (name: string, local: string) => ({ name, userId: `@${local}-ministere.exemple.fr:agent.exemple.fr` });
  const members = [
    person("Karim Benali [Direction des Archives]", "karim.benali"),
    person("Marie Lefèvre [Direction des Archives]", "marie.lefevre"),
    person("Julie Moreau [Service Numérique]", "julie.moreau"),
    person("Archibald Petit [Service Numérique]", "archibald.petit"),
  ];
  const found = (query: string) => filterPeople(members, query).map((p) => p.name.split(" ")[0]);

  it("ne garde pas toute la liste pour deux lettres du nom de l’organisation (#1416)", () => {
    // « ct » et « iv » sont dans « Direction des Archives », « er » dans « Service » et « Numérique ».
    expect(found("ct")).toEqual([]);
    expect(found("iv")).toEqual([]);
    expect(found("er")).toEqual([]);
    // « re » est dans « Direction », et dans deux noms.
    expect(found("re")).toEqual(["Marie", "Julie"]);
  });

  it("cherche dans le nom, même au milieu d’un mot, sans accents, et ses mots dans tout ordre", () => {
    expect(found("fev")).toEqual(["Marie"]);
    expect(found(" LEFEVRE ")).toEqual(["Marie"]);
    expect(found("lef mar")).toEqual(["Marie"]);
    expect(found("marie lef")).toEqual(["Marie"]);
  });

  it("trouve par le début d’un mot de l’organisation, après les noms", () => {
    expect(found("num")).toEqual(["Julie", "Archibald"]);
    // Archibald par son nom, avant Karim et Marie par leur organisation.
    expect(found("arch")).toEqual(["Archibald", "Karim", "Marie"]);
    expect(found("marie archives")).toEqual(["Marie"]);
  });

  it("trouve par l’identifiant : ses mots, ou collé en entier", () => {
    const renamed = [{ name: "Bureau 12", userId: members[0].userId }, members[1]];
    expect(filterPeople(renamed, "benali")).toEqual([renamed[0]]);
    expect(filterPeople(members, members[2].userId)).toEqual([members[2]]);
    // Le serveur, commun à tout le monde, ne compte pas.
    expect(found("agent")).toEqual([]);
  });

  it("rend tout sans texte, rien pour une ponctuation absente des noms", () => {
    expect(filterPeople(members, "  ")).toEqual(members);
    expect(found("!")).toEqual([]);
  });

  it("garde le nom d’une personne qui n’a que son organisation", () => {
    const only = [{ name: "[Service Numérique]", userId: "@x:exemple.fr" }];
    expect(filterPeople(only, "service")).toEqual(only);
  });
});
