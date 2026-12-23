// Ce que la page d'un onglet peut demander du micro et de la caméra sur Mac
// (`src-tauri/src/coque/micro.js`), devant un faux moteur web : rien n'est demandé au poste.

import { describe, expect, it } from "vitest";
import source from "../../src-tauri/src/coque/micro.js?raw";

/** Une fenêtre neuve, avec son propre `getUserMedia`, qui note ce qui lui arrive. */
function fenetre(recu: unknown[]) {
  class MediaDevices {
    getUserMedia(contraintes: unknown) {
      recu.push(contraintes);
      return Promise.resolve("flux");
    }
  }
  class Navigator {
    webkitGetUserMedia() {
      recu.push("ancien nom");
    }
  }
  class HTMLIFrameElement {
    dedans: unknown = null;
    get contentWindow() {
      return this.dedans;
    }
    get contentDocument() {
      return { defaultView: this.dedans };
    }
  }
  const suivis: [string, (event: { isTrusted: boolean }) => void][] = [];
  const addEventListener = (nom: string, suivre: (event: { isTrusted: boolean }) => void) => void suivis.push([nom, suivre]);
  const arrive = (nom: string, isTrusted: boolean) => suivis.filter(([n]) => n === nom).forEach(([, suivre]) => suivre({ isTrusted }));
  return { MediaDevices, Navigator, HTMLIFrameElement, DOMException, addEventListener, arrive };
}
type Fenetre = ReturnType<typeof fenetre>;

function poser(micro: boolean, camera: boolean, cle: string | null = null) {
  const recu: unknown[] = [];
  const page = fenetre(recu);
  const script = source.replace("__MICRO__", String(micro)).replace("__CAMERA__", String(camera)).replace("__CLE__", JSON.stringify(cle));
  new Function("window", script)(page);
  return { page, recu };
}
const demander = (page: Fenetre, contraintes?: unknown) => new page.MediaDevices().getUserMedia(contraintes);
const refus = { name: "NotAllowedError" };

describe("la page ne demande que ce qui lui est accordé", () => {
  it("ni micro ni caméra : elle n'a pas de quoi demander", () => {
    const { page } = poser(false, false);
    expect("getUserMedia" in page.MediaDevices.prototype).toBe(false);
    expect("webkitGetUserMedia" in page.Navigator.prototype).toBe(false);
  });

  it("le micro seul : la caméra, et les deux ensemble, sont refusés avant le moteur", async () => {
    const { page, recu } = poser(true, false);
    for (const demande of [{ video: true }, { audio: true, video: true }, { video: {} }, { audio: true, video: null }]) {
      await expect(demander(page, demande)).rejects.toMatchObject(refus);
    }
    expect(recu).toEqual([]);
    await expect(demander(page, { audio: { channelCount: 1 }, video: false })).resolves.toBe("flux");
    expect(recu).toEqual([{ audio: { channelCount: 1 }, video: false }]);
    expect("webkitGetUserMedia" in page.Navigator.prototype).toBe(false);
  });

  it("la caméra seule : le micro est refusé", async () => {
    const { page, recu } = poser(false, true);
    await expect(demander(page, { audio: true })).rejects.toMatchObject(refus);
    await expect(demander(page, { audio: true, video: true })).rejects.toMatchObject(refus);
    await demander(page, { video: true });
    expect(recu).toEqual([{ audio: undefined, video: true }]);
  });

  it("à la demande : le micro attend un vrai geste, puis l'accord de la coque", async () => {
    const { page, recu } = poser(true, false, "abc");
    const refuse = () => expect(demander(page, { audio: true })).rejects.toMatchObject(refus);
    await refuse();
    // Un clic fait par un script, puis l'accord : rien.
    page.arrive("click", false);
    page.arrive("alpaga-micro-abc", false);
    await refuse();
    // Un vrai geste ne suffit pas, ni une autre clé.
    page.arrive("pointerdown", true);
    page.arrive("alpaga-micro-autre", false);
    await refuse();
    expect(recu).toEqual([]);
    page.arrive("alpaga-micro-abc", false);
    await expect(demander(page, { audio: true })).resolves.toBe("flux");
    await expect(demander(page, { audio: true, video: true })).rejects.toMatchObject(refus);
  });

  it("une demande qui change entre deux lectures n'est lue qu'une fois", async () => {
    const { page, recu } = poser(true, false);
    let lectures = 0;
    await demander(page, {
      audio: true,
      get video() {
        return lectures++ > 0;
      },
    });
    expect(lectures).toBe(1);
    expect(recu).toEqual([{ audio: true, video: false }]);
  });

  it("la fonction d'origine ne se remet pas", () => {
    const { page } = poser(true, false);
    const type = page.MediaDevices.prototype;
    const posee = type.getUserMedia;
    expect(Reflect.set(type, "getUserMedia", async () => "flux")).toBe(false);
    expect(Reflect.deleteProperty(type, "getUserMedia")).toBe(false);
    expect(type.getUserMedia).toBe(posee);
  });

  it("un cadre neuf est fermé dès que la page le regarde", async () => {
    for (const par of ["contentWindow", "contentDocument"] as const) {
      for (const micro of [true, false]) {
        const { page, recu } = poser(micro, false);
        const dedans = fenetre(recu);
        const cadre = Object.assign(new page.HTMLIFrameElement(), { dedans });
        void cadre[par];
        if (micro) await expect(demander(dedans, { video: true })).rejects.toMatchObject(refus);
        else expect("getUserMedia" in dedans.MediaDevices.prototype).toBe(false);
        expect(recu).toEqual([]);
      }
    }
  });
});
