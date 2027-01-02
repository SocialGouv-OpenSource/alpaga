// Panneau de droite : fil de discussion, recherche et mentions, messages enregistrés, membres,
// fichiers et messages épinglés d’un canal.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useDrawer } from "../lib/drawer";
import { focusBeforeRemoval, focusComposer, focusEntryBeforeRemoval, focusIsLost, usePanelFocus } from "../lib/focus";
import { formatSize, UNSCANNED } from "../lib/attachments";
import { errorText, formatDay, formatRelative, formatTime, hasVisibleText, plural, quotePreview } from "../lib/format";
import { filterPeople } from "../lib/mentions";
import { countLabel, hasQuery, mentionsOnly, queryText, searchHits, shownText, stoppedLabel, stoppedShort } from "../lib/search";
import {
  announce,
  channelById,
  channelTitle,
  closeRhs,
  getState,
  goToMessage,
  loadFiles,
  loadMembers,
  notify,
  openChannel,
  openModal,
  removeMember,
  setMemberRole,
  setPinned,
  followsThread,
  followThread,
  openThread,
  removeReminder,
  onItsWay,
  removeScheduled,
  sendScheduledNow,
  editScheduled,
  removeSaved,
  askIndex,
  deleteDraft,
  draftList,
  openDraft,
  openReminder,
  postponeReminder,
  reminderWhen,
  onOtherServer,
  openViewer,
  saveAttachment,
  send,
  setSearch,
  teamLabel,
  inTeam,
  tlKey,
  useStore,
  type SearchFilters,
  type State,
} from "../lib/store";
import type { Member, MemberRole, Members, Message, Scheduled } from "../lib/types";
import { KeepButtons } from "../mobile/keep";
import { IS_MOBILE } from "../mobile/platform";
import { Composer } from "./Composer";
import { PanelResizer, PanelWidthButtons, usePanelWidth } from "./PanelResizer";
import { FilterSuggestions, IndexNote, Marked, SearchFilterBar, SearchKind, openHit, pickTypedDay } from "./Search";
import { DropTarget } from "./Uploads";
import {
  IconAlert,
  IconClose,
  IconDownload,
  IconExpand,
  IconFile,
  IconImage,
  IconMore,
  IconTrash,
  IconUserPlus,
} from "./icons";
import { FollowScroller, MessageItem, MessageRows, NewBelow, scrollBehavior, useArrivedBelow } from "./Messages";
import { Avatar, channelName, EmptyState, isolated, MessageTime, sentence } from "./ui";

const TITLES = {
  thread: "Fil de discussion",
  search: "Recherche",
  saved: "Messages enregistrés",
  drafts: "Brouillons",
  reminders: "Rappels",
  scheduled: "Messages programmés",
  files: "Fichiers",
  pins: "Messages épinglés",
} as const;

/** Titre d'un panneau : son titre à l'écran, et celui de la fenêtre sur le téléphone. */
export function panelTitle(rhs: NonNullable<State["rhs"]>): string {
  if (rhs.kind === "members") return rhs.scope === "team" ? "Membres de l’équipe" : "Membres";
  return TITLES[rhs.kind];
}

interface PanelProps {
  title: string;
  sub: ReactNode;
  /**
   * Ce que la région d'annonce dit de `sub`. La région existe dès l'ouverture du panneau :
   * un lecteur d'écran ne lit que ce qui y change. Avec elle, `sub` lui est caché, pour
   * ne pas être lu deux fois.
   */
  status?: string;
  /** Un bouton à la suite du titre, toujours en vue : « Suivre ce fil » (#1773). */
  titleAction?: ReactNode;
  /** Un bouton à la suite de `sub`, toujours en vue : « Voir dans le canal » (#1673). */
  action?: ReactNode;
  children: ReactNode;
}

