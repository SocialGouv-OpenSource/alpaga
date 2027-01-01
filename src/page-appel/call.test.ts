import { RoomEvent, type Room } from "livekit-client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Call, RECONNECT_MS, RETRY_MS, type CallDeps } from "./call";
import { EncryptionFailed } from "./encryption";

type Kind = "audio" | "video";

/** Retient une étape, le temps d'un essai : la demande de macOS, ou la publication. */
function gate() {
  let open = () => {};
  let waiting: Promise<void> | undefined;
  return {
    hold: () => (waiting = new Promise<void>((resolve) => (open = resolve))),
    release: () => ((waiting = undefined), open()),
    pass: () => waiting ?? Promise.resolve(),
  };
}

/** Ce que l'appel attend d'une salle LiveKit, avec les gestes de `livekit-client` 2.26.3 : une
 *  piste créée tient l'appareil, et n'est rendue qu'une fois publiée. Pour une publication sur une
 *  salle fermée, les essais supposent le pire : elle n'aboutit jamais. Le banc, avec `--livekit`,
 *  joue les mêmes départs contre la vraie bibliothèque. */
function video() {
  const listeners = new Map<string, () => void>();
  const devices = gate();
  const publishing = gate();
  /** Les appareils demandés, dans l'ordre. */
  const opened: Kind[] = [];
  const tracks: ReturnType<typeof track>[] = [];
  const published = new Map<string, ReturnType<typeof track>>();
  const refused = new Set<Kind>();
  const pending = new Map<Kind, Promise<void>>();
  let connected = true;
  /** Ce que la bibliothèque annonce de nos publications. */
  const announced = { encrypted: true };

  function track(kind: Kind) {
    let stops = 0;
    const made = {
      kind,
      /** L'appareil est tenu : le voyant est allumé. */
      live: true,
      isMuted: false,
      stop() {
        stops++;
        made.live = false;
      },
      async mute() {
        made.isMuted = true;
        if (kind === "video") made.live = false;
      },
      async unmute() {
        if (!made.isMuted) return;
        if (kind === "video") {
          const before = stops;
          await devices.pass();
          if (stops === before) made.live = true;
        }
        made.isMuted = false;
      },
    };
    return made;
  }

  async function open(kind: Kind) {
    opened.push(kind);
    await devices.pass();
    if (refused.has(kind)) throw Object.assign(new Error("refus"), { name: "NotAllowedError" });
    const made = track(kind);
    tracks.push(made);
    return made;
  }

  async function publish(made: ReturnType<typeof track>) {
    await publishing.pass();
    if (!connected) return new Promise<void>(() => {});
    published.set(made.kind === "audio" ? "microphone" : "camera", made);
  }

  /** `setTrackEnabled` de la bibliothèque : la piste n'est rendue qu'une fois publiée. */
  async function enable(kind: Kind, on: boolean): Promise<void> {
    const existing = published.get(kind === "audio" ? "microphone" : "camera");
    if (existing) return on ? existing.unmute() : existing.mute();
    const running = pending.get(kind);
    if (running) return running.then(() => (on ? undefined : enable(kind, false)));
    if (!on) return;
    const job = open(kind)
      .then(publish)
      .finally(() => pending.delete(kind));
    pending.set(kind, job);
    return job;
  }

  const room = {
    localParticipant: {
      setMicrophoneEnabled: (on: boolean) => enable("audio", on),
      setCameraEnabled: (on: boolean) => enable("video", on),
      createTracks: async (options: { audio?: boolean }) => [await open(options.audio ? "audio" : "video")],
      publishTrack: publish,
      getTrackPublication: (source: string) => {
        const made = published.get(source);
        return made && { track: made, isMuted: made.isMuted, isEncrypted: announced.encrypted };
      },
    },
    on(event: string, listener: () => void) {
      listeners.set(event, listener);
      return room;
    },
    disconnect: vi.fn(async () => {
      connected = false;
      for (const made of published.values()) made.stop();
      published.clear();
    }),
    emit(event: string) {
      // La bibliothèque arrête les pistes publiées avant de dire la coupure.
      if (event === RoomEvent.Disconnected) void room.disconnect();
      listeners.get(event)?.();
    },
    devices,
    publishing,
    announced,
    opened,
    refused,
    published,
    live: () => tracks.filter((made) => made.live).map((made) => made.kind),
  };
  return room;
}

