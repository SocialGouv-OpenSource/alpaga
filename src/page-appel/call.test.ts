import { RoomEvent, type Room } from "livekit-client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Call, RETRY_MS, type CallDeps } from "./call";

/** Ce que l'appel attend d'une salle LiveKit. */
function video() {
  const listeners = new Map<string, () => void>();
  const room = {
    localParticipant: {
      setMicrophoneEnabled: vi.fn(() => Promise.resolve()),
      setCameraEnabled: vi.fn(() => Promise.resolve()),
    },
    on(event: string, listener: () => void) {
      listeners.set(event, listener);
      return room;
    },
    disconnect: vi.fn(() => Promise.resolve()),
    emit: (event: string) => listeners.get(event)?.(),
  };
  return room;
}

function fake() {
  const state = { key: true, inside: true, others: 1 };
  const rooms: ReturnType<typeof video>[] = [];
  const deps = {
    presence: {
      enter: vi.fn(),
      leave: vi.fn(() => Promise.resolve()),
      inside: () => state.inside,
      others: () => state.others,
    },
    keys: { knows: () => state.key, forget: vi.fn() },
    connect: vi.fn(() => {
      const room = video();
      rooms.push(room);
      return Promise.resolve(room as unknown as Room);
    }),
    identity: "@moi:exemple.fr:ICI",
    resendKeys: vi.fn(),
    tell: vi.fn(),
    changed: vi.fn(),
  } satisfies CallDeps;
  const call = new Call(deps);
  call.ready();
  const told = () => deps.tell.mock.calls.map(([fact]) => fact);
  return { state, rooms, deps, call, told };
}

async function joined() {
  const all = fake();
  await all.call.join();
  return all;
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it("rien n'est publié avant notre clé et notre présence", async () => {
  const { state, rooms, call, told } = fake();
  state.key = state.inside = false;
  const joining = call.join();
  await vi.advanceTimersByTimeAsync(2_000);
  expect(call.phase.name).toBe("joining");
  expect(rooms[0].localParticipant.setMicrophoneEnabled).not.toHaveBeenCalled();
  state.inside = true;
  await vi.advanceTimersByTimeAsync(400);
  expect(rooms[0].localParticipant.setMicrophoneEnabled).not.toHaveBeenCalled();
  state.key = true;
  await vi.advanceTimersByTimeAsync(400);
  await joining;
  expect(call.phase.name).toBe("inside");
  expect(rooms[0].localParticipant.setMicrophoneEnabled).toHaveBeenCalledWith(true);
  expect(rooms[0].localParticipant.setCameraEnabled).toHaveBeenCalledWith(true);
  expect(told()).toEqual(["entre", "micro"]);
});

it("une entrée refusée s'arrête, sans rien publier ni réessayer", async () => {
  const { state, rooms, deps, call, told } = fake();
  state.inside = false;
  const joining = call.join();
  await vi.advanceTimersByTimeAsync(400);
  await call.end({ name: "refused", why: "Alpaga refuse." });
  await vi.advanceTimersByTimeAsync(60_000);
  await joining;
  expect(call.phase).toEqual({ name: "refused", why: "Alpaga refuse." });
  expect(deps.presence.enter).toHaveBeenCalledTimes(1);
  expect(deps.connect).toHaveBeenCalledTimes(1);
  expect(rooms[0].localParticipant.setMicrophoneEnabled).not.toHaveBeenCalled();
  expect(rooms[0].disconnect).toHaveBeenCalled();
  expect(told()).toEqual(["quitte"]);
});

it("une entrée sans réponse finit par être abandonnée", async () => {
  const { state, deps, call } = fake();
  state.inside = false;
  const joining = call.join();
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
  expect(rooms[1].localParticipant.setMicrophoneEnabled).not.toHaveBeenCalled();
  expect(rooms[1].localParticipant.setCameraEnabled).toHaveBeenCalledWith(true);
  expect(call.phase.name).toBe("inside");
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
