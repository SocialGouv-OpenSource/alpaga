// Panneau de droite : fil de discussion, recherche, mentions, messages enregistrés.

import { useMemo, useState, type ReactNode } from "react";
import { fold, formatTime, plainPreview, plural } from "../lib/format";
import {
  channelTitle,
  closeRhs,
  getState,
  loadedMessages,
  openChannel,
  openThread,
  removeSaved,
  send,
  teamLabel,
  tlKey,
  useStore,
  type State,
} from "../lib/store";
import type { Message } from "../lib/types";
import { Composer } from "./Composer";
import { IconClose, IconLock } from "./icons";
import { FollowScroller, MessageItem, MessageRows } from "./Messages";
import { Avatar } from "./ui";

function Panel({ title, sub, children }: { title: string; sub: string; children: ReactNode }) {
  return (
    <aside className="rhs" aria-label={title}>
      <div className="rhs-head">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="rhs-title">{title}</div>
          <div className="rhs-sub ellipsis">{sub}</div>
        </div>
        <button
          type="button"
          className="icon-btn icon-btn-lg"
          aria-label="Fermer le panneau"
          title="Fermer le panneau (Échap)"
          onClick={closeRhs}
        >
          <IconClose />
        </button>
      </div>
      {children}
    </aside>
  );
}

function where(s: State, roomId: string): string {
  const c = s.channels.find((x) => x.id === roomId);
  return c ? `${channelTitle(c)} · ${teamLabel(s, c)}` : "Canal quitté";
}

function highlight(text: string, query: string): ReactNode {
  if (!query) return text;
  const folded = fold(text);
  const q = fold(query);
  const parts: ReactNode[] = [];
  let from = 0;
  let index = folded.indexOf(q);
  while (index >= 0 && parts.length < 40) {
    parts.push(text.slice(from, index), <mark key={index}>{text.slice(index, index + q.length)}</mark>);
    from = index + q.length;
    index = folded.indexOf(q, from);
  }
  parts.push(text.slice(from));
  return parts;
}

interface ResultProps {
  roomId: string;
  threadRoot: string | null;
  senderId: string;
  senderName: string;
  ts: number;
  body: string;
  query?: string;
  extra?: ReactNode;
}

function Result({ roomId, threadRoot, senderId, senderName, ts, body, query = "", extra }: ResultProps) {
  const label = useStore((s) => where(s, roomId));
  const open = () => (threadRoot ? void openThread(roomId, threadRoot) : void openChannel(roomId, true));
  return (
    <div style={{ position: "relative" }}>
      <button type="button" className="result" onClick={open}>
        <span className="result-where">
          {label}
          {threadRoot ? " · dans un fil" : ""}
        </span>
        <span className="result-row">
          <Avatar id={senderId} name={senderName} size={28} />
          <span style={{ display: "block", minWidth: 0 }}>
            <span style={{ display: "block" }}>
              <span style={{ fontWeight: 700 }}>{senderName}</span>{" "}
              <span className="msg-time">
                {new Date(ts).toLocaleDateString("fr-FR", { day: "numeric", month: "short" })} {formatTime(ts)}
              </span>
            </span>
            <span className="result-text">{highlight(plainPreview(body), query)}</span>
          </span>
        </span>
      </button>
      {extra}
    </div>
  );
}

// ---------------------------------------------------------------- fil

function ThreadPanel({ roomId, rootId }: { roomId: string; rootId: string }) {
  const thread = useStore((s) => s.timelines[tlKey(roomId, rootId)]);
  const fallbackRoot = useStore((s) => s.timelines[tlKey(roomId, null)]?.items.find((m) => m.eventId === rootId));
  const channel = useStore((s) => s.channels.find((c) => c.id === roomId));
  const items = thread?.items ?? [];
  const rootInThread = items.find((m) => m.eventId === rootId);
  const root = rootInThread ?? fallbackRoot;
  const replies = items.filter((m) => m.eventId !== rootId);
  const count = Math.max(replies.length, root?.thread?.count ?? 0);

  return (
    <Panel title="Fil de discussion" sub={channel ? `dans ${channelTitle(channel)}` : ""}>
      <FollowScroller dep={items.length}>
        {root ? (
          <MessageItem
            m={root}
            grouped={false}
            roomId={roomId}
            threadRoot={rootInThread ? rootId : null}
            avatarSize={32}
          />
        ) : (
          <div className="history-status">Chargement du fil…</div>
        )}
        <div className="thread-divider">{plural(count, "réponse", "réponses")}</div>
        {thread?.error && <p className="empty">Impossible de charger le fil : {thread.error}</p>}
        <MessageRows roomId={roomId} threadRoot={rootId} items={replies} avatarSize={32} after={root?.ts} />
      </FollowScroller>
      <Composer
        draftKey={tlKey(roomId, rootId)}
        focusKey={rootId}
        label="Répondre dans le fil"
        placeholder="Répondre dans le fil…"
        onSend={(body) => void send(roomId, rootId, body)}
      />
    </Panel>
  );
}

// ---------------------------------------------------------------- recherche

