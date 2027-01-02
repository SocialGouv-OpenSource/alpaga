// @vitest-environment jsdom
//
// HTML reçu (format `org.matrix.custom.html`) : nettoyage par liste blanche,
// liens, images, couleurs, puis le rendu (pastilles, repli). Cas de la revue
// du rendu (#36) et de #95. jsdom fournit le DOM de ces tests : dépendance de
// développement seulement, accordée par l'utilisateur le 2026-12-13.

import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { messageLinks, parseHtml, RichBody, type RichElement, type RichNode } from "./markdown";

/** Toutes les balises de l'arbre, à plat. */
function elements(nodes: RichNode[]): RichElement[] {
  return nodes.flatMap((n) => (typeof n === "string" ? [] : [n, ...elements(n.children)]));
}

/** Texte de l'arbre, sans les balises. */
function text(nodes: RichNode[]): string {
  return nodes.map((n) => (typeof n === "string" ? n : text(n.children))).join("");
}

describe("balises écartées avec tout leur contenu", () => {
  it.each([
    "script",
    "style",
    "iframe",
    "svg",
    "math",
    "object",
    "noscript",
    "template",
    "textarea",
    "select",
    "button",
    "form",
    "video",
    "audio",
    "canvas",
    "map",
    "title",
    "mx-reply",
  ])("<%s>", (tag) => {
    expect(text(parseHtml(`<p>avant</p><${tag}>secret</${tag}><p>après</p>`))).toBe("avantaprès");
  });

  it.each(["input", "embed", "link", "meta", "base", "source"])("<%s> (sans contenu)", (tag) => {
    const nodes = parseHtml(`<p>a<${tag} src="https://exemple.fr/x" href="https://exemple.fr/x">b</p>`);
    expect(nodes).toEqual([{ tag: "p", children: ["a", "b"] }]);
  });
});

describe("balises et attributs", () => {
  it("aucun attribut n'est repris, hors ceux prévus", () => {
    const html = '<p onclick="alert(1)" style="color: #ff0000" class="x" id="y">texte</p>';
    expect(parseHtml(html)).toEqual([{ tag: "p", children: ["texte"] }]);
  });

  it("une balise inconnue est déballée : son texte reste", () => {
    const nodes = parseHtml("<marquee>défilant</marquee>");
    expect(elements(nodes)).toEqual([]);
    expect(text(nodes)).toBe("défilant");
  });
});

describe("liens", () => {
  it.each([
    "javascript:alert(1)",
    " JavaScript:alert(1)",
    "java&#x09;script:alert(1)",
    "data:text/html,bonjour",
    "vbscript:msgbox(1)",
    "file:///etc/hosts",
    "//exemple.fr/page",
  ])("href « %s » → le texte seul", (href) => {
    const nodes = parseHtml(`<a href="${href}">cliquer</a>`);
    expect(elements(nodes)).toEqual([]);
    expect(text(nodes)).toBe("cliquer");
  });

  it.each(["https://exemple.fr/page", "http://exemple.fr/page", "mailto:contact@exemple.fr"])(
    "href « %s » → un lien",
    (href) => {
      expect(parseHtml(`<a href="${href}">ici</a>`)).toEqual([{ tag: "a", children: ["ici"], attrs: { href } }]);
    },
  );

  it("les adresses du texte deviennent des liens, pas celles du code", () => {
    const link = elements(parseHtml("<p>voir https://exemple.fr/page.</p>")).find((e) => e.tag === "a");
    expect(link?.attrs?.href).toBe("https://exemple.fr/page");
    expect(elements(parseHtml("<code>https://exemple.fr/page</code>")).some((e) => e.tag === "a")).toBe(false);
  });

  it("les liens d'un texte masqué restent cachés", () => {
    const html =
      '<p>Voir <a href="https://exemple.fr/public">ceci</a> et <span data-mx-spoiler="surprise"><a href="https://exemple.fr/cache">cela</a></span></p>';
    expect(messageLinks("", html)).toEqual([{ href: "https://exemple.fr/public", label: "ceci" }]);
    expect(elements(parseHtml(html)).find((e) => e.tag === "spoiler")?.attrs).toEqual({ reason: "surprise" });
  });
});