function Panel({ title, sub, status, titleAction, action, children }: PanelProps) {
  // Sur le téléphone, le panneau est un écran à lui seul (onglet ou couche) :
  // son titre est le h1. Sur le bureau, il vient après le h1 du canal.
  const Title = IS_MOBILE ? "h1" : "h2";
  // Fenêtre très étroite : sous le tiroir ouvert, le panneau ne se lit ni ne s'atteint.
  const drawer = useDrawer();
  // Sur le bureau, sa largeur se règle (#344) ; sur le téléphone, il prend tout l'écran.
  const ref = useRef<HTMLElement>(null);
  const size = usePanelWidth(ref);
  const id = useId();
  return (
    <aside
      ref={ref}
      id={id}
      className="rhs"
      aria-label={title}
      inert={drawer}
      style={IS_MOBILE ? undefined : { width: size.width }}
    >
      {!IS_MOBILE && <PanelResizer panel={ref} controls={id} width={size.width} max={size.max} onChange={size.change} />}
      <div className="rhs-head">
        <div className="grow">
          <div className="rhs-sub-line">
            <Title className="rhs-title" tabIndex={-1}>
              {title}
            </Title>
            {!IS_MOBILE && titleAction}
          </div>
          <div className="rhs-sub-line">
            <div className="rhs-sub ellipsis" aria-hidden={status !== undefined || undefined}>
              {sub}
            </div>
            {action}
          </div>
          {status !== undefined && (
            <div className="sr-only" role="status">
              {status}
            </div>
          )}
        </div>
        {/* Au téléphone, au bout de l’en-tête, à la hauteur du doigt (#1789). */}
        {IS_MOBILE && titleAction}
        {!IS_MOBILE && <PanelWidthButtons controls={id} width={size.width} max={size.max} onChange={size.change} />}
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
  /** Précision après le canal : l’heure d’un rappel (#661). */
  note?: ReactNode;
  /** Autre ouverture que le canal ou le fil (un résultat de recherche : jusqu’au message). */
  onOpen?: () => void;
  /** Taire la ligne du canal, dans une liste d’un seul canal (épinglés, #780). */
  sameChannel?: boolean;
  /**
   * Nom du canal noté avec le message (source d’une synthèse). Le canal quitté depuis, ce nom
   * est montré et la ligne ne mène nulle part : ce n’est plus un bouton.
   */
  roomName?: string;
  /** La ligne se lit sans mener nulle part (source d’une synthèse d’essai, #1023) : ce n’est pas un bouton. */
  still?: boolean;
}

/** Un message hors de sa conversation (recherche, mentions, enregistrés, sources d’une synthèse) : un clic y mène. */
export function Result({
  roomId,
  threadRoot,
  senderId,
  senderName,
  senderAvatar,
  ts,
  body,
  query = "",
  extra,
  note,
  onOpen,
  sameChannel = false,
  roomName,
  still = false,
}: ResultProps) {
  const channel = useStore((s) => channelById(s, roomId));
  const team = useStore((s) => (channel ? teamLabel(s, channel) : ""));
  // Le canal du message lui-même, même remplacé par une nouvelle version (#1139).
  const open = onOpen ?? (() => (threadRoot ? void openThread(roomId, threadRoot) : void openChannel(roomId, true, true)));
  const gone = !channel && roomName !== undefined;
  const content = (
    <>
      {!sameChannel && (
        <span className="result-where">
          {channel ? (
            sentence`${channelName(channel)} · ${team}`
          ) : roomName !== undefined && hasVisibleText(roomName) ? (
            <>{isolated(roomName)} · Canal quitté</>
          ) : (
            "Canal quitté"
          )}
          {threadRoot ? " · dans un fil" : ""}
          {note && <> · {note}</>}
        </span>
      )}
      <span className="result-row">
        <Avatar id={senderId} name={senderName} size={28} avatar={senderAvatar} />
        <span style={{ display: "block", minWidth: 0 }}>
          <span style={{ display: "block" }}>
            <span style={{ fontWeight: 700 }}>{isolated(senderName)}</span>{" "}
            <MessageTime className="msg-time" ts={ts}>
              {new Date(ts).toLocaleDateString("fr-FR", { day: "numeric", month: "short" })} {formatTime(ts)}
            </MessageTime>
          </span>
          <span className="result-text">
            <Marked text={quotePreview(body)} query={query} />
          </span>
        </span>
      </span>
    </>
  );
  // Toujours dans une liste (RGAA 9.3) : recherche, mentions, enregistrés, sources d’une synthèse.
  return (
    <div role="listitem" style={{ position: "relative" }}>
      {gone || still ? (
        // Le fond est posé ici : sans lui, le survol d’un résultat cliquable s’appliquerait.
        <div className="result" style={{ background: "var(--surface)" }}>
          {content}
        </div>
      ) : (
        <button type="button" className="result" onClick={open}>
          {content}
        </button>
      )}
      {extra}
    </div>
  );
}

// ---------------------------------------------------------------- fil

function ThreadPanel({ roomId, rootId }: { roomId: string; rootId: string }) {
  const thread = useStore((s) => s.timelines[tlKey(roomId, rootId)]);
  const fallbackRoot = useStore((s) => s.timelines[tlKey(roomId, null)]?.items.find((m) => m.eventId === rootId));
  const channel = useStore((s) => channelById(s, roomId));
  const followed = useStore((s) => followsThread(s, roomId, rootId));
  const follow = followed ? "Ne plus suivre ce fil" : "Suivre ce fil";
  const toggleFollow = () => void followThread(roomId, rootId, !followed);
  // Le fil d’une autre équipe que celle affichée (#1841) : deux équipes ont souvent un même nom de canal.
  const team = useStore((s) => (channel && !inTeam(channel, s.teamId) ? teamLabel(s, channel) : null));
  const items = thread?.items ?? [];
  const rootInThread = items.find((m) => m.eventId === rootId);
  const root = rootInThread ?? fallbackRoot;
  const replies = items.filter((m) => m.eventId !== rootId);
  const count = Math.max(replies.length, root?.thread?.count ?? 0);
  // Des réponses arrivent pendant qu'on lit plus haut : un bouton ramène en bas (#358).
  const scroller = useRef<HTMLDivElement>(null);
  const below = useArrivedBelow(replies);
  const jump = () => {
    below.reset();
    const el = scroller.current;
    el?.scrollTo({ top: el.scrollHeight, behavior: scrollBehavior() });
    el?.parentElement?.querySelector<HTMLElement>(".composer[data-draft] textarea")?.focus();
  };

  return (
    <Panel
      title={TITLES.thread}
      sub={channel ? (team ? sentence`dans ${channelName(channel)} · ${team}` : sentence`dans ${channelName(channel)}`) : ""}
      // Le nom dit l’état : pas d’aria-pressed, comme pour les épinglés (#1462).
      titleAction={
        IS_MOBILE ? (
          // Plus court à l’écran, le même nom pour VoiceOver et TalkBack (#1789).
          <button type="button" className="m-rhs-action" aria-label={follow} onClick={toggleFollow}>
            {followed ? "Ne plus suivre" : "Suivre"}
          </button>
        ) : (
          <button
            type="button"
            className="btn-link rhs-action"
            title={
              followed
                ? "Retirer ce fil de « Mes fils » ; une mention vous préviendra toujours"
                : "Voir ses réponses dans « Mes fils », sans y écrire"
            }
            onClick={toggleFollow}
          >
            {follow}
          </button>
        )
      }
      // Le message qui a lancé le fil, parmi ceux qui l'entourent ; le fil reste ouvert (#1673).
      // Pas au téléphone : le fil y couvre le canal, qui ne sait pas encore s'ouvrir sur un
      // message ancien.
      action={
        channel &&
        !IS_MOBILE && (
          <button
            type="button"
            className="btn-link rhs-action"
            title="Aller, dans le canal, au message qui a lancé ce fil"
            onClick={() => void goToMessage(roomId, rootId)}
          >
            Voir dans le canal
          </button>
        )
      }
    >
      <DropTarget draftKey={tlKey(roomId, rootId)} place="le fil">
        <FollowScroller dep={items.length} onBottom={below.onBottom} scrollerRef={scroller}>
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
          {thread?.error && <p className="empty" role="alert">Impossible de charger le fil : {thread.error}</p>}
          <MessageRows roomId={roomId} threadRoot={rootId} items={replies} avatarSize={32} after={root?.ts} />
        </FollowScroller>
        <NewBelow count={below.count} onJump={jump} />
        <Composer
          draftKey={tlKey(roomId, rootId)}
          focusKey={rootId}
          roomId={roomId}
          threadRoot={rootId}
          label="Répondre dans le fil"
          placeholder="Répondre dans le fil…"
          onSend={(body) => void send(roomId, rootId, body)}
        />
      </DropTarget>
    </Panel>
  );
}

// ---------------------------------------------------------------- recherche

/**
 * Ce que dit une région d'annonce : `text`, une fois que `query` et `text` n'ont plus
 * changé depuis `delay` ms. La région se vide dès que `query` change : le même texte
 * est donc dit de nouveau après une autre recherche (« Aucun message », deux fois).
 */
function useSettled(text: string, query: string, delay: number) {
  const [said, setSaid] = useState<{ query: string; text: string }>();
  useEffect(() => {
    const timer = setTimeout(() => setSaid({ query, text }), delay);
    return () => clearTimeout(timer);
  }, [text, query, delay]);
  return said?.query === query ? said.text : "";
}

interface SearchPanelProps {
  filters: SearchFilters;
  onChange: (patch: Partial<SearchFilters>) => void;
  /** Avant les messages : sur le téléphone, les canaux et les personnes trouvés. */
  before?: ReactNode;
}

/**
 * Recherche dans les messages (#178), et Mentions : le même panneau, « Mentions de moi »
 * allumé. Sur le bureau, il suit la recherche du store ; l’onglet Mentions du téléphone
 * a la sienne.
 */
export function SearchPanel({ filters, onChange, before }: SearchPanelProps) {
  const timelines = useStore((s) => s.timelines);
  const channels = useStore((s) => s.channels);
  const asked = useStore((s) => s.searchAsked);
  const input = useRef<HTMLInputElement>(null);
  const indexHits = useStore((s) => s.indexHits);
  const hits = useMemo(
    () => searchHits(getState(), filters),
    // timelines : relance la recherche quand de nouveaux messages arrivent ; indexHits :
    // quand l’index de l’appareil répond.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [filters, timelines, indexHits],
  );
  // L’index de l’appareil (#672) : ses résultats pour ces mots et ce canal, à la pause de la frappe.
  const indexText = queryText(filters.text);
  useEffect(() => askIndex(indexText, filters.room, filters.files), [indexText, filters.room, filters.files]);
  // Demandée d’ailleurs (« Aller à… », ⌘ Entrée) : le champ reprend le focus.
  useEffect(() => {
    if (asked) input.current?.focus();
  }, [asked]);
  const pure = mentionsOnly(filters);
  const unreadRooms = pure ? channels.filter((c) => c.mentions > 0) : [];
  const unreadId = useId();
  const partial = stoppedShort({ indexHits }, filters, hits.length);
  const count = countLabel(filters, hits.length, partial);
  // Annoncé quand la frappe se pose, pas à chaque lettre : le lecteur d'écran ne
  // coupe pas la saisie, et ne dit que le dernier nombre (#174).
  const spoken = useSettled(count, JSON.stringify(filters), 1000);

  return (
    <Panel
      title={filters.mentions ? "Mentions" : TITLES.search}
      sub={pure ? "Messages qui vous citent, toutes équipes" : count}
      status={spoken}
    >
      <div className="rhs-search">
        <label htmlFor="search">{filters.files ? "Rechercher un fichier" : "Rechercher dans les messages"}</label>
        <input
          ref={input}
          id="search"
          className="field"
          type="search"
          value={filters.text}
          autoFocus={!filters.mentions}
          autoComplete="off"
          placeholder="Mot, « expression », de:, dans:, avant:, après:, le:"
          title="Mots, « expression exacte » entre guillemets, et filtres de:, dans:, avant:, après:, le:"
          onChange={(e) => onChange({ text: e.target.value })}
          onKeyDown={(e) => {
            // Entrée sur un jour tapé (« avant:2026-12-01 ») : il devient une pastille (#670).
            const day = e.key === "Enter" ? pickTypedDay(filters) : null;
            if (day) {
              e.preventDefault();
              onChange(day);
            }
          }}
        />
        <FilterSuggestions filters={filters} onChange={onChange} field={input} />
        {/* « Mentions de moi » ne cherche que des messages. */}
        {!filters.mentions && <SearchKind filters={filters} onChange={onChange} />}
        <SearchFilterBar filters={filters} onChange={onChange} />
        <IndexNote />
      </div>
      <div className="rhs-list">
        {!filters.files && before}
        {unreadRooms.length > 0 && (
          <div className="rhs-group">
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
        {partial && (
          <div className="note" style={{ margin: "12px 16px" }}>
            <IconAlert size={16} />
            <span>{stoppedLabel(filters)}</span>
          </div>
        )}
        {hits.length > 0 && (
          <div role="list" aria-label={filters.files ? "Fichiers trouvés" : "Messages trouvés"}>
            {hits.map((h) => (
              <Result
                key={h.m.eventId ?? h.m.id}
                roomId={h.roomId}
                threadRoot={h.threadRoot}
                senderId={h.m.sender}
                senderName={h.m.senderName}
                senderAvatar={h.m.senderAvatar}
                ts={h.m.ts}
                body={shownText(h.m)}
                query={queryText(filters.text)}
                onOpen={() => openHit(h)}
              />
            ))}
          </div>
        )}
        {hasQuery(filters) &&
          hits.length === 0 &&
          // La note le dit déjà, et « ne correspond » serait faux.
          !partial &&
          unreadRooms.length === 0 &&
          (pure ? (
            <EmptyState pose="lunettes">
              Personne ne vous a mentionné récemment. Les mentions s’ajoutent ici à mesure qu’elles arrivent, dans
              tous vos canaux.
            </EmptyState>
          ) : (
            <EmptyState pose="perplexe">{filters.files ? "Aucun fichier ne correspond." : "Aucun message ne correspond."}</EmptyState>
          ))}
      </div>
    </Panel>
  );
}

/** Le panneau du bureau : la recherche du store. */
function DesktopSearch() {
  const filters = useStore((s) => s.search);
  return <SearchPanel filters={filters} onChange={setSearch} />;
}

// ---------------------------------------------------------------- enregistrés

function SavedPanel() {
  const saved = useStore((s) => s.saved);
  return (
    <Panel title={TITLES.saved} sub="Visibles de vous seul, sur tous vos appareils">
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
                onOpen={() => void goToMessage(x.roomId, x.key, x.threadRoot)}
                extra={
                  <button
                    type="button"
                    className="icon-btn"
                    style={{ position: "absolute", top: 8, right: 8 }}
                    aria-label="Retirer des enregistrés"
                    title="Retirer des enregistrés"
                    onClick={(e) => {
                      focusBeforeRemoval(e.currentTarget);
                      removeSaved(x.key);
                    }}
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

/** Brouillons (#662) : les messages commencés et pas envoyés, dans tous les canaux. */
function DraftsPanel() {
  const drafts = useStore((s) => s.drafts);
  const times = useStore((s) => s.draftTimes);
  const channels = useStore((s) => s.channels);
  const list = useMemo(() => draftList(getState()), [drafts, times, channels]);
  return (
    <Panel title={TITLES.drafts} sub="Messages commencés, pas encore envoyés">
      <div className="rhs-list">
        {list.length > 0 && (
          <div role="list">
            {list.map((d) => {
              const channel = channelById(getState(), d.roomId);
              const name = d.person ? d.person.name : channel ? channelTitle(channel) : "Canal";
              return (
                <div key={d.key} role="listitem" style={{ position: "relative" }}>
                  <button type="button" className="result" onClick={() => openDraft(d)}>
                    <span className="result-where">
                      {channel ? channelName(channel) : isolated(name)}
                      {d.person ? " · nouvelle conversation" : ""}
                      {d.threadRoot ? " · dans un fil" : ""}
                      {d.at ? ` · ${formatRelative(d.at)}` : ""}
                    </span>
                    <span className="result-text">{quotePreview(d.text)}</span>
                  </button>
                  <button
                    type="button"
                    className="icon-btn"
                    style={{ position: "absolute", top: 8, right: 8 }}
                    aria-label={`Supprimer le brouillon de ${name}`}
                    title="Supprimer le brouillon"
                    onClick={(e) => {
                      focusBeforeRemoval(e.currentTarget);
                      deleteDraft(d.key);
                    }}
                  >
                    <IconTrash size={14} />
                  </button>
                </div>
              );
            })}
          </div>
        )}
        {list.length === 0 && (
          <EmptyState pose="cafe">
            Aucun brouillon. Un message commencé et pas envoyé, dans un canal ou un fil, s’ajoute ici.
          </EmptyState>
        )}
      </div>
    </Panel>
  );
}

/** Rappels (#661), échus d’abord (#2004) : leur heure, et de quoi les reporter ou les retirer. */
function RemindersPanel() {
  const reminders = useStore((s) => s.reminders);
  const list = useRef<HTMLDivElement>(null);
  // Reporté, un rappel change de place, et son bouton perd le focus que la fenêtre venait de lui rendre.
  const postponed = useRef<string | null>(null);
  useEffect(() => {
    const row = reminders.findIndex((r) => r.key === postponed.current);
    postponed.current = null;
    if (row >= 0 && focusIsLost()) list.current?.children[row]?.querySelector<HTMLElement>(".remind-actions button")?.focus();
  }, [reminders]);
  return (
    <Panel title={TITLES.reminders} sub={IS_MOBILE ? "Sur ce téléphone" : "Sur cet ordinateur"}>
      <div className="rhs-list">
        {reminders.length > 0 && (
          <div role="list" ref={list}>
            {reminders.map((r) => (
              <Result
                key={r.key}
                roomId={r.roomId}
                threadRoot={r.threadRoot}
                senderId={r.sender}
                senderName={r.senderName}
                senderAvatar={r.senderAvatar}
                ts={r.ts}
                body={r.body}
                note={
                  r.due ? <span className="remind-due">Rappel échu {reminderWhen(r.at)}</span> : `Rappel ${reminderWhen(r.at)}`
                }
                onOpen={() => void openReminder(r)}
                extra={
                  <>
                    <button
                      type="button"
                      className="icon-btn"
                      style={{ position: "absolute", top: 8, right: 8 }}
                      aria-label={`${r.due ? "Retirer le rappel échu" : "Annuler le rappel"} ${reminderWhen(r.at)}`}
                      title={r.due ? "Retirer le rappel échu" : "Annuler le rappel"}
                      onClick={(e) => {
                        focusBeforeRemoval(e.currentTarget);
                        void removeReminder(r.key);
                      }}
                    >
                      <IconClose size={14} />
                    </button>
                    <div className="remind-actions">
                      <button
                        type="button"
                        className="btn btn-secondary btn-sm"
                        aria-label={`Reporter… le rappel ${reminderWhen(r.at)}`}
                        onClick={() => {
                          postponed.current = r.key;
                          postponeReminder(r);
                        }}
                      >
                        Reporter…
                      </button>
                    </div>
                  </>
                }
              />
            ))}
          </div>
        )}
        {reminders.length === 0 && (
          <EmptyState pose="cafe">
            {IS_MOBILE
              ? "Aucun rappel. Appuyez longuement sur un message, puis « Me le rappeler… » : Alpaga vous préviendra à l’heure choisie."
              : "Aucun rappel. Dans le menu d’un message, « Me le rappeler… » vous préviendra à l’heure choisie."}
          </EmptyState>
        )}
      </div>
    </Panel>
  );
}

/** Où en est un message programmé, en clair. */
function fateText(m: Scheduled): string {
  switch (m.fate) {
    case "waiting":
      return `Envoi ${reminderWhen(m.at)}.`;
    case "sending":
    case "retrying":
      return "Envoi en cours…";
    case "missed":
      return `Pas envoyé : Alpaga était fermé ou sans réseau à l’heure prévue, ${reminderWhen(m.at)}.`;
    case "refused":
      return `Pas envoyé : ${m.reason ?? "l’envoi a été refusé."}`;
    case "doubtful":
      return "Peut-être déjà envoyé : le serveur n’a pas confirmé l’envoi. Vérifiez dans la conversation.";
  }
}

/**
 * « le message pour #général, demain à 09:00 » : ce que dit le nom de ses boutons (#1983). Deux
 * messages au même endroit et à la même heure se distinguent par le début de leur texte.
 */
function scheduledName(m: Scheduled, all: Scheduled[]): string {
  const where = (s: Scheduled) => {
    const channel = channelById(getState(), s.roomId);
    return `le message pour ${channel ? channelTitle(channel) : s.roomName}${s.threadRoot ? ", dans un fil" : ""}, ${reminderWhen(s.at)}`;
  };
  const name = where(m);
  const twin = all.some((other) => other.key !== m.key && where(other) === name);
  return twin ? `${name} : ${[...quotePreview(m.text)].slice(0, 60).join("")}` : name;
}

/** Messages à envoyer plus tard (#1776) : leur heure, et de quoi les modifier, les envoyer ou les annuler. */
function ScheduledPanel() {
  const scheduled = useStore((s) => s.scheduled);
  // Parti après une question, ou à son heure, il emporte le bouton qui avait le focus.
  const shown = useRef(scheduled.length);
  useEffect(() => {
    if (scheduled.length < shown.current && focusIsLost()) document.querySelector<HTMLElement>(".rhs .rhs-title")?.focus();
    shown.current = scheduled.length;
  }, [scheduled.length]);
  return (
    <Panel title={TITLES.scheduled} sub="Sur cet ordinateur, Alpaga ouvert à l’heure dite">
      <div className="rhs-list">
        {scheduled.length > 0 && (
          <div role="list">
            {scheduled.map((m) => {
              const channel = channelById(getState(), m.roomId);
              const late = m.fate !== "waiting" && !onItsWay(m);
              const name = scheduledName(m, scheduled);
              return (
                <div key={m.key} role="listitem" className="scheduled" tabIndex={-1}>
                  <div className="result-where">
                    {channel ? channelName(channel) : isolated(m.roomName)}
                    {m.threadRoot ? " · dans un fil" : ""}
                  </div>
                  <div className="result-text">{quotePreview(m.text)}</div>
                  <div className={`scheduled-fate${late ? " late" : ""}`}>{fateText(m)}</div>
                  <div className="scheduled-actions">
                    {(
                      [
                        [
                          "Envoyer maintenant",
                          // Une question s’ouvre : le focus reviendra ici.
                          (el: HTMLElement) => sendScheduledNow(m) || focusEntryBeforeRemoval(el),
                        ],
                        [
                          "Modifier",
                          // Son bouton disparaît : le focus va au texte repris. Le fil, lui, prend le sien en s’ouvrant.
                          () => void editScheduled(m).then((taken) => taken && !m.threadRoot && focusComposer()),
                        ],
                        [
                          "Supprimer",
                          (el: HTMLElement) => {
                            focusEntryBeforeRemoval(el);
                            void removeScheduled(m.key);
                          },
                        ],
                      ] as const
                    ).map(([label, act]) => (
                      <button
                        key={label}
                        type="button"
                        className="btn btn-secondary btn-sm"
                        // Le texte affiché reste en tête, pour la commande vocale.
                        aria-label={`${label} ${name}`}
                        disabled={onItsWay(m)}
                        onClick={(e) => act(e.currentTarget)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>
              );
            })}
          </div>
        )}
        {scheduled.length === 0 && (
          <EmptyState pose="cafe">
            Aucun message programmé. Écrivez un message, puis « Envoyer plus tard », à côté d’« Envoyer ».
          </EmptyState>
        )}
      </div>
    </Panel>
  );
}

/** L’étiquette du filtre des membres, pour le lecteur d’écran et l’infobulle (#1471). */
const FILTRE_MEMBRES = "Filtrer les membres";

const ROLE_LABEL: Record<MemberRole, string> = { admin: "Admin", moderator: "Modérateur", member: "" };
/** Le nouveau rôle, dit à un lecteur d’écran (#1918). */
const ROLE_SAID: Record<MemberRole, string> = { admin: "administrateur", moderator: "modérateur", member: "simple membre" };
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
  // Un droit retiré pendant que la ligne est ouverte (#1681) : sans « ⋯ » pour la refermer, elle
  // resterait vide.
  const manageable = m.canChangeRole || m.canRemove;
  useEffect(() => {
    if (!manageable) setOpen(false);
  }, [manageable]);
  // Où se lit un refus tardif (#1688) : dans la ligne tant qu’elle est ouverte et affichée ;
  // refermée par « ⋯ » ou par un droit perdu, démontée (panneau fermé, personne écartée par le
  // filtre), en bandeau. Le refus arrive après des rendus dont `run` ne sait rien : une référence,
  // remise à faux dès que la ligne change ou s’en va.
  const shownNow = useRef(false);
  useLayoutEffect(() => {
    shownNow.current = open && manageable;
    return () => {
      shownNow.current = false;
    };
  }, [open, manageable]);
  // Un premier clic ne vaut que pour les rôles d’alors : changés, il se redemande.
  useEffect(() => setConfirm(null), [myRole, m.role]);

  const row = useRef<HTMLDivElement>(null);
  const more = useRef<HTMLButtonElement>(null);

  /** `done` : ce qu’un lecteur d’écran entend une fois fait ; `place` : où va alors le focus. */
  const run = async (action: () => Promise<string | null>, done: string, place: () => void) => {
    setBusy(true);
    setError(null);
    const failure = await action();
    setBusy(false);
    // Refermée ou démontée depuis : le refus se lit en bandeau. Ouverte : dans la ligne.
    if (failure && !shownNow.current) notify(failure);
    else if (failure) setError(failure);
    else {
      // Le bouton pressé part avec la ligne qui se referme (#1918). Un focus parti ailleurs, ou
      // nulle part, ne bouge pas.
      if (row.current?.contains(document.activeElement)) place();
      setOpen(false);
      setConfirm(null);
      announce(done);
    }
  };
  const changeRole = (role: MemberRole) => {
    if (busy) return;
    if (role === "admin" && confirm !== "admin") setConfirm("admin");
    else
      void run(
        () => setMemberRole(roomId, m.userId, role),
        `Nouveau rôle de ${m.name}\u00a0: ${ROLE_SAID[role]}.`,
        () => more.current?.focus(),
      );
  };
  const remove = () => {
    if (busy) return;
    if (confirm !== "remove") setConfirm("remove");
    else
      void run(
        () => removeMember(roomId, m.userId),
        m.invited
          ? `Invitation de ${m.name} annulée.`
          : `${m.name} ne fait plus partie ${team ? "de l’équipe" : "du canal"}.`,
        () => row.current && focusBeforeRemoval(row.current),
      );
  };

  return (
    <div ref={row} className={`member${open ? " open" : ""}`} role="listitem">
      <div className="member-row" title={m.userId}>
        <Avatar id={m.userId} name={m.name} size={28} avatar={m.avatar} />
        <span className="member-name full-text">
          {isolated(m.name)}
          {me && <span className="msg-time"> (vous)</span>}
        </span>
        {m.external && (
          <span className="ext-tag" title="Compte externe">
            EXT
          </span>
        )}
        {m.role !== "member" && <span className="role-tag">{ROLE_LABEL[m.role]}</span>}
        {manageable && (
          <button
            ref={more}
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
        // Pendant la réponse du serveur, `aria-disabled` et non `disabled` : inactif pour de bon, le
        // bouton pressé perdrait le focus (#1918).
        <div className="member-actions">
          {m.canChangeRole &&
            !m.invited &&
            roles.map((role) => (
              <button
                key={role}
                type="button"
                className={`btn btn-sm ${role === "admin" && confirm === "admin" ? "btn-primary" : "btn-secondary"}`}
                aria-disabled={busy || undefined}
                onClick={() => changeRole(role)}
              >
                {role === "admin" && confirm === "admin" ? "Confirmer : nommer administrateur" : ROLE_ACTION[role]}
              </button>
            ))}
          {m.canRemove && (
            <button
              type="button"
              className={`btn btn-sm ${confirm === "remove" ? "btn-danger" : "btn-secondary"}`}
              aria-disabled={busy || undefined}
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
          {error && <div className="row-error" role="alert">{error}</div>}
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
    const c = channelById(s, s.channelId);
    return c ? channelTitle(c) : "";
  });
  const myId = useStore((s) => ("userId" in s.session ? s.session.userId : ""));
  const version = useStore((s) => s.membersVersion);
  const [data, setData] = useState<{ roomId: string; members: Members } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  // Un droit retiré emporte ses boutons (#1681) : le focus, s’il était sur l’un d’eux, va au titre
  // du panneau. Ailleurs dans la page, il ne bouge pas.
  const hadFocus = useRef(false);
  useEffect(() => {
    if (hadFocus.current && focusIsLost()) document.querySelector<HTMLElement>(".rhs-title")?.focus();
  }, [data]);

  useEffect(() => {
    if (!roomId) return;
    let alive = true;
    setError(null);
    loadMembers(roomId).then(
      (members) => {
        if (!alive) return;
        hadFocus.current = !!document.activeElement?.closest(".rhs");
        setData({ roomId, members });
      },
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [roomId, version]);

  const info = data?.roomId === roomId ? data.members : null;
  const shown = filterPeople(info?.members ?? [], query);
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
              aria-label={FILTRE_MEMBRES}
              autoComplete="off"
              // Le nom vient de l’attribut seul : le texte indicatif s’efface à la saisie, le
              // title reprend l’étiquette, au survol (RGAA 11.1.3, #1471).
              title={FILTRE_MEMBRES}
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
            {error && <p className="empty" role="alert">Impossible de lire les membres : {error}</p>}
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
export function panelKey(rhs: State["rhs"]): string | null {
  if (!rhs) return null;
  if (rhs.kind === "thread") return `thread:${rhs.rootId}`;
  if (rhs.kind === "members") return `members:${rhs.scope}`;
  if (rhs.kind === "files") return `files:${rhs.roomId}`;
  if (rhs.kind === "pins") return `pins:${rhs.roomId}`;
  return rhs.kind;
}

/** « depuis le 3 novembre 2026 » : jusqu’où le panneau « Fichiers » a cherché. */
const SINCE = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "long", year: "numeric" });

type FileFilter = "all" | "images" | "documents";
const FILE_FILTERS: { id: FileFilter; label: string }[] = [
  { id: "all", label: "Tout" },
  { id: "images", label: "Images" },
  { id: "documents", label: "Documents" },
];

/**
 * Fichiers d’un canal (#671), comme l’onglet Fichiers de Mattermost : ceux trouvés en remontant
 * l’historique sur l’appareil (le serveur ne voit pas les salons chiffrés), les plus récents
 * d’abord. Le panneau dit jusqu’où il a cherché, et « Chercher plus loin » remonte encore.
 */
function FilesPanel({ roomId }: { roomId: string }) {
  const channel = useStore((s) => channelById(s, roomId));
  const found = useStore((s) => s.roomFiles[roomId]);
  const [filter, setFilter] = useState<FileFilter>("all");
  const files = (found?.files ?? []).filter(({ message: m }) =>
    filter === "all" ? true : filter === "images" ? m.kind === "image" : m.kind !== "image",
  );
  const reach = !found
    ? ""
    : found.atStart
      ? "Tout l’historique du canal a été parcouru."
      : found.searchedSince
        ? `Fichiers envoyés depuis le ${SINCE.format(found.searchedSince)}.`
        : "";
  const status = found?.loading
    ? "Recherche des fichiers…"
    : found
      ? `${plural(files.length, "fichier", "fichiers")}. ${reach}`
      : "";
  return (
    <Panel title={TITLES.files} sub={channel ? channelName(channel) : ""} status={status}>
      <div className="rhs-list files-panel">
        <div className="files-filter" role="group" aria-label="Afficher">
          {FILE_FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              className={`filter-chip${filter === f.id ? " on" : ""}`}
              aria-pressed={filter === f.id}
              onClick={() => setFilter(f.id)}
            >
              {f.label}
            </button>
          ))}
        </div>
        {files.length > 0 && (
          <ul className="files-list">
            {files.map(({ message: m }) => (
              <FileRow key={m.eventId ?? m.id} m={m} />
            ))}
          </ul>
        )}
        {found && !found.loading && files.length === 0 && (
          <EmptyState pose="lunettes">
            {filter === "images" ? "Aucune image trouvée" : filter === "documents" ? "Aucun document trouvé" : "Aucun fichier trouvé"}
            {found.atStart ? " dans ce canal." : " pour l’instant."}
          </EmptyState>
        )}
        <div className="files-foot">
          <span>{found?.loading ? "Recherche des fichiers…" : reach}</span>
          {found && !found.atStart && (
            <button type="button" className="btn btn-secondary btn-sm" disabled={found.loading} onClick={() => void loadFiles(roomId, true)}>
              Chercher plus loin
            </button>
          )}
        </div>
      </div>
    </Panel>
  );
}

/**
 * Messages épinglés d’un canal (#780), comme dans Mattermost : tous, avec ou sans lien, les
 * plus récents d’abord. Un clic mène au message ; qui peut épingler peut aussi les retirer.
 */
function PinsPanel({ roomId }: { roomId: string }) {
  const channel = useStore((s) => channelById(s, roomId));
  const pins = useStore((s) => s.pins[roomId]);
  const items = useMemo(() => [...(pins?.items ?? [])].sort((a, b) => b.ts - a.ts), [pins]);
  // Le sous-titre (le canal) est caché aux lecteurs d’écran par la région status : elle le dit.
  const where = channel ? ` dans ${channelTitle(channel)}` : "";
  const status = pins
    ? `${plural(items.length, "message épinglé", "messages épinglés")}${where}`
    : "Chargement des messages épinglés…";
  return (
    <Panel title={TITLES.pins} sub={channel ? channelName(channel) : ""} status={status}>
      <div className="rhs-list">
        {items.length > 0 && (
          <div role="list">
            {items.map((m) => {
              const eventId = m.eventId;
              return (
                <Result
                  key={eventId ?? m.id}
                  roomId={roomId}
                  threadRoot={null}
                  senderId={m.sender}
                  senderName={m.senderName}
                  senderAvatar={m.senderAvatar}
                  ts={m.ts}
                  body={m.body || m.attachment?.name || ""}
                  onOpen={eventId ? () => void goToMessage(roomId, eventId) : undefined}
                  sameChannel
                  extra={
                    pins?.canPin &&
                    eventId && (
                      <button
                        type="button"
                        className="icon-btn"
                        style={{ position: "absolute", top: 8, right: 8 }}
                        aria-label={`Retirer des épinglés le message de ${m.senderName}`}
                        title="Retirer des épinglés"
                        onClick={(e) => {
                          focusBeforeRemoval(e.currentTarget);
                          void setPinned(roomId, eventId, false);
                        }}
                      >
                        <IconClose size={14} />
                      </button>
                    )
                  }
                />
              );
            })}
          </div>
        )}
        {pins && items.length === 0 && (
          <EmptyState pose="cafe">
            Aucun message épinglé dans ce canal.
            {pins.canPin &&
              (IS_MOBILE
                ? " Appuyez longuement sur un message, puis « Épingler », pour le retrouver ici."
                : " Survolez un message et cliquez sur la punaise, ou choisissez « Épingler au canal » dans ses actions, pour le retrouver ici.")}
          </EmptyState>
        )}
      </div>
    </Panel>
  );
}

/** Un fichier du canal : son nom, sa taille, qui l’a envoyé et quand ; l’ouvrir ou le télécharger. */
function FileRow({ m }: { m: Message }) {
  // Hors Tchap (#1724) : pas d’antivirus, et chaque bouton d’ici est un clic de la personne.
  const other = useStore(onOtherServer);
  const a = m.attachment;
  if (!a || !m.eventId) return null;
  const eventId = m.eventId;
  const image = m.kind === "image";
  return (
    <li className="file-row">
      <span className="file-row-icon" aria-hidden="true">
        {image ? <IconImage /> : <IconFile />}
      </span>
      <span className="file-row-text">
        <span className="file-row-name full-text">{isolated(a.name)}</span>
        <span className="file-row-meta full-text">
          {a.size !== null && `${formatSize(a.size)} · `}
          {isolated(m.senderName)} · <MessageTime ts={m.ts}>{formatDay(m.ts)}</MessageTime>
        </span>
        {other && <span className="file-row-meta full-text">{UNSCANNED}</span>}
      </span>
      {image && (
        <button type="button" className="icon-btn" aria-label={`Voir ${a.name}`} title="Voir en grand" onClick={() => openViewer(m)}>
          <IconExpand />
        </button>
      )}
      {IS_MOBILE ? (
        // Téléphone (#698) : comme sur la carte d’un fichier, Téléchargements et Partager.
        <KeepButtons eventId={eventId} name={a.name} />
      ) : (
        <button
          type="button"
          className="icon-btn"
          aria-label={`Télécharger ${a.name}`}
          title="Télécharger"
          onClick={() => void saveAttachment(eventId)}
        >
          <IconDownload />
        </button>
      )}
    </li>
  );
}

export function RightPanel() {
  const rhs = useStore((s) => s.rhs);
  usePanelFocus(panelKey(rhs));
  if (!rhs) return null;
  switch (rhs.kind) {
    case "thread":
      return <ThreadPanel key={rhs.rootId} roomId={rhs.roomId} rootId={rhs.rootId} />;
    case "search":
      return <DesktopSearch />;
    case "saved":
      return <SavedPanel />;
    case "drafts":
      return <DraftsPanel />;
    case "reminders":
      return <RemindersPanel />;
    case "scheduled":
      return <ScheduledPanel />;
    case "members":
      return <MembersPanel key={rhs.scope} scope={rhs.scope} />;
    case "files":
      return <FilesPanel key={rhs.roomId} roomId={rhs.roomId} />;
    case "pins":
      return <PinsPanel key={rhs.roomId} roomId={rhs.roomId} />;
  }
}