function SearchPanel() {
  const [query, setQuery] = useState("");
  const timelines = useStore((s) => s.timelines);
  const mode = useStore((s) => s.mode);
  const results = useMemo(() => {
    const q = fold(query.trim());
    if (q.length < 2) return [];
    return loadedMessages(getState())
      .filter(({ m }) => m.kind !== "membership" && m.kind !== "utd" && fold(m.body).includes(q))
      .sort((a, b) => b.m.ts - a.m.ts)
      .slice(0, 100);
    // timelines : relance la recherche quand de nouveaux messages arrivent.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [query, timelines]);
  const short = query.trim().length < 2;

  return (
    <Panel title="Recherche" sub={short ? "Tapez au moins deux caractères" : plural(results.length, "résultat", "résultats")}>
      <div className="rhs-search">
        <label htmlFor="search">Rechercher dans les messages</label>
        <input
          id="search"
          className="field"
          type="search"
          value={query}
          autoFocus
          placeholder="Mot, personne…"
          onChange={(e) => setQuery(e.target.value)}
        />
        <div className="rhs-note">
          <IconLock size={12} />
          <span>
            {mode === "demo"
              ? "Recherche locale sur cet appareil, salons chiffrés compris."
              : "Recherche locale dans les messages déjà chargés sur cet appareil, salons chiffrés compris. L’index complet de l’historique arrive bientôt."}
          </span>
        </div>
      </div>
      <div className="rhs-list">
        {results.map(({ roomId, threadRoot, m }) => (
          <Result
            key={m.eventId ?? m.id}
            roomId={roomId}
            threadRoot={threadRoot}
            senderId={m.sender}
            senderName={m.senderName}
            ts={m.ts}
            body={m.body}
            query={query.trim()}
          />
        ))}
        {!short && results.length === 0 && <p className="empty">Aucun message ne correspond.</p>}
      </div>
    </Panel>
  );
}

// ---------------------------------------------------------------- mentions

function MentionsPanel() {
  const timelines = useStore((s) => s.timelines);
  const channels = useStore((s) => s.channels);
  const mentioned = useMemo(
    () =>
      loadedMessages(getState())
        .filter(({ m }) => m.highlighted && !m.own)
        .sort((a, b) => b.m.ts - a.m.ts),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [timelines],
  );
  const unreadRooms = channels.filter((c) => c.mentions > 0);
  return (
    <Panel title="Mentions récentes" sub="Messages qui vous citent, toutes équipes">
      <div className="rhs-list">
        {unreadRooms.length > 0 && (
          <div style={{ padding: "10px 16px", borderBottom: "1px solid var(--line-soft)" }}>
            <div className="result-where">Non lues</div>
            {unreadRooms.map((c) => (
              <button
                key={c.id}
                type="button"
                className="switch-item"
                style={{ height: 34 }}
                onClick={() => void openChannel(c.id, true)}
              >
                <span className="ellipsis" style={{ flex: 1 }}>
                  {channelTitle(c)}
                </span>
                <span className="badge">{c.mentions}</span>
              </button>
            ))}
          </div>
        )}
        {mentioned.map(({ roomId, threadRoot, m }: { roomId: string; threadRoot: string | null; m: Message }) => (
          <Result
            key={m.eventId ?? m.id}
            roomId={roomId}
            threadRoot={threadRoot}
            senderId={m.sender}
            senderName={m.senderName}
            ts={m.ts}
            body={m.body}
          />
        ))}
        {mentioned.length === 0 && unreadRooms.length === 0 && (
          <p className="empty">Personne ne vous a mentionné récemment.</p>
        )}
      </div>
    </Panel>
  );
}

// ---------------------------------------------------------------- enregistrés

function SavedPanel() {
  const saved = useStore((s) => s.saved);
  return (
    <Panel title="Messages enregistrés" sub="Visibles de vous seul, sur cet appareil">
      <div className="rhs-list">
        {saved.map((x) => (
          <Result
            key={x.key}
            roomId={x.roomId}
            threadRoot={x.threadRoot}
            senderId={x.sender}
            senderName={x.senderName}
            ts={x.ts}
            body={x.body}
            extra={
              <button
                type="button"
                className="icon-btn"
                style={{ position: "absolute", top: 8, right: 8 }}
                aria-label="Retirer des enregistrés"
                title="Retirer des enregistrés"
                onClick={() => removeSaved(x.key)}
              >
                <IconClose size={14} />
              </button>
            }
          />
        ))}
        {saved.length === 0 && (
          <p className="empty">Survolez un message et cliquez sur le signet pour le retrouver ici.</p>
        )}
      </div>
    </Panel>
  );
}

export function RightPanel() {
  const rhs = useStore((s) => s.rhs);
  if (!rhs) return null;
  switch (rhs.kind) {
    case "thread":
      return <ThreadPanel key={rhs.rootId} roomId={rhs.roomId} rootId={rhs.rootId} />;
    case "search":
      return <SearchPanel />;
    case "mentions":
      return <MentionsPanel />;
    case "saved":
      return <SavedPanel />;
  }
}
