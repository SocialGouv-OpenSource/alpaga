// @vitest-environment jsdom
// Brouillons des zones de saisie (#317) : rangés peu après la frappe, repris à
// l'ouverture du canal ou du fil sur une page neuve, comme après la mort du
// processus de rendu. Avec la démo, qui les garde dans l'onglet comme le moteur
// dans la base du compte. Données fictives uniquement.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { draftHtml, editableMentions, withMentions } from "./mentions";

/** Brouillons de la démo, dans l'onglet. */
const KEY = "alpaga.demo.drafts";
const kept = (): Record<string, { text: string; html: string | null }> =>
  JSON.parse(sessionStorage.getItem(KEY) ?? "{}");

/** Le store d'une page neuve, dans le même onglet : la démo, sans canal ouvert. */
async function freshPage() {
  vi.resetModules();
  const store = await import("./store");
  store.setAutoOpen(false);
  await store.enterDemo();
  return store;
}

/** Laisse passer le délai avant l'écriture d'un brouillon. */
const typingPause = () => vi.advanceTimersByTimeAsync(600);

beforeEach(() => {
  vi.useFakeTimers();
  sessionStorage.clear();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("brouillons gardés par le moteur", () => {
  it("rangés peu après la frappe, puis repris sur une page neuve", async () => {
    let store = await freshPage();
    await store.openChannel("general", true);
    store.setDraft("general", "Bonjour à tous");
    await vi.advanceTimersByTimeAsync(100);
    expect(kept()).toEqual({});
    await typingPause();
    expect(kept()).toEqual({ general: { text: "Bonjour à tous", html: null } });

    store = await freshPage();
    // Lu dès la liste des salons (#652), pour le crayon de sa ligne : avant même l'ouverture du canal.
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().drafts.general).toBe("Bonjour à tous");
    await store.openChannel("general", true);
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().drafts.general).toBe("Bonjour à tous");
  });

  it("un par fil, à part de celui du canal", async () => {
    let store = await freshPage();
    await store.openThread("migration", "$m1");
    store.setDraft("migration|$m1", "Réponse dans le fil");
    await typingPause();
    expect(kept()).toEqual({ "migration|$m1": { text: "Réponse dans le fil", html: null } });

    store = await freshPage();
    await store.openThread("migration", "$m1");
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().drafts["migration|$m1"]).toBe("Réponse dans le fil");
    expect(store.getState().drafts.migration).toBeUndefined();
  });

  it("les mentions choisies reviennent avec le texte", async () => {
    let store = await freshPage();
    await store.openChannel("general", true);
    store.setDraft("general", "Bonjour @Alice Martin !");
    store.addMention("general", { label: "@Alice Martin", userId: "@alice:demo" }, false);
    await typingPause();
    expect(kept().general.html).toBe('Bonjour <a href="https://matrix.to/#/@alice:demo">@Alice Martin</a> !');

    store = await freshPage();
    await store.openChannel("general", true);
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().drafts.general).toBe("Bonjour @Alice Martin !");
    expect(store.getState().mentionRefs.general).toEqual([{ label: "@Alice Martin", userId: "@alice:demo" }]);
  });

  it("effacé tout de suite à l'envoi, sans attendre le délai", async () => {
    const store = await freshPage();
    await store.openChannel("general", true);
    store.setDraft("general", "Message à envoyer");
    await typingPause();
    expect(kept().general).toBeDefined();

    // Une frappe en attente ne revient pas après l'envoi.
    store.setDraft("general", "Message à envoyer !");
    await store.send("general", null, "Message à envoyer !");
    await vi.advanceTimersByTimeAsync(0);
    expect(kept()).toEqual({});
    await typingPause();
    expect(kept()).toEqual({});
  });

  it("ce qui est tapé avant la reprise l'emporte sur le brouillon gardé", async () => {
    sessionStorage.setItem(KEY, JSON.stringify({ general: { text: "Ancien brouillon", html: null } }));
    const store = await freshPage();
    const opening = store.openChannel("general", true);
    store.setDraft("general", "Nouveau texte");
    await opening;
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().drafts.general).toBe("Nouveau texte");
    await typingPause();
    expect(kept().general.text).toBe("Nouveau texte");
  });

  it("repris une seule fois : un texte vidé ne revient pas au retour dans le canal", async () => {
    sessionStorage.setItem(KEY, JSON.stringify({ general: { text: "Ancien brouillon", html: null } }));
    const store = await freshPage();
    await store.openChannel("general", true);
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().drafts.general).toBe("Ancien brouillon");
    store.setDraft("general", "");
    await vi.advanceTimersByTimeAsync(0);
    expect(kept()).toEqual({});

    await store.openChannel("produit", true);
    await store.openChannel("general", true);
    await vi.advanceTimersByTimeAsync(0);
    expect(store.getState().drafts.general).toBe("");
  });

  it("rangés tout de suite quand l'app quitte l'écran", async () => {
    const store = await freshPage();
    await store.openChannel("general", true);
    store.setDraft("general", "Tapé juste avant de changer d'app");
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    visibility.mockRestore();
    await vi.advanceTimersByTimeAsync(0);
    expect(kept().general.text).toBe("Tapé juste avant de changer d'app");
  });

  it("oubliés à la fin de la session, sans écriture en attente", async () => {
    const store = await freshPage();
    await store.openChannel("general", true);
    store.setDraft("general", "Pas encore rangé");
    store.onSession({ kind: "loggedOut", error: null, kept: false });
    await typingPause();
    expect(kept()).toEqual({});
  });

  describe("conversation pas encore créée (#1655)", () => {
    const lea = { userId: "@lea:demo", name: "Léa Exemple", avatar: null, email: null, external: false };
    const direct = (): { person: typeof lea; text: string }[] =>
      JSON.parse(sessionStorage.getItem("alpaga.demo.directDrafts") ?? "[]");

    it("le texte et la personne reviennent sur une page neuve, dans « Brouillons »", async () => {
      let store = await freshPage();
      await store.messagePerson(lea);
      const key = store.directKey(lea.userId);
      store.setDraft(key, "Premier message");
      await typingPause();
      expect(direct()).toEqual([{ person: lea, text: "Premier message" }]);
      // À part des brouillons des canaux.
      expect(kept()).toEqual({});

      store = await freshPage();
      await vi.advanceTimersByTimeAsync(0);
      const [entry] = store.draftList(store.getState());
      expect(entry).toMatchObject({ person: lea, text: "Premier message" });
      store.openDraft(entry);
      await vi.advanceTimersByTimeAsync(0);
      expect(store.getState().view).toBe("direct");
      expect(store.getState().directDraft).toEqual(lea);
      expect(store.getState().drafts[key]).toBe("Premier message");

      store.deleteDraft(key);
      await vi.advanceTimersByTimeAsync(0);
      expect(direct()).toEqual([]);
    });

    it("gardé jusqu'à ce que la conversation existe ; le message parti, rien ne revient", async () => {
      const store = await freshPage();
      await store.messagePerson(lea);
      const key = store.directKey(lea.userId);
      store.setDraft(key, "Premier message");
      await typingPause();
      const sending = store.sendFirstMessage("Premier message");
      await vi.advanceTimersByTimeAsync(100);
      // Le moteur crée encore la conversation : la zone est vide, le texte reste rangé.
      expect(store.getState().drafts[key]).toBe("");
      expect(direct()).toEqual([{ person: lea, text: "Premier message" }]);
      await vi.advanceTimersByTimeAsync(1_000);
      await sending;
      await vi.advanceTimersByTimeAsync(0);
      expect(direct()).toEqual([]);
      expect(store.draftList(store.getState())).toEqual([]);
    });

    it("la conversation créée entre-temps : rangé dans le canal tout de suite, puis effacé d'ici", async () => {
      let store = await freshPage();
      const { id, peer } = store.getState().channels.find((c) => c.kind === "dm" && c.peer && !c.invited)!;
      const person = { ...lea, userId: peer! };
      const key = store.directKey(person.userId);
      sessionStorage.setItem("alpaga.demo.directDrafts", JSON.stringify([{ person, text: "Premier message" }]));
      store = await freshPage();
      await vi.advanceTimersByTimeAsync(0);
      expect(store.getState().drafts[key]).toBe("Premier message");
      const order: string[] = [];
      const write = Storage.prototype.setItem;
      const spy = vi.spyOn(Storage.prototype, "setItem").mockImplementation(function (this: Storage, name, value) {
        order.push(name);
        write.call(this, name, value);
      });
      expect(await store.messagePerson(person)).toBe(id);
      // Sans attendre la fin de la frappe : l'arrêt de l'app ne perd rien.
      await vi.advanceTimersByTimeAsync(0);
      spy.mockRestore();
      expect(kept()[id]?.text).toBe("Premier message");
      expect(store.getState().drafts[key]).toBe("");
      expect(direct()).toEqual([]);
      expect(order.filter((name) => name.endsWith("rafts"))).toEqual([KEY, "alpaga.demo.directDrafts"]);
    });

    describe("créer la conversation est refusé (#1820)", () => {
      beforeEach(() => {
        // Absent de jsdom ; le store cherche le champ où le texte revient.
        vi.stubGlobal("CSS", { escape: (text: string) => text.replace(/[^\w-]/g, "\\$&") });
        vi.doMock("./demo", async (original) => {
          const demo = await original<typeof import("./demo")>();
          return {
            ...demo,
            createDemoBackend: () => ({
              ...demo.createDemoBackend(),
              startDirect: async () => {
                await new Promise((resolve) => setTimeout(resolve, 500));
                throw new Error("refusé");
              },
            }),
          };
        });
      });

      afterEach(() => {
        vi.doUnmock("./demo");
        vi.unstubAllGlobals();
      });

      it("le texte revient dans la zone de saisie, et reste gardé pour une page neuve", async () => {
        let store = await freshPage();
        await store.messagePerson(lea);
        const key = store.directKey(lea.userId);
        store.setDraft(key, "Premier message");
        const sending = store.sendFirstMessage("Premier message");
        expect(store.getState().drafts[key]).toBe("");
        await vi.advanceTimersByTimeAsync(600);
        await sending;
        expect(store.getState().toast).toMatch(/^Message non envoyé\s: refusé$/);
        expect(store.getState()).toMatchObject({ view: "direct", directDraft: lea, directSending: false });
        expect(store.getState().drafts[key]).toBe("Premier message");
        await typingPause();
        expect(direct()).toEqual([{ person: lea, text: "Premier message" }]);

        store = await freshPage();
        await vi.advanceTimersByTimeAsync(0);
        expect(store.getState().drafts[key]).toBe("Premier message");
      });

      it("refus arrivé après un changement de compte : le texte ne va pas à l'autre", async () => {
        const store = await freshPage();
        await store.messagePerson(lea);
        const key = store.directKey(lea.userId);
        const sending = store.sendFirstMessage("Premier message");
        await vi.advanceTimersByTimeAsync(100);
        store.onSession({ kind: "loggedOut", error: null, kept: false });
        store.onSession({ kind: "ready", userId: "@autre:demo", displayName: "Autre", avatar: null, verified: true });
        await vi.advanceTimersByTimeAsync(600);
        await sending;
        expect(store.getState().drafts[key]).toBeUndefined();
        expect(store.draftList(store.getState())).toEqual([]);
      });
    });

    it("oublié à la fin de la session, avec la personne, sans écriture en attente (#1820)", async () => {
      const store = await freshPage();
      await store.messagePerson(lea);
      const key = store.directKey(lea.userId);
      store.setDraft(key, "Pas encore rangé");
      store.onSession({ kind: "loggedOut", error: null, kept: false });
      await typingPause();
      expect(direct()).toEqual([]);
      expect(store.getState().drafts[key]).toBeUndefined();
      expect(store.getState().directPeople).toEqual({});
      expect(store.getState().directDraft).toBeNull();
    });
  });
});