describe("images", () => {
  it("une image hors mxc:// n'est jamais chargée : son texte alternatif seul", () => {
    const nodes = parseHtml('<img src="https://exemple.fr/pixel.png" alt="traceur">');
    expect(elements(nodes)).toEqual([]);
    expect(text(nodes)).toBe("traceur");
    expect(parseHtml('<img src="data:image/png;base64,AAAA">')).toEqual([]);
  });

  it("une image mxc:// est gardée, sa hauteur bornée à 64", () => {
    expect(parseHtml('<img src="mxc://exemple.fr/emoji" alt="emoji" height="500">')).toEqual([
      { tag: "img", children: [], attrs: { src: "mxc://exemple.fr/emoji", alt: "emoji", height: "64" } },
    ]);
  });
});

describe("couleurs, listes et tableaux", () => {
  it("couleurs au format #rrggbb seulement", () => {
    expect(parseHtml('<span data-mx-color="#00aa00" data-mx-bg-color="#ffffff">vert</span>')).toEqual([
      { tag: "span", children: ["vert"], attrs: { color: "#00aa00", bg: "#ffffff" } },
    ]);
    expect(parseHtml('<font color="#aa0000">rouge</font>')).toEqual([
      { tag: "span", children: ["rouge"], attrs: { color: "#aa0000" } },
    ]);
    for (const color of ["red", "#0a0", "rgb(0, 0, 0)", "#00aa00; background: url(https://exemple.fr/x)"]) {
      expect(parseHtml(`<span data-mx-color="${color}">texte</span>`)).toEqual(["texte"]);
    }
  });

  it("numéro de départ d'une liste : de 1 à 9 chiffres", () => {
    const start = (value: string) => (parseHtml(`<ol start="${value}"><li>a</li></ol>`)[0] as RichElement).attrs;
    expect(start("3")).toEqual({ start: "3" });
    for (const value of ["1", "1234567890", "-2", "3abc", ""]) expect(start(value)).toBeUndefined();
  });

  it("alignement des cellules : gauche, centre ou droite", () => {
    const cell = (html: string) =>
      elements(parseHtml(`<table><tr>${html}</tr></table>`)).find((e) => e.tag === "td")?.attrs;
    expect(cell('<td align="center">a</td>')).toEqual({ align: "center" });
    expect(cell('<td style="text-align: right">a</td>')).toEqual({ align: "right" });
    expect(cell('<td align="justify">a</td>')).toBeUndefined();
  });
});

describe("blocs de code (#788)", () => {
  const code = (html: string) => elements(parseHtml(html)).find((e) => e.tag === "code")?.attrs;
  it("la langue d'Element : class=\"language-…\"", () => {
    expect(code('<pre><code class="language-bash">echo ok</code></pre>')).toEqual({ lang: "bash" });
    expect(code('<pre><code class="hljs language-c++">int a;</code></pre>')).toEqual({ lang: "c++" });
  });
  it("une classe sans langue, ou une langue douteuse, ne passe pas", () => {
    expect(code('<pre><code class="hljs">x</code></pre>')).toBeUndefined();
    expect(code('<pre><code class="language-<script>">x</code></pre>')).toBeUndefined();
  });
});

