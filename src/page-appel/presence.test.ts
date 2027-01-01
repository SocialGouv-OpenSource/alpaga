import { MatrixRTCSessionEvent, type MatrixRTCSession } from "matrix-js-sdk/lib/matrixrtc/index";
import { WidgetApiResponseError } from "matrix-widget-api";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { OVER } from "./network";
import { Presence } from "./presence";

const settings = { widgetId: "w", room: "!salon:exemple.fr", user: "@moi:exemple.fr", device: "ICI" };
const us = { userId: settings.user, deviceId: settings.device };
const them = { userId: "@autre:exemple.fr", deviceId: "AILLEURS" };

function fake() {
  const stopped: ((error: unknown) => void)[] = [];
  const changed: (() => void)[] = [];
  const session = {
    memberships: [them] as (typeof them)[],
    probablyLeft: false,
    joined: false,
    isJoined: () => session.joined,
    on: (event: string, listener: (error: unknown) => void) => {
      if (event === MatrixRTCSessionEvent.MembershipManagerError) stopped.push(listener);
      if (event === MatrixRTCSessionEvent.MembershipsChanged) changed.push(() => listener(undefined));
    },
    leave: vi.fn(() => Promise.resolve(((session.joined = false), true))),
  };
  const events = { refused: vi.fn(), nobody: vi.fn(), gaveUp: vi.fn() };
  const write = vi.fn(() => void (session.joined = true));
  const presence = new Presence(session as unknown as MatrixRTCSession, settings, write, events);
  const show = (...memberships: (typeof them)[]) => {
    session.memberships = memberships;
    changed.forEach((listener) => listener());
  };
  return { session, events, write, presence, show, stop: (error: unknown) => stopped.forEach((listener) => listener(error)) };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it("on n'est dedans que si le salon nous montre", () => {
  const { session, presence } = fake();
  presence.enter();
  expect(presence.inside()).toBe(false);
  session.memberships = [them, us];
  expect(presence.inside()).toBe(true);
  expect(presence.others()).toBe(1);
  session.probablyLeft = true;
  expect(presence.inside()).toBe(false);
});

it("un refus du moteur arrête tout : aucune autre entrée n'est écrite", () => {
  const { presence, stop, write, events } = fake();
  presence.enter();
  const message = "Alpaga ne sait pas lire cet envoi.";
  stop(new WidgetApiResponseError(message, {}));
  vi.runAllTimers();
  expect(events.refused).toHaveBeenCalledWith(message);
  expect(write).toHaveBeenCalledTimes(1);
});

it("un appel terminé n'est pas un refus : il est dit fini, et aucune autre entrée n'est écrite", () => {
  const { presence, stop, write, events } = fake();
  presence.enter();
  stop(new WidgetApiResponseError(OVER, {}));
  vi.runAllTimers();
  expect(events.nobody).toHaveBeenCalled();
  expect(events.refused).not.toHaveBeenCalled();
  expect(write).toHaveBeenCalledTimes(1);
});

it("des présences que le moteur n'a pas pu lire font rentrer à nouveau, sans refus", () => {
  const { presence, stop, write, events } = fake();
  presence.enter();
  stop(new WidgetApiResponseError("L’appel n’a pas pu être vérifié auprès du serveur Matrix.", {}));
  vi.runAllTimers();
  expect(events.refused).not.toHaveBeenCalled();
  expect(write).toHaveBeenCalledTimes(2);
});

it("un autre arrêt fait rentrer s'il reste quelqu'un, cinq fois par minute au plus", () => {
  const { presence, stop, write, events } = fake();
  presence.enter();
  for (let time = 1; time <= 5; time++) {
    stop(new Error("arrêt"));
    vi.runAllTimers();
    expect(write).toHaveBeenCalledTimes(1 + time);
  }
  stop(new Error("arrêt"));
  vi.runAllTimers();
  expect(write).toHaveBeenCalledTimes(6);
  expect(events.gaveUp).toHaveBeenCalled();
});

it("personne ne reste : on ne rentre pas", () => {
  const { session, presence, stop, write, events } = fake();
  presence.enter();
  session.memberships = [];
  stop(new Error("arrêt"));
  vi.runAllTimers();
  expect(events.nobody).toHaveBeenCalled();
  expect(write).toHaveBeenCalledTimes(1);
});

it("après être parti, un arrêt ne fait plus rien", async () => {
  const { presence, stop, write, events } = fake();
  presence.enter();
  await presence.leave(10);
  stop(new Error("arrêt"));
  vi.runAllTimers();
  expect(write).toHaveBeenCalledTimes(1);
  expect(events.gaveUp).not.toHaveBeenCalled();
});

it("retirés du salon sans personne : on part avant que la bibliothèque nous y remette", () => {
  const { session, presence, show, events } = fake();
  presence.enter();
  // Pas encore montrés : le salon n'a rien à nous retirer.
  show();
  expect(events.nobody).not.toHaveBeenCalled();
  show(them, us);
  show(them);
  expect(events.nobody).not.toHaveBeenCalled();
  show(them, us);
  show();
  expect(session.leave).toHaveBeenCalled();
  expect(events.nobody).toHaveBeenCalledTimes(1);
});

it("parti, on sait quand le salon a fini, même si on ne l'a pas attendu", async () => {
  const { session, presence } = fake();
  presence.enter();
  let gone = () => {};
  session.leave.mockImplementationOnce(() => {
    session.joined = false;
    return new Promise<boolean>((resolve) => (gone = () => resolve(true)));
  });
  let departed = false;
  const left = presence.leave(1_500);
  await vi.advanceTimersByTimeAsync(1_500);
  // Rendue au bout du délai : le départ, lui, court encore.
  await left;
  // Un second départ, déjà hors de la session, ne fait pas oublier le premier.
  const second = presence.leave(10);
  await vi.advanceTimersByTimeAsync(10);
  await second;
  void presence.departed().then(() => (departed = true));
  await vi.advanceTimersByTimeAsync(0);
  expect(departed).toBe(false);
  gone();
  await vi.advanceTimersByTimeAsync(0);
  expect(departed).toBe(true);
});
