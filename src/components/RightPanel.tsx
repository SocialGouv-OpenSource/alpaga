// Panneau de droite : fil de discussion, recherche, mentions, messages enregistrés, membres.

import { useEffect, useId, useMemo, useState, type ReactNode } from "react";
import { useDrawer } from "../lib/drawer";
import { usePanelFocus } from "../lib/focus";
import { errorText, fold, formatTime, plainPreview, plural } from "../lib/format";
import {
  channelTitle,
  closeRhs,
  getState,
  loadedMessages,
  loadMembers,
  openChannel,
  openModal,
  openPanel,
  removeMember,
  setMemberRole,
  openThread,
  removeSaved,
  send,
  teamLabel,
  tlKey,
  useStore,
  type State,
} from "../lib/store";
import type { Member, MemberRole, Members, Message } from "../lib/types";
import { IS_MOBILE } from "../mobile/platform";
import { Composer } from "./Composer";
import { IconClose, IconLock, IconMore, IconUserPlus } from "./icons";
import { FollowScroller, MessageItem, MessageRows } from "./Messages";
import { Avatar, EmptyState } from "./ui";

const TITLES = {
  thread: "Fil de discussion",
  search: "Recherche",
  mentions: "Mentions récentes",
  saved: "Messages enregistrés",
} as const;

/** Titre d'un panneau : son titre à l'écran, et celui de la fenêtre sur le téléphone. */
export function panelTitle(rhs: NonNullable<State["rhs"]>): string {
  if (rhs.kind === "members") return rhs.scope === "team" ? "Membres de l’équipe" : "Membres";
  return TITLES[rhs.kind];
}

interface PanelProps {
  title: string;
  sub: string;
  /**
   * Ce que la région d'annonce dit de `sub`. La région existe dès l'ouverture du panneau :
   * un lecteur d'écran ne lit que ce qui y change. Avec elle, `sub` lui est caché, pour
   * ne pas être lu deux fois.
   */
  status?: string;
  children: ReactNode;
}