describe("rendu", () => {
  let container: HTMLDivElement;
  let root: Root;

  beforeEach(() => {
    vi.useFakeTimers();
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    container = document.createElement("div");
    root = createRoot(container);
  });

  afterEach(() => {
    act(() => root.unmount());
    vi.restoreAllMocks();
    // « Code copié. » s'efface 6 s plus tard : rien ne reste en attente à la fin du fichier (#1787).
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("pastille : le nom vient de l'identifiant, jamais du texte du lien (#95)", async () => {
    const html = '<a href="https://matrix.to/#/@alpaga.test-exemple.fr:agent.exemple.fr">Texte trompeur</a>';
    await act(async () => root.render(<RichBody body="Texte trompeur" html={html} />));
    expect(container.querySelector("a.pill")?.textContent).toBe("Alpaga Test");
    expect(container.textContent).not.toContain("Texte trompeur");
  });

  it("une erreur d'affichage n'emporte que son message, montré en texte brut", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    const trap = (): never => {
      throw new Error("affichage impossible");
    };
    await act(async () =>
      root.render(
        <>
          <RichBody body="**premier**" after={trap} />
          <RichBody body="**second**" />
        </>,
      ),
    );
    const bodies = container.querySelectorAll(".md");
    expect(bodies[0].textContent).toBe("**premier**");
    expect(bodies[0].querySelector("strong")).toBeNull();
    expect(bodies[1].querySelector("strong")?.textContent).toBe("second");
  });

  describe("listes de tâches (#2012)", () => {
    /** Chaque élément : « x » fait, « o » à faire, « - » ordinaire, puis son texte. */
    const lire = async (body: string, html?: string) => {
      await act(async () => root.render(<RichBody body={body} html={html} />));
      return [...container.querySelectorAll("li")].map((li) => {
        const box = li.querySelector(":scope > .md-task-box, :scope > p > .md-task-box");
        const etat = { Fait: "x", "À faire": "o" }[box?.getAttribute("aria-label") ?? ""] ?? "-";
        expect(li.classList.contains("md-task")).toBe(!!box);
        const copie = li.cloneNode(true) as Element;
        for (const mark of copie.querySelectorAll(".md-task-mark")) mark.remove();
        return `${etat} ${copie.textContent!.trim()}`;
      });
    };

    it("« [ ] » et « [x] » deviennent des cases, aussi dans une liste imbriquée ou numérotée", async () => {
      expect(await lire("- [ ] relire\n- [x] **envoyer**\n- autre")).toEqual(["o relire", "x envoyer", "- autre"]);
      expect(await lire("- [X] un\n  - [ ] deux")).toEqual(["x undeux", "o deux"]);
      expect(await lire("1. [x] un\n2. [ ] deux")).toEqual(["x un", "o deux"]);
      // Liste aérée : la case est dans le paragraphe, sur la ligne du texte.
      expect(await lire("- [x] un\n\n- [ ] deux")).toEqual(["x un", "o deux"]);
      expect(container.querySelectorAll("li > p > .md-task-box")).toHaveLength(2);
    });

    it("dans le HTML reçu aussi", async () => {
      expect(await lire("", "<ul><li>[x] un</li><li>\n<p>[ ] deux</p>\n</li><li>[ ] <b>trois</b></li></ul>")).toEqual(["x un", "o deux", "o trois"]);
    });

    it("ailleurs qu’en tête d’un élément, le texte ne change pas", async () => {
      for (const body of ["[x] hors d’une liste", "- fait [x] ou non", "- `[x] code`", "- \\[x] échappé", "- [x]", "- [x]collé", "- [xx] deux", "```\n- [x] code\n```"]) {
        await lire(body);
        expect(container.querySelector(".md-task-box"), body).toBeNull();
        expect(container.textContent, body).toContain("[x");
      }
      // Dans un bloc de code reçu en HTML, une liste garde son texte tel quel.
      await lire("", "<pre><ul><li>[x] a</li></ul></pre>");
      expect(container.querySelector(".md-task-box")).toBeNull();
      expect(container.textContent).toContain("[x] a");
      await lire("- [x](https://exemple.fr/) lien");
      expect(container.querySelector(".md-task-box")).toBeNull();
      expect(container.querySelector("a")?.textContent).toBe("x");
    });
  });

  it("bloc de code : « Copier » copie son texte, avec sa langue dans le nom du bouton (#788)", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    await act(async () => root.render(<RichBody body={"```bash\necho un\necho deux\n```"} />));
    expect(container.querySelector(".md-code-lang")?.textContent).toBe("bash");
    const button = container.querySelector<HTMLButtonElement>(".md-copy");
    expect(button?.getAttribute("aria-label")).toBe("Copier le code bash");
    await act(async () => button?.click());
    expect(writeText).toHaveBeenCalledWith("echo un\necho deux");
    expect(button?.textContent).toBe("Copié");
  });
});
