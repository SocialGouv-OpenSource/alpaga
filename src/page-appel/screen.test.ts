// @vitest-environment jsdom
// Ce que la page montre et joue : rien de ce qui arrive en clair.

import { Track } from "livekit-client";
import { beforeEach, expect, it } from "vitest";
import page from "./index.html?raw";
import type { Call } from "./call";
import { Screen } from "./screen";

const OTHER = "@autre:exemple.fr:LA";

/** Une piste distante, avec les éléments qui la jouent, comme `livekit-client` les tient. */
function track(sid: string, kind: "audio" | "video") {
  const made = {
    sid,
    source: kind === "audio" ? Track.Source.Microphone : Track.Source.Camera,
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
  const local = { identity: "@moi:exemple.fr:ICI", isLocal: true, trackPublications: new Map() };
  const state = {
    phase: { name: "inside" },
    sending: { microphone: true, camera: true },
    problem: "",
    room: { localParticipant: local, canPlaybackAudio: true, getParticipantByIdentity: (id: string) => (id === OTHER ? other : undefined) },
  };
  let members = [{ userId: "@autre:exemple.fr", deviceId: "LA", backendIdentities: [OTHER], getTransport: () => undefined }];
  const screen = new Screen(document, state as unknown as Call, {
    participants: () => members as never,
    nameOf: () => "Claude Démo",
    settings: { widgetId: "w", room: "!salon:exemple.fr", user: "@moi:exemple.fr", device: "ICI" },
    service: "https://appel.exemple.fr",
    knows: () => true,
  });
  const shown = () => document.querySelectorAll("#participants video, #participants audio").length;
  const playing = () => tracks.flatMap((made) => made.attached).length;
  return { screen, state, tracks, publications, shown, playing, gone: () => (members = []) };
}

beforeEach(() => {
  document.body.innerHTML = /<body>([\s\S]*)<\/body>/.exec(page)![1].replace(/<script[\s\S]*?<\/script>/, "");
});

it("une piste en clair n'est ni montrée ni jouée, et la page le dit", () => {
  const { screen, publications, shown, playing } = call();
  publications[0].isEncrypted = false;
  screen.render();
  expect([shown(), playing()]).toEqual([0, 0]);
  expect(document.getElementById("participants")!.textContent).toContain("Son et image non chiffrés\u00a0: masqués.");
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
