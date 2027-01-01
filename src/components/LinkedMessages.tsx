// Sous un message qui a un lien vers un autre message (#1814) : une carte avec l’auteur de celui-ci,
// son canal, sa date et le début de son texte, comme dans Mattermost. Elle se fait sur l’appareil de
// celui qui lit, et seulement pour un canal dont il est membre : ailleurs, le lien reste seul.

import { useEffect } from "react";
import { formatDay, formatFullDate, formatTime } from "../lib/format";
import type { MessageTarget } from "../lib/markdown";
import { isPermalinkTo } from "../lib/permalinks";
import { goToMessage, linkedKey, loadLinked, useStore } from "../lib/store";
import type { Channel } from "../lib/types";
import { Avatar, channelName, isolated } from "./ui";

/** Au plus trois cartes par message, comme pour les liens de la Suite numérique. */
const MAX_CARDS = 3;

export function LinkedMessages({ targets }: { targets: MessageTarget[] }) {
  if (!targets.length) return null;
  return (
    <div className="linked-messages">
      {targets.slice(0, MAX_CARDS).map((target) => (
        <LinkedRoom key={`${target.id}|${target.eventId}`} target={target} />
      ))}
    </div>
  );
}

function LinkedRoom({ target }: { target: MessageTarget }) {
  const room = useStore((s) => [...s.channels, ...s.replaced].find((c) => !c.invited && isPermalinkTo(c, target)));
  return room ? <LinkedCard room={room} eventId={target.eventId} /> : null;
}

function LinkedCard({ room, eventId }: { room: Channel; eventId: string }) {
  useEffect(() => void loadLinked(room.id, eventId), [room.id, eventId]);
  const linked = useStore((s) => s.linked[linkedKey(room.id, eventId)]);
  // Supprimé sous les yeux, ou son auteur ignoré depuis : la carte n’attend pas d’être relue.
  const gone = useStore(
    (s) =>
      (!!linked && s.ignoredUsers.includes(linked.sender)) ||
      !!s.timelines[room.id]?.items.some((m) => m.eventId === eventId && m.kind === "redacted"),
  );
  if (linked === null || gone) return null;
  // La place de la carte, le temps de lire le message : la conversation ne saute pas quand elle arrive.
  if (!linked) {
    return (
      <div className="link-card linked-message" aria-hidden="true">
        <span className="linked-avatar" />
        <span className="link-card-text">
          <span className="linked-head">{"\u00a0"}</span>
          <span className="linked-text">{"\u00a0"}</span>
        </span>
      </div>
    );
  }
  return (
    <button
      type="button"
      className="link-card linked-message"
      title={`Aller au message du ${formatFullDate(linked.ts)}`}
      onClick={() => void goToMessage(room.id, eventId, linked.threadRoot)}
    >
      <Avatar id={linked.sender} name={linked.senderName} size={36} avatar={linked.senderAvatar} />
      <span className="link-card-text">
        <span className="linked-head">
          <span className="sr-only">Aller au message de </span>
          <span className="link-card-title">{isolated(linked.senderName)}</span>{" "}
          <span className="link-card-sub">
            {channelName(room)} · {formatDay(linked.ts)} à {formatTime(linked.ts)}
          </span>
          <span className="sr-only">{"\u00a0: "}</span>
        </span>
        <span className="linked-text">{isolated(linked.excerpt)}</span>
      </span>
    </button>
  );
}