describe("brouillon en HTML", () => {
  const alice = { label: "@Alice Martin", userId: "@alice:demo" };
  const bob = { label: "@Bob", userId: "@bob:demo" };

  it("rien sans mention dans le texte", () => {
    expect(draftHtml("Bonjour", [])).toBeNull();
    expect(draftHtml("Bonjour", [alice])).toBeNull();
    // Une mention est un mot entier.
    expect(draftHtml("Salut @Bobby", [bob])).toBeNull();
  });

  it("les mentions en liens matrix.to, le reste échappé", () => {
    expect(draftHtml('<b>"Q&R"</b> @Bob', [bob])).toBe(
      '&lt;b&gt;&quot;Q&amp;R&quot;&lt;/b&gt; <a href="https://matrix.to/#/@bob:demo">@Bob</a>',
    );
  });

  it("texte et mentions retrouvés à la reprise", () => {
    const text = "@Bob et @Alice Martin, puis @Bob encore\net `@Alice Martin` en code";
    const html = draftHtml(text, [alice, bob]);
    expect(html).not.toBeNull();
    const back = editableMentions(text, html);
    expect(back.text).toBe(text);
    expect(new Map(back.refs.map((ref) => [ref.label, ref.userId]))).toEqual(
      new Map([
        ["@Bob", "@bob:demo"],
        ["@Alice Martin", "@alice:demo"],
      ]),
    );
  });
});

