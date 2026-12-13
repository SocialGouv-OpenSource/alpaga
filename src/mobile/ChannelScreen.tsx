// Canal en pleine page : en-tête (retour, nom qui ouvre les actions), messages,
// zone de saisie (la même que sur le bureau, et la même que dans les fils).

import { Composer } from "../components/Composer";
import { BottomScroller, MessageRows } from "../components/Messages";
import { channelIntro } from "../components/ui";
import { plural } from "../lib/format";
import {
  channelTitle,
  closeChannel,
  declineInvite,
  isDirect,
  isExternal,
  joinChannel,
  loadOlder,
  openThread,
  railTeams,
  send,
  tlKey,
  useStore,
} from "../lib/store";
import type { Channel } from "../lib/types";
import { RoomIcon } from "./Home";
import { IconBack } from "./icons";
import { openSheet } from "./nav";

function subtitle(c: Channel, external: boolean | null): string {
  if (c.kind === "dm") return c.encrypted ? "Message direct · chiffré" : "Message direct";
  const parts = [plural(c.memberCount, "membre", "membres")];
  if (external) parts.push("externes autorisés");
  if (!c.encrypted) parts.push("non chiffré");
  return parts.join(" · ");
}

export function BackButton({ onClick, label = "Retour" }: { onClick: () => void; label?: string }) {
  return (
    <button type="button" className="m-back" aria-label={label} onClick={onClick}>
      <IconBack />
    </button>
  );
}

function Invite({ c }: { c: Channel }) {
  return (
    <div className="m-invite">
      <RoomIcon c={c} size={56} />
      <h2>Invitation à rejoindre {channelTitle(c)}</h2>
      <p>{c.topic || "Vous avez été invité dans cette conversation."}</p>
      <div className="m-invite-actions">
        <button type="button" className="btn btn-secondary" onClick={() => void declineInvite(c.id)}>
          Refuser
        </button>
        <button type="button" className="btn btn-primary" onClick={() => void joinChannel(c.id, [])}>
          Rejoindre
        </button>
      </div>
    </div>
  );
}

export function ChannelScreen({ c }: { c: Channel }) {
  const timeline = useStore((s) => s.timelines[tlKey(c.id, null)]);
  const external = useStore((s) => isExternal(s, c));
  const teamName = useStore((s) => railTeams(s.teams, s.channels).find((t) => c.teamIds.includes(t.id))?.name ?? "l’équipe");
  const items = timeline?.items ?? [];
  const direct = isDirect(c);

  return (
    <section className="m-layer m-channel" aria-label={channelTitle(c)} data-room={c.id} data-thread="">
      <header className="m-head">
        <BackButton onClick={closeChannel} label="Retour aux canaux" />
        <button
          type="button"
          className="m-head-room"
          aria-haspopup="menu"
          disabled={c.invited}
          onClick={() => openSheet({ kind: "channel", roomId: c.id })}
        >
          <RoomIcon c={c} size={32} />
          <span className="m-head-text">
            <span className="m-head-title ellipsis">{direct ? c.name : channelTitle(c)}</span>
            <span className="m-head-sub ellipsis">{subtitle(c, external)}</span>
          </span>
        </button>
      </header>
      {c.invited ? (
        <Invite c={c} />
      ) : (
        <>
          <BottomScroller resetKey={c.id} onNearTop={() => void loadOlder(c.id, null)}>
            {timeline?.atStart ? (
              <div className="intro">
                <div className="intro-title">{direct ? `Conversation avec ${c.name}` : `Début de ${channelTitle(c)}`}</div>
                <p>{channelIntro(c, teamName, external)}</p>
              </div>
            ) : (
              <div className="history-status">
                {timeline?.error ? `Impossible de charger ce canal : ${timeline.error}` : "Chargement de l’historique…"}
              </div>
            )}
            <MessageRows
              roomId={c.id}
              threadRoot={null}
              items={items}
              avatarSize={32}
              onOpenThread={(m) => m.eventId && void openThread(c.id, m.eventId)}
            />
          </BottomScroller>
          <Composer
            draftKey={tlKey(c.id, null)}
            focusKey={c.id}
            roomId={c.id}
            label={`Message dans ${channelTitle(c)}`}
            placeholder={direct ? `Écrire à ${c.name}` : `Écrire dans ${channelTitle(c)}`}
            onSend={(body) => void send(c.id, null, body)}
          />
        </>
      )}
    </section>
  );
}
