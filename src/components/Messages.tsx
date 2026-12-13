// Liste de messages : regroupement par auteur, séparateurs de jour, réactions, fils.

import { Fragment, useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { formatDay, formatRelative, formatTime, frenchList, plural, sameDay, stripReplyFallback } from "../lib/format";
import { RichBody, type MessageLink } from "../lib/markdown";
import {
  askDelete,
  canDelete,
  canEdit,
  react,
  savedKey,
  setPinned,
  setState,
  startEdit,
  tlKey,
  toggleSaved,
  useStore,
} from "../lib/store";
import type { Message } from "../lib/types";
import { IconBookmark, IconFile, IconLock, IconPen, IconPin, IconReply, IconThumb, IconTrash } from "./icons";
import { LinkCards } from "./Suite";
import { Avatar } from "./ui";

const GROUP_WINDOW = 5 * 60 * 1000;

type Row =
  | { type: "day"; key: string; ts: number }
  | { type: "system"; key: string; items: Message[] }
  | { type: "msg"; key: string; m: Message; grouped: boolean };

/** `after` : horodatage du message qui précède la liste (racine d'un fil), pour éviter un séparateur inutile. */
export function buildRows(items: Message[], after?: number): Row[] {
  const rows: Row[] = [];
  let prev: Message | null = null;
  for (const m of items) {
    const reference = prev?.ts ?? after;
    if (reference === undefined || !sameDay(reference, m.ts)) rows.push({ type: "day", key: `day-${m.id}`, ts: m.ts });
    if (m.kind === "membership") {
      const last = rows[rows.length - 1];
      if (last?.type === "system") last.items.push(m);
      else rows.push({ type: "system", key: m.id, items: [m] });
    } else {
      const grouped =
        !!prev &&
        prev.kind !== "membership" &&
        prev.sender === m.sender &&
        sameDay(prev.ts, m.ts) &&
        m.ts - prev.ts < GROUP_WINDOW &&
        !prev.thread;
      rows.push({ type: "msg", key: m.id, m, grouped });
    }
    prev = m;
  }
  return rows;
}

function SystemLine({ items }: { items: Message[] }) {
  const shown = items.slice(0, 3).map((m) => m.body);
  const more = items.length - shown.length;
  return (
    <div className="msg-system">
      {shown.join(" · ")}
      {more > 0 && ` · et ${plural(more, "autre changement", "autres changements")}`}
    </div>
  );
}

const FILE_LABEL: Record<string, string> = { image: "Image", file: "Fichier", video: "Vidéo", audio: "Audio" };

/** Sous le texte : une carte par lien Visio, Docs… */
const cards = (links: MessageLink[]) => <LinkCards links={links} />;

/** Messages qu’on peut épingler : du texte ou un fichier, pas un message supprimé ou illisible. */
const PINNABLE = new Set(["text", "notice", "emote", "image", "file", "video", "audio"]);

function MessageContent({ m }: { m: Message }) {
  const verified = useStore((s) => s.session.kind !== "ready" || s.session.verified);
  switch (m.kind) {
    case "utd":
      return (
        <div className="msg-notice">
          <IconLock size={14} />
          <span>
            {m.body}
            {!verified && (
              <>
                {" "}
                <button type="button" className="btn-link" onClick={() => setState({ showRecovery: true })}>
                  Saisir la clé de récupération
                </button>
              </>
            )}
          </span>
        </div>
      );
    case "redacted":
      return <div className="msg-notice">{m.body}</div>;
    case "image":
    case "file":
    case "video":
    case "audio":
      return (
        <div className="msg-file" title="Aperçu et téléchargement : bientôt disponibles">
          <IconFile />
          <span className="ellipsis">{m.body}</span>
          <small>{FILE_LABEL[m.kind]}</small>
        </div>
      );
    case "emote":
      return (
        <RichBody
          body={m.body}
          html={m.html}
          prefix={<em className="emote-who">* {m.senderName} </em>}
          after={cards}
        />
      );
    case "notice":
      return (
        <div style={{ color: "var(--text-2)" }}>
          <RichBody body={m.body} html={m.html} after={cards} />
        </div>
      );
    default:
      return <RichBody body={stripReplyFallback(m.body)} html={m.html} after={cards} />;
  }
}

/** Personnes arrêtées sur ce message : trois pastilles, les autres comptées. */
function Readers({ m }: { m: Message }) {
  const shown = m.readers.slice(0, 3);
  const more = m.readersCount - shown.length;
  const unnamed = m.readersCount - m.readers.length;
  const names = m.readers.map((r) => r.name);
  if (unnamed > 0) names.push(plural(unnamed, "autre personne", "autres personnes"));
  const label = `Lu par ${frenchList(names)}`;
  return (
    <div className="readers" role="img" aria-label={label} title={label}>
      {more > 0 && <span className="readers-more">+{more}</span>}
      {shown.map((r) => (
        <Avatar key={r.userId} id={r.userId} name={r.name} size={18} avatar={r.avatar} />
      ))}
    </div>
  );
}

interface ItemProps {
  m: Message;
  grouped: boolean;
  roomId: string;
  threadRoot: string | null;
  avatarSize: number;
  onOpenThread?: (m: Message) => void;
}

export function MessageItem({ m, grouped, roomId, threadRoot, avatarSize, onOpenThread }: ItemProps) {
  // Réponses non lues dans le fil de ce message (accusés de lecture du fil).
  const threadUnread = useStore(
    (s) => !threadRoot && !!m.eventId && !!s.channels.find((c) => c.id === roomId)?.unreadThreads.includes(m.eventId),
  );
  const saved = useStore((s) => s.saved.some((x) => x.key === savedKey(m)));
  const pinned = useStore((s) => !!m.eventId && !!s.pins[roomId]?.items.some((p) => p.eventId === m.eventId));
  const canPin = useStore((s) => !!s.pins[roomId]?.canPin) && !!m.eventId && PINNABLE.has(m.kind);
  const canAct = !!m.eventId && m.kind !== "redacted";
  const deletable = useStore((s) => canDelete(s, roomId, m));
  const editingThis = useStore((s) => !!m.eventId && s.editing[tlKey(roomId, threadRoot)]?.eventId === m.eventId);
  const classes = [
    "msg",
    grouped && "grouped",
    m.highlighted && "highlight",
    m.sendState === "sending" && "pending",
    editingThis && "editing",
  ]
    .filter(Boolean)
    .join(" ");
  const reactions =
    m.reactions.length > 0 ? (
      <div className="reactions">
        {m.reactions.map((r) => (
          <button
            key={r.key}
            type="button"
            className={`reaction${r.mine ? " mine" : ""}`}
            title={r.mine ? "Retirer votre réaction" : "Ajouter cette réaction"}
            aria-pressed={r.mine}
            onClick={() => react(roomId, threadRoot, m, r.key)}
          >
            <span>{r.key}</span>
            {r.count}
          </button>
        ))}
      </div>
    ) : null;
  const threadLink =
    m.thread && onOpenThread ? (
      <button type="button" className={`thread-link${threadUnread ? " unread" : ""}`} onClick={() => onOpenThread(m)}>
        <IconReply size={14} />
        <span className="thread-count">{plural(m.thread.count, "réponse", "réponses")}</span>
        {threadUnread && <span className="card-new">Nouvelles réponses</span>}
        <span className="thread-last">
          {m.thread.latestTs ? `Dernière réponse ${formatRelative(m.thread.latestTs)}` : ""}
          {m.thread.latestSender ? ` · ${m.thread.latestSender}` : ""}
        </span>
      </button>
    ) : null;
  // Les lecteurs se placent à droite de la dernière ligne (fil ou réactions).
  const readers = m.readersCount > 0 ? <Readers m={m} /> : null;
  return (
    <div className={classes} data-id={m.id}>
      <div className="msg-gutter" style={{ width: avatarSize }}>
        {grouped ? <time>{formatTime(m.ts)}</time> : <Avatar id={m.sender} name={m.senderName} size={avatarSize} avatar={m.senderAvatar} />}
      </div>
      <div className="msg-body">
        {!grouped && (
          <div className="msg-meta">
            <span className="msg-name">{m.senderName}</span>
            <span className="msg-time">{formatTime(m.ts)}</span>
            {m.edited && <span className="msg-time">(modifié)</span>}
            {pinned && (
              <span className="msg-flag">
                <IconPin size={12} />
                Épinglé
              </span>
            )}
            {saved && (
              <span className="msg-flag">
                <IconBookmark size={12} />
                Enregistré
              </span>
            )}
          </div>
        )}
        <MessageContent m={m} />
        {m.sendState && (
          <div className={`msg-state ${m.sendState}`}>
            {m.sendState === "sending" ? "Envoi…" : "Échec de l’envoi"}
          </div>
        )}
        {threadLink && reactions}
        {(threadLink || reactions || readers) && (
          <div className="msg-foot">
            {threadLink ?? reactions}
            {readers}
          </div>
        )}
      </div>
      {canAct && (
        <div className="acts">
          <button
            type="button"
            className="icon-btn"
            aria-label="J’approuve"
            title="J’approuve"
            onClick={() => react(roomId, threadRoot, m)}
          >
            <IconThumb />
          </button>
          {onOpenThread && (
            <button
              type="button"
              className="icon-btn"
              aria-label="Répondre dans le fil"
              title="Répondre dans le fil"
              onClick={() => onOpenThread(m)}
            >
              <IconReply />
            </button>
          )}
          {canPin && m.eventId && (
            <button
              type="button"
              className={`icon-btn${pinned ? " on" : ""}`}
              aria-label={pinned ? "Retirer des épinglés" : "Épingler au canal"}
              title={pinned ? "Retirer des épinglés" : "Épingler au canal (ses liens deviennent des signets)"}
              aria-pressed={pinned}
              onClick={() => void setPinned(roomId, m.eventId!, !pinned)}
            >
              <IconPin />
            </button>
          )}
          <button
            type="button"
            className={`icon-btn${saved ? " on" : ""}`}
            aria-label={saved ? "Retirer des enregistrés" : "Enregistrer"}
            title={saved ? "Retirer des enregistrés" : "Enregistrer"}
            aria-pressed={saved}
            onClick={() => toggleSaved(roomId, threadRoot, m)}
          >
            <IconBookmark />
          </button>
          {canEdit(m) && (
            <button
              type="button"
              className="icon-btn"
              aria-label="Modifier"
              title="Modifier (flèche du haut dans une zone de saisie vide)"
              onClick={() => startEdit(roomId, threadRoot, m)}
            >
              <IconPen />
            </button>
          )}
          {deletable && (
            <button
              type="button"
              className="icon-btn"
              aria-label="Supprimer"
              title="Supprimer"
              onClick={() => askDelete(roomId, threadRoot, m)}
            >
              <IconTrash />
            </button>
          )}
        </div>
      )}
    </div>
  );
}

interface ListProps {
  roomId: string;
  threadRoot: string | null;
  items: Message[];
  avatarSize?: number;
  after?: number;
  onOpenThread?: (m: Message) => void;
}

export function MessageRows({ roomId, threadRoot, items, avatarSize = 36, after, onOpenThread }: ListProps) {
  return (
    <>
      {buildRows(items, after).map((row) => (
        <Fragment key={row.key}>
          {row.type === "day" && (
            <div className="day" role="separator">
              <span>{formatDay(row.ts)}</span>
            </div>
          )}
          {row.type === "system" && <SystemLine items={row.items} />}
          {row.type === "msg" && (
            <MessageItem
              m={row.m}
              grouped={row.grouped}
              roomId={roomId}
              threadRoot={threadRoot}
              avatarSize={avatarSize}
              onOpenThread={onOpenThread}
            />
          )}
        </Fragment>
      ))}
    </>
  );
}

/**
 * Zone défilante ancrée en bas (comme une messagerie) : charger l'historique
 * ne fait pas sauter l'affichage.
 */
export function BottomScroller({
  children,
  resetKey,
  onNearTop,
}: {
  children: ReactNode;
  resetKey: string;
  onNearTop: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);

  const check = () => {
    const el = ref.current;
    if (!el) return;
    const fromTop = el.scrollHeight - el.clientHeight - Math.abs(el.scrollTop);
    if (fromTop < 400) onNearTop();
  };

  useLayoutEffect(() => {
    if (ref.current) ref.current.scrollTop = 0;
  }, [resetKey]);

  // Tant que l'écran n'est pas rempli, on charge l'historique.
  useEffect(check);

  return (
    <div className="scroller" ref={ref} onScroll={check}>
      <div className="scroller-inner">{children}</div>
    </div>
  );
}

/** Zone défilante qui suit les nouveaux messages si l'on est déjà en bas (panneau du fil). */
export function FollowScroller({ children, dep }: { children: ReactNode; dep: unknown }) {
  const ref = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [dep]);
  return (
    <div
      className="rhs-list"
      ref={ref}
      style={{ padding: "12px 0" }}
      onScroll={() => {
        const el = ref.current;
        if (el) stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 60;
      }}
    >
      {children}
    </div>
  );
}
