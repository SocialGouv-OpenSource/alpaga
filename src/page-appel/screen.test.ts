// @vitest-environment jsdom
// Ce que la page montre et joue : rien de ce qui arrive en clair.

import { Track } from "livekit-client";
import { beforeEach, expect, it } from "vitest";
import page from "./index.html?raw";
import type { Call } from "./call";
import { Screen } from "./screen";

const OTHER = "@autre:exemple.fr:LA";

/** Une piste distante, avec les éléments qui la jouent, comme `livekit-client` les tient. */
function track(sid: string, kind: "audio" | "video", source = kind === "audio" ? Track.Source.Microphone : Track.Source.Camera) {
  const made = {
    sid,
    source,
    /** `startAudio` relance tous ces éléments à chaque clic, qu'ils soient dans la page ou non. */
    attached: [] as HTMLMediaElement[],
    attach() {
      const element = document.createElement(kind);
      made.attached.push(element);
      return element;
    },
    detach(element: HTMLMediaElement) {
      made.attached = made.attached.filter((other) => other !== element);
      return element;
    },
  };
  return made;
}

function call() {
  const tracks = [track("son", "audio"), track("image", "video")];
  const publications = tracks.map((made) => ({ track: made, source: made.source, isMuted: false, isEncrypted: true }));
  const other = { identity: OTHER, isLocal: false, trackPublications: new Map(publications.map((p, i) => [i, p])) };
  /** Le second appareil, qui n'est dans la salle que quand il publie. */
  const second = { identity: "@autre:exemple.fr:LB", isLocal: false, trackPublications: new Map() };
  const local = { identity: "@moi:exemple.fr:ICI", isLocal: true, trackPublications: new Map() };
  const state = {
    phase: { name: "inside" },
    sending: { microphone: true, camera: true },
    problem: "",
    room: { localParticipant: local, canPlaybackAudio: true, startAudio: () => Promise.resolve(), getParticipantByIdentity: (id: string) => (id === OTHER ? other : id === second.identity && second.trackPublications.size ? second : undefined) },
  };
  const key: { known: boolean; why?: "non_verifie" | "ecartee" } = { known: true };
  let members = [{ userId: "@autre:exemple.fr", deviceId: "LA", backendIdentities: [OTHER], getTransport: () => undefined }];
  const screen = new Screen(document, state as unknown as Call, {
    participants: () => members as never,
    nameOf: () => "Claude Démo",
    settings: { widgetId: "w", room: "!salon:exemple.fr", user: "@moi:exemple.fr", device: "ICI" },
    service: "https://appel.exemple.fr",
    knows: () => key.known,
    discarded: () => key.why,
    room: () => "projet-demo",
  });
  const shown = () => document.querySelectorAll("#participants video, #participants audio").length;
  const playing = () => tracks.flatMap((made) => made.attached).length;
  /** L'autre partage son écran, avec son son ; rend de quoi l'arrêter. */
  const share = (of = other, sid = "ecran") => {
    const made = [track(sid, "video", Track.Source.ScreenShare), track(`${sid}-son`, "audio", Track.Source.ScreenShareAudio)];
    const added = made.map((one) => ({ track: one, source: one.source, isMuted: false, isEncrypted: true }));
    const at = added.map((publication) => [publication.track.sid, publication] as const);
    for (const [key, publication] of at) of.trackPublications.set(key as never, publication);
    tracks.push(...made);
    return { publications: added, stop: () => at.forEach(([key]) => of.trackPublications.delete(key as never)) };
  };
  const arrive = () =>
    (members = [...members, { userId: "@autre:exemple.fr", deviceId: "LB", backendIdentities: ["@autre:exemple.fr:LB"], getTransport: () => undefined }]);
  return { screen, state, tracks, publications, shown, playing, share, second, key, arrive, gone: () => (members = []) };
}

beforeEach(() => {
  document.body.innerHTML = /<body>([\s\S]*)<\/body>/.exec(page)![1].replace(/<script[\s\S]*?<\/script>/, "");
});

it("une piste en clair n'est ni montrée ni jouée, et la page le dit", () => {
  const { screen, publications, shown, playing } = call();
  publications[0].isEncrypted = false;
  screen.render();
  expect([shown(), playing()]).toEqual([0, 0]);
  expect(document.getElementById("participants")!.textContent).toContain(
    "Son et image masqués\u00a0: l’appareil LA du compte @autre:exemple.fr les envoie sans chiffrement.",
  );
});

