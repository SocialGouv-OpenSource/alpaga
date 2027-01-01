// La part Matrix de l'appel : les présences et les clés, par le pont vers le moteur d'Alpaga.
//
// La page ne parle à aucun serveur Matrix. Elle demande au pilote de widget du moteur, qui
// n'accorde que les événements d'un appel (`src-tauri/src/matrix/appel/droits.rs`).

import { createRoomWidgetClient, type MatrixClient, type Room } from "matrix-js-sdk/lib/matrix";
import type { MatrixRTCSession } from "matrix-js-sdk/lib/matrixrtc/index";
import { WidgetApi } from "matrix-widget-api";
import { insistOnKeys, nameOutages } from "./network";
import type { Settings } from "./settings";

const PRESENCE = "org.matrix.msc3401.call.member";
/** Les clés, d'un appareil à l'autre : le nom d'aujourd'hui, et celui de la version stable. */
const KEYS = ["io.element.call.encryption_keys", "m.rtc.encryption_key"];

/** Les droits demandés : ceux d'un appel, tous permis par le moteur, et rien d'autre. */
export function capabilities({ user, device }: Settings) {
  // La clé d'état dépend de la version du salon : avec ou sans « _ ».
  const key = `${user}_${device}_m.call`;
  return {
    sendState: [key, `_${key}`].map((stateKey) => ({ eventType: PRESENCE, stateKey })),
    receiveState: ["m.room.create", "m.room.name", "m.room.member", "m.room.encryption", PRESENCE].map(
      (eventType) => ({ eventType }),
    ),
    sendToDevice: KEYS,
    receiveToDevice: KEYS,
    sendDelayedEvents: true,
    updateDelayedEvents: true,
  };
}

export interface Matrix {
  client: MatrixClient;
  room: Room;
  session: MatrixRTCSession;
  widget: WidgetApi;
  /** Arrête les renvois de notre clé. */
  stopKeys(): void;
}

export async function openMatrix(settings: Settings): Promise<Matrix> {
  const widget = new WidgetApi(settings.widgetId, null);
  nameOutages(widget);
  const client = createRoomWidgetClient(
    widget,
    capabilities(settings),
    settings.room,
    // Aucun serveur : l'adresse est exigée, jamais appelée (la politique de la page la refuserait).
    { baseUrl: "https://aucun.invalid", userId: settings.user, deviceId: settings.device },
    true,
  );
  const stopKeys = insistOnKeys(client);
  await client.startClient({});
  const room = client.getRoom(settings.room);
  if (!room) throw new Error("salon absent");
  const session = client.matrixRTC.getRoomSession(room);
  await session.initialMembershipCalculated;
  return { client, room, session, widget, stopKeys };
}

/**
 * Tenir la présence. Le serveur nous retire de l'appel si personne ne repousse notre départ.
 *
 * - Toutes les 3 s, et non 5 : des serveurs ferment une connexion inactive au bout de 5 s, et la
 *   demande partait à cet instant même.
 * - Une perte est réessayée chaque seconde, deux minutes durant.
 * - 20 s avant le retrait, et non 8 : une coupure d'une dizaine de secondes ne sort plus de
 *   l'appel. En échange, une page arrêtée net y reste affichée 20 s.
 */
const HOLD = {
  delayedLeaveEventRestartMs: 3_000,
  delayedLeaveEventDelayMs: 20_000,
  networkErrorRetryMs: 1_000,
  maximumNetworkErrorRetryCount: 120,
};

/**
 * Écrit notre présence dans l'appel, et envoie notre clé aux participants. Rend cette présence,
 * que la session redira avec chacune de nos clés ; rien si une présence est déjà en cours.
 */
export function writePresence(session: MatrixRTCSession, settings: Settings, service: string): object | undefined {
  if (session.isJoined()) return undefined;
  const { user, device, room } = settings;
  const own = { userId: user, deviceId: device, memberId: `${user}:${device}` };
  // `livekit_alias` : les clients plus anciens l'attendent.
  const transport = { type: "livekit", livekit_service_url: service, livekit_alias: room };
  session.join(own, [transport], {
    manageMediaKeys: true,
    callIntent: "m.video",
    ...HOLD,
  });
  return own;
}
