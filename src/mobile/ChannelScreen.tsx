// Canal en pleine page : en-tête (retour, nom qui ouvre les actions), messages,
// zone de saisie (la même que sur le bureau, et la même que dans les fils).

import { useEffect, useRef } from "react";
import { Composer } from "../components/Composer";
import { BottomScroller, MessageRows } from "../components/Messages";
import { ReplacedBanner } from "../components/ReplacedBanner";
import { channelIntro, channelName, sentence } from "../components/ui";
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
import { RoomIcon, SyncBanner } from "./Home";
import { IconBack } from "./icons";
import { openSheet } from "./nav";
import { swipeToReply } from "./swipeReply";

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
      <h2>Invitation à rejoindre {channelName(c)}</h2>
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

export function ChannelScreen({ c, covered }: { c: Channel; covered: boolean }) {
  const timeline = useStore((s) => s.timelines[tlKey(c.id, null)]);
  const external = useStore((s) => isExternal(s, c));
  const teamName = useStore((s) => railTeams(s.teams, s.channels).find((t) => c.teamIds.includes(t.id))?.name ?? "l’équipe");
  const items = timeline?.items ?? [];
  const direct = isDirect(c);

  // L’écran du canal recouvre la liste : le focus, et avec lui le curseur du
  // lecteur d’écran, va à son titre (sans défilement : l’écran arrive en
  // glissant de la droite). À la fermeture, il revient à la rangée du canal
  // dans la liste, s’il s’était perdu.
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    title.current?.focus({ preventScroll: true });
    return () => {
      const active = document.activeElement;
      if (active && active !== document.body) return;
      document.querySelector<HTMLElement>(`.m-page [data-sheet-room="${CSS.escape(c.id)}"]`)?.focus();
    };
  }, [c.id]);

  return (
    <section
      ref={swipeToReply}
      className="m-layer m-channel"
      aria-label={channelTitle(c)}
      data-room={c.id}
      data-thread=""
      inert={covered}
    >
      <header className="m-head">
        <BackButton onClick={closeChannel} label="Retour aux canaux" />
        <h1 ref={title} className="m-head-h" tabIndex={-1}>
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
        </h1>
      </header>
      <SyncBanner />
      <ReplacedBanner c={c} mobile />
      {c.invited ? (
        <Invite c={c} />
      ) : (
        <>
          <BottomScroller resetKey={c.id} onNearTop={() => void loadOlder(c.id, null)}>
            {timeline?.atStart ? (
              <div className="intro">
                <div className="intro-title">
                  {direct ? sentence`Conversation avec ${c.name}` : sentence`Début de ${channelName(c)}`}
                </div>
                <p>{channelIntro(c, teamName, external)}</p>
              </div>
            ) : timeline?.error ? (
              // Un élément à part (`key`) : une alerte n’est dite que si elle apparaît (#1031).
              <div key="erreur" className="history-status" role="alert">
                Impossible de charger ce canal : {timeline.error}
              </div>
            ) : (
              <div key="chargement" className="history-status">
                Chargement de l’historique…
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