it("un élément retiré est détaché de sa piste : aucun clic ne peut le relancer", () => {
  const { screen, publications, shown, playing, gone } = call();
  screen.render();
  expect([shown(), playing()]).toEqual([2, 2]);
  publications[0].isMuted = true;
  screen.render();
  expect([shown(), playing()]).toEqual([1, 1]);
  // Une piste qui passe en clair : l'image d'avant comme le son.
  publications[0].isMuted = false;
  screen.render();
  publications[1].isEncrypted = false;
  screen.render();
  expect([shown(), playing()]).toEqual([0, 0]);
  publications[1].isEncrypted = true;
  screen.render();
  expect(playing()).toBe(2);
  gone();
  screen.render();
  expect([shown(), playing()]).toEqual([0, 0]);
});

it("« Rejoindre à nouveau » ne s'affiche que s'il reste quelqu'un dans l'appel", () => {
  const { screen, state, gone } = call();
  const join = () => document.getElementById("join")!;
  const status = () => document.getElementById("status")!.textContent;
  for (const name of ["left", "lost", "refused"]) {
    state.phase = { name };
    screen.render();
    expect([name, join().hidden, join().textContent]).toEqual([name, false, "Rejoindre à nouveau"]);
  }
  gone();
  for (const name of ["left", "lost", "refused"]) {
    state.phase = { name };
    screen.render();
    expect([name, join().hidden]).toEqual([name, true]);
  }
  state.phase = { name: "left" };
  screen.render();
  expect(status()).toBe("L’appel est terminé. Vous pouvez fermer l’onglet.");
});

it("une clé écartée se dit sur la vignette, et une clé arrivée ensuite la rend normale", () => {
  const { screen, key, shown, playing } = call();
  const said = () => document.querySelector("#participants .message")!.textContent;
  key.known = false;
  screen.render();
  expect(said()).toBe("En attente de sa clé de chiffrement…");
  key.why = "non_verifie";
  screen.render();
  expect(said()).toBe("Son et image masqués\u00a0: l’appareil LA du compte @autre:exemple.fr n’est pas vérifié.");
  expect([shown(), playing()]).toEqual([0, 0]);
  key.why = "ecartee";
  screen.render();
  expect(said()).toBe("Son et image masqués\u00a0: sa clé de chiffrement a été écartée.");
  // Une clé arrive : `CallKeys` oublie l'écart.
  key.known = true;
  key.why = undefined;
  screen.render();
  expect([said(), shown()]).toEqual(["", 2]);
});

it("une clé écartée après une clé acceptée se dit sans rien couper", () => {
  const { screen, key, shown, playing } = call();
  screen.render();
  key.why = "ecartee";
  screen.render();
  expect(document.querySelector("#participants .message")!.textContent).toBe(
    "Une clé de chiffrement à son nom a été écartée : son image et son son peuvent s’être arrêtés.",
  );
  expect([shown(), playing()]).toEqual([2, 2]);
});

it("l'envoi en clair se dit avant l'attente d'une clé et avant une clé écartée", () => {
  const { screen, publications, key, shown, playing } = call();
  publications[0].isEncrypted = false;
  key.known = false;
  for (const why of [undefined, "non_verifie"] as const) {
    key.why = why;
    screen.render();
    expect(document.querySelector("#participants .message")!.textContent).toContain("les envoie sans chiffrement");
    expect([shown(), playing()]).toEqual([0, 0]);
  }
});

it("le nom d'une vignette est un texte masqué, et la vignette le dit avec son état", () => {
  const { screen, publications } = call();
  publications[0].isMuted = true;
  screen.render();
  const tile = document.querySelector("#participants li")!;
  expect(tile.getAttribute("aria-label")).toBeNull();
  expect(tile.querySelector(".cache")!.textContent).toBe("Claude Démo, micro coupé");
  expect(tile.querySelector(".nom")!.getAttribute("aria-hidden")).toBe("true");
});

it("les arrivées et les départs sont annoncés, pas ceux qu'on trouve en entrant", () => {
  const { screen, arrive, gone } = call();
  const announced = () => document.getElementById("announce")!.textContent;
  screen.render();
  expect(announced()).toBe("");
  arrive();
  screen.render();
  expect(announced()).toBe("Claude Démo a rejoint l’appel.");
  gone();
  screen.render();
  expect(announced()).toBe("Claude Démo a quitté l’appel. Claude Démo a quitté l’appel.");
});