describe("canal cité avec « # » (#1812)", () => {
  const href = "https://matrix.to/#/!salon:exemple.fr?via=exemple.fr&via=exemple.org";
  const general = { label: "#général", href };
  const marie = { label: "@Marie", userId: "@marie:exemple.fr" };

  it("se retrouve dans un brouillon repris et un message modifié, avec son lien", () => {
    const text = "@Marie : #général puis #général";
    const back = editableMentions(text, draftHtml(text, [general, marie]));
    expect(back.text).toBe(text);
    expect(back.refs).toEqual([marie, general, general]);
  });

  it("une personne choisie dans un lien tapé « [#…](…) » n’est pas écrite deux fois (#1981)", () => {
    const text = "[#projet de @Marie](https://exemple.fr)";
    const html = draftHtml(text, [marie]);
    expect(html).toBe(`[#projet de <a href="https://matrix.to/#/${marie.userId}">@Marie</a>](https://exemple.fr)`);
    expect(editableMentions(text, html)).toEqual({ text, refs: [marie] });
  });

  it("deux personnes du même nom gardent chacune leur lien dans un message modifié (#1981)", () => {
    const [un, deux] = ["@un:exemple.fr", "@deux:exemple.fr"];
    const pill = (id: string, shown: string) => `<a href="https://matrix.to/#/${id}">${shown}</a>`;
    // Envoyé par Alpaga : le texte les distingue déjà.
    const text = "@Marie Dupont et @Marie Dupont (Atlas)";
    const sent = `${pill(un, "Marie Dupont")} et ${pill(deux, "Marie Dupont (Atlas)")}`;
    const back = editableMentions(text, sent);
    expect(back.text).toBe(text);
    expect(withMentions(back.text, back.refs).mentions?.userIds).toEqual([un, deux]);
    // Envoyé par Element, qui leur donne le même texte ; la première revient ensuite.
    const same = editableMentions("Marie Dupont, Marie Dupont, Marie Dupont", [un, deux, un].map((id) => pill(id, "Marie Dupont")).join(", "));
    expect(same.text).toBe("@Marie Dupont, @Marie Dupont (2), @Marie Dupont");
    expect(withMentions(same.text, same.refs).mentions?.userIds).toEqual([un, deux]);
  });

  it("un lien tapé en Markdown vers un canal reste comme il est écrit", () => {
    for (const shown of ["le canal", "#général"]) {
      const text = `Voir [${shown}](${href})`;
      const html = `Voir <a href="${href.replace("&", "&amp;")}">${shown}</a>`;
      expect(editableMentions(text, html)).toEqual({ text, refs: [] });
    }
  });

  it("à côté d’un lien tapé vers un canal du même nom, le canal choisi garde le sien (#1910)", () => {
    const autre = "https://matrix.to/#/!autre:exemple.fr";
    for (const typed of [`[#général](${autre})`, `[#général](${href})`, `[voir #général](${autre})`]) {
      const shown = typed.slice(1, typed.indexOf("]"));
      const link = typed.slice(typed.indexOf("(") + 1, -1).replace("&", "&amp;");
      const text = `${typed} et #général`;
      const sent = `<a href="${link}">${shown}</a> et <a href="${href.replace("&", "&amp;")}">#général</a>`;
      // Le message envoyé, puis le brouillon.
      for (const html of [sent, draftHtml(text, [general])]) expect(editableMentions(text, html), typed).toEqual({ text, refs: [general] });
    }
    // En code, le lien tapé n’en est pas un dans le message envoyé.
    const code = `\`[#général](${autre})\` et #général`;
    const html = `<code>[#général](${autre})</code> et <a href="${href.replace("&", "&amp;")}">#général</a>`;
    expect(editableMentions(code, html)).toEqual({ text: code, refs: [general] });
    // Entre crochets, sans adresse : ce n’est pas un lien tapé.
    const text = "[#général] à lire";
    expect(editableMentions(text, draftHtml(text, [general])).refs).toEqual([general]);
  });
});
