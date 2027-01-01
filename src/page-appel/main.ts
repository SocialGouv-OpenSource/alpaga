// La page d'appel d'Alpaga (#1161) : rejoindre un appel en cours, voir et entendre, couper le micro
// ou la caméra, quitter. Ce fichier ne fait que relier les autres.

import "./silence";
import "./compat";
import { Call } from "./call";
import { CallKeys } from "./keys";
import { openMatrix, writePresence } from "./matrix";
import { joinRoom, fetchSeat } from "./media";
import { Presence } from "./presence";
import { Screen } from "./screen";
import { readSettings } from "./settings";

/** Ce que l'app demande à la page, et ce que la page dit à l'app (`appel/page.rs`). */
const HANGUP = "fr.gouv.social.alpaga.raccroche";
const FACT = "fr.gouv.social.alpaga.";
const DISCARDED = "fr.gouv.social.alpaga.cle_ecartee";

async function start(): Promise<void> {
  const settings = readSettings(location.hash);
  const { service } = (await (await fetch("./config.json")).json()) as { service: string };
  const { client, room, session, widget, stopKeys } = await openMatrix(settings);
  const identity = `${settings.user}:${settings.device}`;
  const keys = new CallKeys(identity);
  keys.follow(session);

  let screen: Screen | undefined;
  const render = () => screen?.render();
  const write = () => {
    const own = writePresence(session, settings, service);
    if (own) keys.entering(own);
  };
  const presence = new Presence(session, settings, write, {
    refused: (why) => void call.end({ name: "refused", why }),
    nobody: () => void call.end({ name: "over" }),
    gaveUp: () => void call.end({ name: "lost", why: "La présence dans l’appel n’a pas pu être tenue." }),
  });
  const call: Call = new Call({
    presence,
    keys,
    identity,
    connect: async (broken) => {
      const seat = await fetchSeat(client, service, settings);
      const video = await joinRoom(keys.ring, seat, broken);
      if (video.localParticipant.identity !== identity) {
        // Nos clés seraient rangées sous un autre nom : personne ne nous déchiffrerait.
        await video.disconnect(true);
        throw new Error("le serveur vidéo nous donne une autre identité que celle de notre présence");
      }
      return video;
    },
    stopKeys,
    resendKeys: () => {
      session.reemitEncryptionKeys();
      return keys.settled();
    },
    tell: (fact, data = {}) => void widget.transport.send(`${FACT}${fact}` as never, data).catch(() => undefined),
    changed: render,
  });
  screen = new Screen(document, call, {
    participants: () => session.memberships,
    nameOf: (user) => room.getMember(user)?.name,
    settings,
    service,
    knows: (other) => keys.knows(other),
    discarded: (user, device) => keys.discarded(user, device),
    // Le nom posé sur le salon, et non celui que la bibliothèque compose en anglais sans lui.
    room: () => room.currentState.getStateEvents("m.room.name", "")?.getContent<{ name?: string }>().name,
  });
  // Le moteur dit quelle clé il n'a pas laissée passer, pour que la vignette le dise.
  widget.on(`action:${DISCARDED}`, (request: CustomEvent<{ data?: { user?: unknown; device?: unknown; motif?: unknown } }>) => {
    request.preventDefault();
    const { user, device, motif } = request.detail.data ?? {};
    if (typeof user === "string" && typeof device === "string") keys.discard(user, device, motif);
    void widget.transport.reply(request.detail as never, {});
    render();
  });
  // L'app demande de raccrocher : elle ferme l'onglet quand on lui a répondu.
  widget.on(`action:${HANGUP}`, (request: CustomEvent) => {
    request.preventDefault();
    void call.end().then(() => widget.transport.reply(request.detail, {}));
  });
  call.ready();
  setInterval(() => {
    call.check();
    render();
  }, 500);
}

start().catch(() => {
  document.getElementById("status")!.textContent = "La page d’appel n’a pas démarré. Fermez l’onglet et rejoignez à nouveau.";
});