function Panel({ title, sub, status, children }: PanelProps) {
  // Sur le téléphone, le panneau est un écran à lui seul (onglet ou couche) :
  // son titre est le h1. Sur le bureau, il vient après le h1 du canal.
  const Title = IS_MOBILE ? "h1" : "h2";
  // Fenêtre très étroite : sous le tiroir ouvert, le panneau ne se lit ni ne s'atteint.
  const drawer = useDrawer();
  return (
    <aside className="rhs" aria-label={title} inert={drawer}>
      <div className="rhs-head">
        <div style={{ flex: 1, minWidth: 0 }}>
          <Title className="rhs-title" tabIndex={-1}>
            {title}
          </Title>
          <div className="rhs-sub ellipsis" aria-hidden={status !== undefined || undefined}>
            {sub}
          </div>
          {status !== undefined && (
            <div className="sr-only" role="status">
              {status}
            </div>
          )}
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
  senderAvatar?: string | null;
  ts: number;
  body: string;
  query?: string;
  extra?: ReactNode;
}

function Result({ roomId, threadRoot, senderId, senderName, senderAvatar, ts, body, query = "", extra }: ResultProps) {
  const label = useStore((s) => where(s, roomId));
  const open = () => (threadRoot ? void openThread(roomId, threadRoot) : void openChannel(roomId, true));
  // Toujours dans une liste (RGAA 9.3) : recherche, mentions, enregistrés.
  return (
    <div role="listitem" style={{ position: "relative" }}>
      <button type="button" className="result" onClick={open}>
        <span className="result-where">
          {label}
          {threadRoot ? " · dans un fil" : ""}
        </span>
        <span className="result-row">
          <Avatar id={senderId} name={senderName} size={28} avatar={senderAvatar} />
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
    <Panel title={TITLES.thread} sub={channel ? `dans ${channelTitle(channel)}` : ""}>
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
        {thread?.error && <p className="empty">Impossible de charger le fil : {thread.error}</p>}
        <MessageRows roomId={roomId} threadRoot={rootId} items={replies} avatarSize={32} after={root?.ts} />
      </FollowScroller>
      <Composer
        draftKey={tlKey(roomId, rootId)}
        focusKey={rootId}
        roomId={roomId}
        threadRoot={rootId}
        label="Répondre dans le fil"
        placeholder="Répondre dans le fil…"
        onSend={(body) => void send(roomId, rootId, body)}
      />
    </Panel>
  );
}

// ---------------------------------------------------------------- recherche

/**
 * Ce que dit une région d'annonce : `text`, une fois que `query` et `text` n'ont plus
 * changé depuis `delay` ms. La région se vide dès que `query` change : le même texte
 * est donc dit de nouveau après une autre recherche (« Aucun résultat », deux fois).
 */
function useSettled(text: string, query: string, delay: number) {
  const [said, setSaid] = useState<{ query: string; text: string }>();
  useEffect(() => {
    const timer = setTimeout(() => setSaid({ query, text }), delay);
    return () => clearTimeout(timer);
  }, [text, query, delay]);
  return said?.query === query ? said.text : "";
}

/** Texte à chercher demandé ailleurs (« Aller à… »), repris par le panneau qui s'ouvre. */
let asked = "";
const ASK = "alpaga-search";

/** Ouvre la recherche dans les messages sur `text` (ou la met à jour si elle est ouverte). */
export function searchMessages(text: string) {
  asked = text;
  if (getState().rhs?.kind !== "search") openPanel("search");
  window.dispatchEvent(new CustomEvent<string>(ASK, { detail: text }));
}

export function SearchPanel() {
  const [query, setQuery] = useState(() => {
    const text = asked;
    asked = "";
    return text;
  });
  useEffect(() => {
    const onAsk = (e: Event) => {
      asked = "";
      setQuery((e as CustomEvent<string>).detail);
    };
    window.addEventListener(ASK, onAsk);
    return () => window.removeEventListener(ASK, onAsk);
  }, []);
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
  const count = short
    ? "Tapez au moins deux caractères"
    : results.length
      ? plural(results.length, "résultat", "résultats")
      : "Aucun résultat";
  // Annoncé quand la frappe se pose, pas à chaque lettre : le lecteur d'écran ne
  // coupe pas la saisie, et ne dit que le dernier nombre (#174).
  const spoken = useSettled(count, query, 1000);

  return (
    <Panel title={TITLES.search} sub={count} status={spoken}>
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
        {results.length > 0 && (
          <div role="list">
            {results.map(({ roomId, threadRoot, m }) => (
              <Result
                key={m.eventId ?? m.id}
                roomId={roomId}
                threadRoot={threadRoot}
                senderId={m.sender}
                senderName={m.senderName}
                senderAvatar={m.senderAvatar}
                ts={m.ts}
                body={m.body}
                query={query.trim()}
              />
            ))}
          </div>
        )}
        {!short && results.length === 0 && <EmptyState pose="perplexe">Aucun message ne correspond.</EmptyState>}
      </div>
    </Panel>
  );
}

// ---------------------------------------------------------------- mentions

export function MentionsPanel() {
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
  const unreadId = useId();
  return (
    <Panel title={TITLES.mentions} sub="Messages qui vous citent, toutes équipes">
      <div className="rhs-list">
        {unreadRooms.length > 0 && (
          <div style={{ padding: "10px 16px", borderBottom: "1px solid var(--line-soft)" }}>
            <div className="result-where" id={unreadId}>
              Non lues
            </div>
            <div role="list" aria-labelledby={unreadId}>
              {unreadRooms.map((c) => (
                <div key={c.id} role="listitem">
                  <button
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
                </div>
              ))}
            </div>
          </div>
        )}
        {mentioned.length > 0 && (
          <div role="list">
            {mentioned.map(({ roomId, threadRoot, m }: { roomId: string; threadRoot: string | null; m: Message }) => (
              <Result
                key={m.eventId ?? m.id}
                roomId={roomId}
                threadRoot={threadRoot}
                senderId={m.sender}
                senderName={m.senderName}
                senderAvatar={m.senderAvatar}
                ts={m.ts}
                body={m.body}
              />
            ))}
          </div>
        )}
        {mentioned.length === 0 && unreadRooms.length === 0 && (
          <EmptyState pose="lunettes">Personne ne vous a mentionné récemment.</EmptyState>
        )}
      </div>
    </Panel>
  );
}

// ---------------------------------------------------------------- enregistrés

function SavedPanel() {
  const saved = useStore((s) => s.saved);
  return (
    <Panel title={TITLES.saved} sub="Visibles de vous seul, sur cet appareil">
      <div className="rhs-list">
        {saved.length > 0 && (
          <div role="list">
            {saved.map((x) => (
              <Result
                key={x.key}
                roomId={x.roomId}
                threadRoot={x.threadRoot}
                senderId={x.sender}
                senderName={x.senderName}
                senderAvatar={x.senderAvatar}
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
          </div>
        )}
        {saved.length === 0 && (
          <EmptyState pose="cafe">
            {IS_MOBILE
              ? "Appuyez longuement sur un message, puis « Enregistrer », pour le retrouver ici."
              : "Survolez un message et cliquez sur le signet pour le retrouver ici."}
          </EmptyState>
        )}
      </div>
    </Panel>
  );
}

const ROLE_LABEL: Record<MemberRole, string> = { admin: "Admin", moderator: "Modérateur", member: "" };
const ROLE_ACTION: Record<MemberRole, string> = {
  admin: "Nommer administrateur",
  moderator: "Nommer modérateur",
  member: "Repasser simple membre",
};

function MemberRow({
  m,
  me,
  roomId,
  team,
  myRole,
}: {
  m: Member;
  me: boolean;
  roomId: string;
  team: boolean;
  myRole: MemberRole;
}) {
  const [open, setOpen] = useState(false);
  // Nommer un administrateur et retirer quelqu’un se confirment d’un second clic.
  const [confirm, setConfirm] = useState<null | "admin" | "remove">(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const roles = (["admin", "moderator", "member"] as MemberRole[]).filter(
    (r) => r !== m.role && (r !== "admin" || myRole === "admin"),
  );
  const removeLabel = m.invited ? "Annuler l’invitation" : team ? "Retirer de l’équipe" : "Retirer du canal";

  const run = async (action: () => Promise<string | null>) => {
    setBusy(true);
    setError(null);
    const failure = await action();
    setBusy(false);
    if (failure) setError(failure);
    else {
      setOpen(false);
      setConfirm(null);
    }
  };
  const changeRole = (role: MemberRole) => {
    if (role === "admin" && confirm !== "admin") setConfirm("admin");
    else void run(() => setMemberRole(roomId, m.userId, role));
  };
  const remove = () => {
    if (confirm !== "remove") setConfirm("remove");
    else void run(() => removeMember(roomId, m.userId));
  };

  return (
    <div className={`member${open ? " open" : ""}`} role="listitem">
      <div className="member-row" title={m.userId}>
        <Avatar id={m.userId} name={m.name} size={28} avatar={m.avatar} />
        <span className="member-name ellipsis">
          {m.name}
          {me && <span className="msg-time"> (vous)</span>}
        </span>
        {m.external && (
          <span className="ext-tag" title="Compte externe">
            EXT
          </span>
        )}
        {m.role !== "member" && <span className="role-tag">{ROLE_LABEL[m.role]}</span>}
        {(m.canChangeRole || m.canRemove) && (
          <button
            type="button"
            className="member-more"
            aria-label={`Gérer ${m.name}`}
            aria-expanded={open}
            title="Gérer ce membre"
            onClick={() => {
              setOpen(!open);
              setConfirm(null);
              setError(null);
            }}
          >
            <IconMore />
          </button>
        )}
      </div>
      {open && (
        <div className="member-actions">
          {m.canChangeRole &&
            !m.invited &&
            roles.map((role) => (
              <button
                key={role}
                type="button"
                className={`btn btn-sm ${role === "admin" && confirm === "admin" ? "btn-primary" : "btn-secondary"}`}
                disabled={busy}
                onClick={() => changeRole(role)}
              >
                {role === "admin" && confirm === "admin" ? "Confirmer : nommer administrateur" : ROLE_ACTION[role]}
              </button>
            ))}
          {m.canRemove && (
            <button
              type="button"
              className={`btn btn-sm ${confirm === "remove" ? "btn-danger" : "btn-secondary"}`}
              disabled={busy}
              onClick={remove}
            >
              {confirm === "remove" ? `Confirmer : ${removeLabel.toLowerCase()}` : removeLabel}
            </button>
          )}
          {confirm === "admin" && (
            <p className="member-note">Sans retour pour vous : un administrateur ne peut pas en rétrograder un autre.</p>
          )}
          {confirm === "remove" && team && !m.invited && (
            <p className="member-note">La personne reste dans les canaux de l’équipe qu’elle a déjà rejoints.</p>
          )}
          {error && <div className="row-error">{error}</div>}
        </div>
      )}
    </div>
  );
}

function MembersPanel({ scope }: { scope: "channel" | "team" }) {
  const team = scope === "team";
  const roomId = useStore((s) =>
    team ? (s.teams.some((t) => t.id === s.teamId) ? s.teamId : null) : s.channelId,
  );
  const title = useStore((s) => {
    if (team) return s.teams.find((t) => t.id === s.teamId)?.name ?? "";
    const c = s.channels.find((x) => x.id === s.channelId);
    return c ? channelTitle(c) : "";
  });
  const myId = useStore((s) => ("userId" in s.session ? s.session.userId : ""));
  const version = useStore((s) => s.membersVersion);
  const [data, setData] = useState<{ roomId: string; members: Members } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");

  useEffect(() => {
    if (!roomId) return;
    let alive = true;
    setError(null);
    loadMembers(roomId).then(
      (members) => alive && setData({ roomId, members }),
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [roomId, version]);

  const info = data?.roomId === roomId ? data.members : null;
  const q = fold(query.trim());
  const shown = (info?.members ?? []).filter((m) => !q || fold(m.name).includes(q) || m.userId.includes(q));
  const present = shown.filter((m) => !m.invited);
  const invited = shown.filter((m) => m.invited);
  const presentId = useId();
  const invitedId = useId();
  const row = (m: Member) =>
    roomId &&
    info && <MemberRow key={m.userId} m={m} me={m.userId === myId} roomId={roomId} team={team} myRole={info.myRole} />;

  return (
    <Panel title={panelTitle({ kind: "members", scope })} sub={title}>
      {!roomId ? (
        <p className="empty">
          {team ? "Ces salons ne sont rangés dans aucune équipe." : "Ouvrez un canal pour voir ses membres."}
        </p>
      ) : (
        <>
          <div className="rhs-search">
            <input
              className="field"
              type="search"
              value={query}
              aria-label="Filtrer les membres"
              placeholder="Filtrer les membres"
              onChange={(e) => setQuery(e.target.value)}
            />
            {info?.canInvite && (
              <button
                type="button"
                className="btn btn-primary members-invite"
                title="Inviter des personnes dans ce canal"
                onClick={() => openModal("invite", roomId)}
              >
                <IconUserPlus size={16} />
                Inviter
              </button>
            )}
            {info && !info.canInvite && (
              <div className="rhs-note">
                {info.direct
                  ? "Sur Tchap, une conversation privée reste à deux. Pour échanger à plusieurs, créez un canal."
                  : `Seuls les modérateurs et les administrateurs ${team ? "de cette équipe" : "de ce canal"} peuvent y inviter.`}
              </div>
            )}
          </div>
          <div className="rhs-list">
            {!info && !error && (
              <div className="history-status">
                <div className="spinner" style={{ margin: "8px auto" }} />
              </div>
            )}
            {error && <p className="empty">Impossible de lire les membres : {error}</p>}
            {info && (
              <>
                <div className="members-group" id={presentId}>
                  {plural(present.length, "membre", "membres")}
                </div>
                {present.length > 0 && (
                  <div role="list" aria-labelledby={presentId}>
                    {present.map(row)}
                  </div>
                )}
                {invited.length > 0 && (
                  <>
                    <div className="members-group" id={invitedId}>
                      Invités, pas encore entrés
                    </div>
                    <div role="list" aria-labelledby={invitedId}>
                      {invited.map(row)}
                    </div>
                  </>
                )}
                {shown.length === 0 && <p className="empty">Aucun membre ne correspond.</p>}
              </>
            )}
          </div>
        </>
      )}
    </Panel>
  );
}

/** Change avec le contenu du panneau : le focus y entre à chaque fois. */
function panelKey(rhs: State["rhs"]): string | null {
  if (!rhs) return null;
  if (rhs.kind === "thread") return `thread:${rhs.rootId}`;
  if (rhs.kind === "members") return `members:${rhs.scope}`;
  return rhs.kind;
}

export function RightPanel() {
  const rhs = useStore((s) => s.rhs);
  usePanelFocus(panelKey(rhs));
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
    case "members":
      return <MembersPanel key={rhs.scope} scope={rhs.scope} />;
  }
}