it("avant d'entrer : le micro coché, la caméra décochée, et la phrase suit les cases", () => {
  const { screen, state } = call();
  state.phase = { name: "ready" };
  screen.render();
  const box = (id: string) => document.getElementById(id) as HTMLInputElement;
  expect([box("with-microphone").checked, box("with-camera").checked]).toEqual([true, false]);
  expect(document.getElementById("why")!.textContent).toBe("1 personne est dans l’appel.");
  expect(document.getElementById("hint")!.textContent).toContain("La caméra reste éteinte");
  box("with-microphone").click();
  expect(document.getElementById("hint")!.textContent).toContain("Votre micro et votre caméra restent éteints");
  expect(document.getElementById("heading")!.textContent).toBe("Appel de groupe · #projet-demo");
});

it("un bouton qui disparaît laisse le clavier au premier qui reste", () => {
  const { screen, state } = call();
  screen.render();
  document.getElementById("leave")!.focus();
  state.phase = { name: "left" };
  screen.render();
  expect(document.activeElement?.id).toBe("join");
});

/** Les pistes jouées par chaque vignette, dans l'ordre de la page, sous son nom. */
const tiles = () =>
  [...document.querySelectorAll("li.tuile")].map((tile): [string, (string | undefined)[]] => [
    tile.querySelector("b")!.textContent!,
    [...tile.querySelectorAll<HTMLElement>("video, audio")].map((element) => element.dataset.track).sort(),
  ]);

it("un écran partagé a sa propre vignette, en premier, et la personne garde sa caméra", () => {
  const { screen, share } = call();
  screen.render();
  const sharing = share();
  screen.render();
  expect(tiles()).toEqual([
    ["Écran de Claude Démo", ["ecran", "ecran-son"]],
    ["Claude Démo", ["image", "son"]],
    ["Vous", []],
  ]);
  // Le son de l'écran n'est joué qu'une fois, même redessiné.
  screen.render();
  expect(document.querySelectorAll('[data-track="ecran-son"]').length).toBe(1);
  sharing.stop();
  screen.render();
  expect(tiles().map(([name]) => name)).toEqual(["Claude Démo", "Vous"]);
});

it("un écran n'est pas une personne : ni compté, ni annoncé comme une arrivée", () => {
  const { screen, share } = call();
  const announced = () => document.getElementById("announce")!.textContent;
  const counted = () => [document.getElementById("head-count")!.textContent, document.getElementById("participants")!.dataset.n];
  screen.render();
  const before = counted();
  const sharing = share();
  screen.render();
  expect(counted()).toEqual(before);
  expect(announced()).toBe("Claude Démo partage son écran.");
  sharing.stop();
  screen.render();
  expect(announced()).toBe("Claude Démo ne partage plus son écran.");
});

it("deux partages en même temps : deux vignettes d'écran", () => {
  const { screen, share, second, arrive } = call();
  arrive();
  share();
  share(second, "autre-ecran");
  screen.render();
  expect(tiles().slice(0, 2)).toEqual([
    ["Écran de Claude Démo", ["ecran", "ecran-son"]],
    ["Écran de Claude Démo", ["autre-ecran", "autre-ecran-son"]],
  ]);
});

it("en clair, sans clé ou clé écartée, l'écran n'est ni montré ni joué, et la personne dit pourquoi", () => {
  const { screen, share, key, tracks } = call();
  const sharing = share();
  const said = () => [...document.querySelectorAll(".message")].map((one) => one.textContent).join("");
  const screenPlayed = () => tracks.filter((one) => one.sid.startsWith("ecran")).flatMap((one) => one.attached).length;
  screen.render();
  expect(screenPlayed()).toBe(2);
  const hidden = (why: string) => {
    screen.render();
    expect([tiles().some(([name]) => name.startsWith("Écran")), screenPlayed()]).toEqual([false, 0]);
    expect(said()).toContain(why);
    // Caché, le partage continue : rien ne dit qu'il s'arrête.
    expect(document.getElementById("announce")!.textContent).not.toContain("ne partage plus");
  };
  sharing.publications[0].isEncrypted = false;
  hidden("les envoie sans chiffrement");
  sharing.publications[0].isEncrypted = true;
  key.known = false;
  hidden("En attente de sa clé");
  key.why = "non_verifie";
  hidden("n’est pas vérifié");
  key.why = "ecartee";
  hidden("a été écartée");
});