function fake() {
  const state = { key: true, inside: true, others: 1 };
  const rooms: ReturnType<typeof video>[] = [];
  let prepare: (room: ReturnType<typeof video>) => void = () => {};
  const next = (what: typeof prepare) => (prepare = what);
  const deps = {
    presence: {
      enter: vi.fn(),
      leave: vi.fn(() => Promise.resolve()),
      departed: vi.fn(() => Promise.resolve()),
      inside: () => state.inside,
      others: () => state.others,
    },
    keys: { knows: () => state.key, renew: vi.fn() },
    connect: vi.fn((_broken: () => void) => {
      const room = video();
      prepare(room);
      rooms.push(room);
      return Promise.resolve(room as unknown as Room);
    }),
    identity: "@moi:exemple.fr:ICI",
    resendKeys: vi.fn(() => Promise.resolve()),
    stopKeys: vi.fn(),
    tell: vi.fn(),
    changed: vi.fn(),
  } satisfies CallDeps;
  const call = new Call(deps);
  call.ready();
  const told = () => deps.tell.mock.calls.map(([fact]) => fact);
  return { state, rooms, deps, call, told, next };
}

/** Les deux appareils à l'entrée : ce que la plupart de ces essais suivent. */
const BOTH = { microphone: true, camera: true };

async function joined() {
  const all = fake();
  await all.call.join(BOTH);
  return all;
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it("rien n'est publié avant notre clé et notre présence", async () => {
  const { state, rooms, call, told } = fake();
  state.key = state.inside = false;
  const joining = call.join(BOTH);
  await vi.advanceTimersByTimeAsync(2_000);
  expect(call.phase.name).toBe("joining");
  expect(rooms[0].opened).toEqual([]);
  state.inside = true;
  await vi.advanceTimersByTimeAsync(400);
  expect(rooms[0].opened).toEqual([]);
  state.key = true;
  await vi.advanceTimersByTimeAsync(400);
  await joining;
  expect(call.phase.name).toBe("inside");
  expect([...rooms[0].published.keys()]).toEqual(["microphone", "camera"]);
  expect(told()).toEqual(["entre", "micro"]);
});

it("l'entrée dit la durée de chaque étape : salle vidéo, présence, notre clé", async () => {
  const { state, deps, call } = fake();
  state.key = state.inside = false;
  deps.presence.departed.mockReturnValueOnce(new Promise((resolve) => setTimeout(resolve, 1_000)));
  const joining = call.join(BOTH);
  await vi.advanceTimersByTimeAsync(1_400);
  state.inside = true;
  await vi.advanceTimersByTimeAsync(600);
  state.key = true;
  await vi.advanceTimersByTimeAsync(400);
  await joining;
  // Relues toutes les 200 ms : la présence et la clé se voient à la relecture qui suit.
  expect(deps.tell).toHaveBeenCalledWith("entre", { salle_ms: 1_000, presence_ms: 600, cle_ms: 1_200 });
});

it("une entrée refusée s'arrête, sans rien publier ni réessayer", async () => {
  const { state, rooms, deps, call, told } = fake();
  state.inside = false;
  const joining = call.join(BOTH);
  await vi.advanceTimersByTimeAsync(400);
  await call.end({ name: "refused", why: "Alpaga refuse." });
  await vi.advanceTimersByTimeAsync(60_000);
  await joining;
  expect(call.phase).toEqual({ name: "refused", why: "Alpaga refuse." });
  expect(deps.presence.enter).toHaveBeenCalledTimes(1);
  expect(deps.connect).toHaveBeenCalledTimes(1);
  expect(rooms[0].opened).toEqual([]);
  expect(rooms[0].disconnect).toHaveBeenCalled();
  expect(told()).toEqual(["quitte"]);
});

it("une entrée sans réponse finit par être abandonnée", async () => {
  const { state, deps, call } = fake();
  state.inside = false;
  const joining = call.join(BOTH);
  await vi.advanceTimersByTimeAsync(30_000);
  await joining;
  expect(call.phase.name).toBe("lost");
  expect(deps.presence.leave).toHaveBeenCalled();
});

it("sortis du salon puis revenus : « Reconnexion… » puis dans l'appel", async () => {
  const { state, call } = await joined();
  state.inside = false;
  call.check();
  expect(call.phase.name).toBe("reconnecting");
  state.inside = true;
  call.check();
  expect(call.phase.name).toBe("inside");
});

it("au retour d'une coupure, s'il ne reste personne, l'appel est fini", async () => {
  const { state, rooms, call, told } = await joined();
  state.inside = false;
  state.others = 0;
  call.check();
  await vi.advanceTimersByTimeAsync(0);
  expect(call.phase.name).toBe("over");
  expect(rooms[0].disconnect).toHaveBeenCalled();
  expect(told()).toContain("quitte");
});

it("seuls dans un appel où l'on est, on y reste", async () => {
  const { state, call } = await joined();
  state.others = 0;
  call.check();
  expect(call.phase.name).toBe("inside");
});

it("le serveur vidéo perdu : on y retourne, clés redonnées, micro resté coupé", async () => {
  const { rooms, deps, call } = await joined();
  await call.toggle("microphone");
  rooms[0].emit(RoomEvent.Disconnected);
  await vi.advanceTimersByTimeAsync(100);
  expect(rooms).toHaveLength(2);
  expect(deps.resendKeys).toHaveBeenCalled();
  expect(rooms[1].opened).toEqual(["video"]);
  expect(call.phase.name).toBe("inside");
});

it("rien n'est publié dans la salle retrouvée avant que les clés y soient", async () => {
  const { rooms, deps } = await joined();
  let placed = () => {};
  deps.resendKeys.mockImplementation(() => new Promise<void>((resolve) => (placed = resolve)));
  rooms[0].emit(RoomEvent.Disconnected);
  await vi.advanceTimersByTimeAsync(100);
  expect(rooms[1].opened).toEqual([]);
  placed();
  await vi.advanceTimersByTimeAsync(100);
  expect(rooms[1].opened).toEqual(["audio", "video"]);
});

it("rejoindre attend la fin du départ en cours : rien de lui ne suit la nouvelle entrée", async () => {
  const { deps, call, told } = await joined();
  let gone = () => {};
  const departure = new Promise<void>((resolve) => (gone = resolve));
  // Le salon tarde à nous laisser partir.
  deps.presence.leave.mockImplementation(() => departure);
  deps.presence.departed.mockImplementation(() => departure);
  const left = call.end();
  const again = call.join(BOTH);
  await vi.advanceTimersByTimeAsync(2_000);
  expect(call.phase.name).toBe("joining");
  expect(deps.presence.enter).toHaveBeenCalledTimes(1);
  expect(deps.connect).toHaveBeenCalledTimes(1);
  gone();
  await vi.advanceTimersByTimeAsync(400);
  await Promise.all([left, again]);
  expect(told()).toEqual(["entre", "micro", "quitte", "entre", "micro"]);
});

it("un départ qui n'aboutit jamais n'est pas doublé par une entrée : elle le dit", async () => {
  const { deps, call } = await joined();
  await call.end();
  deps.presence.departed.mockImplementation(() => new Promise<void>(() => {}));
  const again = call.join(BOTH);
  await vi.advanceTimersByTimeAsync(30_000);
  await again;
  expect(call.phase.name).toBe("lost");
  expect(deps.presence.enter).toHaveBeenCalledTimes(1);
});

it("un micro coupé qui se rouvre tout seul est recoupé, et la page le dit", async () => {
  const { rooms, call } = await joined();
  await call.toggle("microphone");
  const microphone = rooms[0].published.get("microphone")!;
  // Le serveur vidéo peut demander à la bibliothèque de rouvrir une piste.
  await microphone.unmute();
  rooms[0].emit(RoomEvent.TrackUnmuted);
  await vi.advanceTimersByTimeAsync(0);
  expect(microphone.isMuted).toBe(true);
  expect(call.sending.microphone).toBe(false);
  expect(call.problem).toBe("Le micro s’est rouvert sans que vous le demandiez : il est recoupé.");
});

it("une caméra coupée par un autre n'est plus affichée comme envoyée", async () => {
  const { rooms, deps, call } = await joined();
  await rooms[0].published.get("camera")!.mute();
  call.check();
  await vi.advanceTimersByTimeAsync(0);
  expect(call.sending).toEqual({ microphone: true, camera: false });
  expect(call.problem).toBe("La caméra a été coupée sans que vous le demandiez.");
  await rooms[0].published.get("microphone")!.mute();
  call.check();
  expect(deps.tell).toHaveBeenLastCalledWith("micro", { ouvert: false });
});

it("le serveur vidéo injoignable : des essais espacés, puis on le dit", async () => {
  const { rooms, deps, call } = await joined();
  deps.connect.mockImplementation(() => Promise.reject(new Error("injoignable")));
  rooms[0].emit(RoomEvent.Disconnected);
  await vi.advanceTimersByTimeAsync(RETRY_MS.reduce((sum, wait) => sum + wait) + 100);
  expect(deps.connect).toHaveBeenCalledTimes(1 + RETRY_MS.length);
  expect(call.phase.name).toBe("lost");
});

it("parti pendant qu'il revient, il ne revient pas", async () => {
  const { rooms, deps, call } = await joined();
  deps.connect.mockImplementation(() => Promise.reject(new Error("injoignable")));
  rooms[0].emit(RoomEvent.Disconnected);
  await vi.advanceTimersByTimeAsync(2_000);
  const tries = deps.connect.mock.calls.length;
  await call.end();
  await vi.advanceTimersByTimeAsync(200_000);
  expect(deps.connect).toHaveBeenCalledTimes(tries);
  expect(call.phase.name).toBe("left");
});

// Après un départ, rien ne s'ouvre, et ce qui s'ouvrait est arrêté tout de suite.

it("quitter pendant que le micro s'ouvre : il est arrêté, et la caméra n'est pas demandée", async () => {
  const { rooms, call, next } = fake();
  next((room) => void room.devices.hold());
  void call.join(BOTH);
  await vi.advanceTimersByTimeAsync(400);
  expect(rooms[0].opened).toEqual(["audio"]);
  await call.end();
  rooms[0].devices.release();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(rooms[0].opened).toEqual(["audio"]);
  expect(rooms[0].live()).toEqual([]);
});

it("quitter pendant la publication : l'appareil est lâché sans attendre le serveur", async () => {
  const { rooms, deps, call, next } = fake();
  next((room) => void room.publishing.hold());
  void call.join(BOTH);
  await vi.advanceTimersByTimeAsync(400);
  expect(rooms[0].live()).toEqual(["audio"]);
  deps.presence.leave.mockImplementation(() => new Promise<void>(() => {}));
  void call.end();
  expect(rooms[0].live()).toEqual([]);
});

it("quitter : micro et caméra lâchés avant même que le salon ait répondu", async () => {
  const { rooms, deps, call } = await joined();
  deps.presence.leave.mockImplementation(() => new Promise<void>(() => {}));
  void call.end();
  expect(rooms[0].live()).toEqual([]);
});

it("quitter arrête les renvois de notre clé", async () => {
  const { call, deps } = fake();
  await call.join();
  expect(deps.stopKeys).not.toHaveBeenCalled();
  await call.end();
  expect(deps.stopKeys).toHaveBeenCalled();
});

it("quitter pendant qu'un appareil rouvert à la main s'ouvre : il est arrêté", async () => {
  const { rooms, call, next } = fake();
  next((room) => room.refused.add("audio"));
  await call.join(BOTH);
  rooms[0].refused.clear();
  rooms[0].devices.hold();
  void call.toggle("microphone");
  await vi.advanceTimersByTimeAsync(0);
  await call.end();
  rooms[0].devices.release();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(rooms[0].live()).toEqual([]);
});

it("quitter pendant le retour après une coupure : rien ne reste ouvert ni ne s'ouvre", async () => {
  const { rooms, call, next } = await joined();
  next((room) => void room.devices.hold());
  rooms[0].emit(RoomEvent.Disconnected);
  await vi.advanceTimersByTimeAsync(100);
  expect(rooms[1].opened).toEqual(["audio"]);
  await call.end();
  rooms[1].devices.release();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(rooms[1].opened).toEqual(["audio"]);
  expect([...rooms[0].live(), ...rooms[1].live()]).toEqual([]);
});

it("couper le micro pendant qu'il s'ouvre : il n'est pas envoyé", async () => {
  const { rooms, deps, call, next } = fake();
  next((room) => void room.devices.hold());
  const joining = call.join(BOTH);
  await vi.advanceTimersByTimeAsync(400);
  const toggled = call.toggle("microphone");
  rooms[0].devices.release();
  await Promise.all([joining, toggled]);
  expect(call.sending.microphone).toBe(false);
  expect(rooms[0].published.get("microphone")?.isMuted ?? true).toBe(true);
  expect(rooms[0].live()).toEqual(["video"]);
  expect(deps.tell).toHaveBeenLastCalledWith("micro", { ouvert: false });
});

// « Reconnexion… » finit toujours, que ce soit le salon ou le serveur vidéo qui ne revient pas.

it("le salon ne nous remontre jamais : perdue au bout du plafond", async () => {
  const { state, rooms, call, told } = await joined();
  state.inside = false;
  call.check();
  await vi.advanceTimersByTimeAsync(RECONNECT_MS - 1_000);
  expect(call.phase.name).toBe("reconnecting");
  await vi.advanceTimersByTimeAsync(1_000);
  expect(call.phase.name).toBe("lost");
  expect(rooms[0].disconnect).toHaveBeenCalled();
  expect(told()).toContain("quitte");
});

it("la bibliothèque reste en reconnexion : perdue au bout du plafond", async () => {
  const { rooms, call } = await joined();
  rooms[0].emit(RoomEvent.Reconnecting);
  await vi.advanceTimersByTimeAsync(RECONNECT_MS);
  expect(call.phase.name).toBe("lost");
});

it("une connexion qui ne répond ni oui ni non ne retient pas la page", async () => {
  const { rooms, deps, call } = await joined();
  let late = (_: Room) => {};
  deps.connect.mockImplementation(() => new Promise<Room>((resolve) => (late = resolve)));
  rooms[0].emit(RoomEvent.Disconnected);
  await vi.advanceTimersByTimeAsync(RECONNECT_MS);
  expect(call.phase.name).toBe("lost");
  // Arrivée trop tard, la salle est refermée sans rien ouvrir.
  const room = video();
  late(room as unknown as Room);
  await vi.advanceTimersByTimeAsync(0);
  expect(room.disconnect).toHaveBeenCalled();
  expect(room.opened).toEqual([]);
});

it("revenus à temps, la coupure suivante a de nouveau tout son délai", async () => {
  const { rooms, call } = await joined();
  rooms[0].emit(RoomEvent.Reconnecting);
  await vi.advanceTimersByTimeAsync(RECONNECT_MS - 1_000);
  rooms[0].emit(RoomEvent.Reconnected);
  rooms[0].emit(RoomEvent.Reconnecting);
  await vi.advanceTimersByTimeAsync(RECONNECT_MS - 1_000);
  expect(call.phase.name).toBe("reconnecting");
});

const NO_ENCRYPTION = { name: "lost", why: "Le chiffrement de l’appel ne fonctionne pas : l’appel est arrêté." };

it("le chiffrement ne démarre pas : rien n'est publié ni réessayé, et la page le dit", async () => {
  const { rooms, deps, call, told } = fake();
  deps.connect.mockImplementation(() => Promise.reject(new EncryptionFailed()));
  await call.join(BOTH);
  expect(call.phase).toEqual(NO_ENCRYPTION);
  expect(deps.presence.enter).not.toHaveBeenCalled();
  expect(deps.connect).toHaveBeenCalledTimes(1);
  expect(rooms).toEqual([]);
  expect(told()).toEqual(["quitte"]);
});

it("le fil de chiffrement tombe pendant l'appel : micro et caméra coupés aussitôt, puis l'appel finit", async () => {
  const { rooms, deps, call } = await joined();
  expect(rooms[0].live()).toEqual(["audio", "video"]);
  deps.connect.mock.calls[0][0]();
  // Avant même que le salon ait répondu.
  expect(rooms[0].live()).toEqual([]);
  expect(call.phase).toEqual(NO_ENCRYPTION);
  await vi.advanceTimersByTimeAsync(100);
  expect(rooms[0].disconnect).toHaveBeenCalled();
  expect(deps.presence.leave).toHaveBeenCalled();
});

it("au retour d'une coupure, un chiffrement qui ne démarre pas arrête l'appel sans réessayer", async () => {
  const { rooms, deps, call } = await joined();
  deps.connect.mockImplementation(() => Promise.reject(new EncryptionFailed()));
  rooms[0].emit(RoomEvent.Disconnected);
  await vi.advanceTimersByTimeAsync(RETRY_MS.reduce((sum, wait) => sum + wait) + 100);
  expect(deps.connect).toHaveBeenCalledTimes(2);
  expect(call.phase).toEqual(NO_ENCRYPTION);
});

it("la panne d'un fil d'avant ne finit pas l'appel suivant", async () => {
  const { deps, call } = await joined();
  await call.end();
  await call.join(BOTH);
  deps.connect.mock.calls[0][0]();
  expect(call.phase.name).toBe("inside");
});

it("notre piste annoncée en clair : tout est coupé et l'appel finit", async () => {
  const { rooms, deps, call, next } = fake();
  next((room) => void (room.announced.encrypted = false));
  await call.join(BOTH);
  await vi.advanceTimersByTimeAsync(100);
  expect(call.phase).toEqual(NO_ENCRYPTION);
  expect(rooms[0].opened).toEqual(["audio"]);
  expect(rooms[0].live()).toEqual([]);
  expect(rooms[0].disconnect).toHaveBeenCalled();
  expect(deps.connect).toHaveBeenCalledTimes(1);
});

it("une publication refaite en clair pendant l'appel l'arrête aussi", async () => {
  const { rooms, call } = await joined();
  rooms[0].announced.encrypted = false;
  call.check();
  expect(rooms[0].live()).toEqual([]);
  expect(call.phase).toEqual(NO_ENCRYPTION);
});

it("un chiffrement qui change chez un autre est montré aussitôt, sans attendre la relecture", async () => {
  const { rooms, deps } = await joined();
  deps.changed.mockClear();
  rooms[0].emit(RoomEvent.ParticipantEncryptionStatusChanged);
  expect(deps.changed).toHaveBeenCalled();
});

it("à l'entrée, le micro s'ouvre et la caméra reste éteinte", async () => {
  const { rooms, call } = fake();
  await call.join();
  expect(rooms[0].opened).toEqual(["audio"]);
  expect(call.sending).toEqual({ microphone: true, camera: false });
});

it("les deux cases décochées : on entre sans rien ouvrir", async () => {
  const { rooms, call } = fake();
  await call.join({ microphone: false, camera: false });
  expect([call.phase.name, rooms[0].opened]).toEqual(["inside", []]);
});

it("le micro refusé par le système : on entre quand même pour écouter, et la page dit quoi faire", async () => {
  const { rooms, deps, call, next } = fake();
  next((room) => room.refused.add("audio"));
  await call.join();
  expect(call.phase.name).toBe("inside");
  expect(call.sending.microphone).toBe(false);
  expect(call.problem).toContain("Alpaga n’a pas accès au micro\u00a0: on ne vous entend pas.");
  expect(deps.tell).toHaveBeenLastCalledWith("micro", { ouvert: false });
  // Le système l'accorde ensuite : « Ouvrir le micro » suffit.
  rooms[0].refused.clear();
  await call.toggle("microphone");
  expect([call.sending.microphone, call.problem]).toEqual([true, ""]);
});
