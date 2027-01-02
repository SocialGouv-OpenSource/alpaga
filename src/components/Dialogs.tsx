// Fenêtres : « Aller à… » (Ctrl K), parcourir les canaux, nouveau canal, inviter, paramètres.

import { Fragment, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { dayStart } from "../lib/commands";
import { isNarrow } from "../lib/drawer";
import { backToComposer, focusIsLost, nearestRow, useDialogFocus } from "../lib/focus";
import { doNotDisturbEnd, errorText, fold, formatFullDate, frenchList, hasVisibleText, mondayAtNine, plural, quotePreview, tomorrowAtNine } from "../lib/format";
import { HIT_LIMIT, longEnough, nameScore, searchHits, shownText, snippet, type Hit } from "../lib/search";
import {
  channelById,
  announce,
  answerUncleaned,
  browseTeam,
  byRecency,
  canCreateChannels,
  changeAvatar,
  channelTitle,
  checkForUpdate,
  chooseNotificationSound,
  closeModal,
  confirmDelete,
  confirmResend,
  confirmRoomNotice,
  answerTeamInvite,
  confirmReport,
  createChannel,
  createChannelWith,
  createPoll,
  goToDate,
  groupWith,
  createSection,
  forwardTo,
  deleteSection,
  getState,
  installUpdate,
  invitePerson,
  joinChannel,
  draftList,
  leaveChannel,
  logout,
  loadIgnoredUsers,
  setUserIgnored,
  personName,
  loadAccount,
  loadMembers,
  loadAutostart,
  loadNotificationPrefs,
  loadNotifyKeywords,
  addNotifyKeyword,
  removeNotifyKeyword,
  loadMessageVersions,
  loadPushers,
  loadRoomSettings,
  markAllRead,
  soleAdmin,
  isDirect,
  messagePerson,
  NO_FILTERS,
  unreadIn,
  notify,
  notifyLevels,
  notifyRefusal,
  notifySaved,
  notifyScope,
  notifyTitle,
  openChannel,
  openModal,
  ROOM_MENTION,
  roomMentionSaved,
  openPermalink,
  openSearch,
  openToExternals,
  OTHER_TEAM,
  pinLink,
  previewNotificationSound,
  railTeams,
  removeAvatar,
  reminderWhen,
  renameSection,
  resetNotificationSound,
  saveAutostart,
  showScheduled,
  scheduleMessage,
  saveNotificationPrefs,
  saveRedList,
  saveRoomSettings,
  onOtherServer,
  stopNotificationSound,
  selectTeam,
  sendTestNotification,
  setEmoticons,
  addReminder,
  setLinkPreviews,
  setCentered,
  setFoldImages,
  setCompact,
  setNameColors,
  setSendWithModifier,
  setUnreadFirst,
  startDoNotDisturb,
  setSendTyping,
  setNotifyMode,
  setRoomMentionIgnored,
  setPinned,
  startVisio,
  shareLink,
  teamLabel,
  tlKey,
  type UpdateStatus,
  useStore,
} from "../lib/store";
import { closedForumsOf } from "../lib/servers";
import { copyRich, copyText } from "../lib/clipboard";
import { isTauri, openExternal, SITE } from "../lib/links";
import { DEFAULT_HOURS, overnight, WEEK } from "../lib/notifyhours";
import { isExternalUser, isPermalinkTo, nameFromId, parsePermalink } from "../lib/permalinks";
import { DIRECTORY_PEOPLE, KNOWN_PEOPLE, namedAfter } from "../lib/people";
import { PINS_WAIT_MS } from "../lib/pinned";
import { signatureHtml, signatureText } from "../lib/signature";
import { serviceHome, SUITE, suiteLink, VISIO_HOME, visioUrl, webUrl } from "../lib/suite";
import {
  contrastChoice,
  setContrastChoice,
  setThemeChoice,
  themeChoice,
  type ContrastChoice,
  type ThemeChoice,
} from "../lib/theme";
import type {
  Account,
  BrowseItem,
  Channel,
  Members,
  MessageVersion,
  NewChannel,
  NotificationPrefs,
  NotifyHours,
  NotifyMode,
  Person,
  PusherInfo,
  RoomSettings,
  Team,
} from "../lib/types";
import { CasesOnglets } from "../coque/CasesOnglets";
import { CallQuestionDialog } from "./CallBanner";
import { ImageViewer } from "./Attachments";
import { AvatarCropper } from "./AvatarCropper";
import { DigestSetupDialog } from "./DigestSetup";
import { ErrorReportsDialog } from "./ErrorReports";
import {
  IconAlert,
  IconBellOff,
  IconClose,
  IconCopy,
  IconExternal,
  IconGrid,
  IconHash,
  IconInfo,
  IconLock,
  IconSearch,
} from "./icons";
import { IS_ANDROID, IS_MOBILE } from "../mobile/platform";
import { IS_MAC } from "./Navigation";
import { SideWidthSetting } from "./PanelResizer";
import { Protection } from "./Protection";
import { Marked, openHit } from "./Search";
import { ServiceMark, useChannelLinks } from "./Suite";
import { followFocus, useListField } from "./useListField";
import { usePeople } from "./usePeople";
import { Avatar, AvatarImage, ChannelIcon, channelName, isolated, MessageTime, sentence } from "./ui";
import icone from "../mobile/mascotte/icone.webp";
import { version } from "../../package.json";
import { RichBody } from "../lib/markdown";
import { blockedLine, notesOf } from "../lib/releaseNotes";

interface OverlayProps {
  children: ReactNode;
  label: string;
  top?: number;
  /** Confirmation (role alertdialog) : identifiants du titre et du texte. */
  alert?: { title: string; text: string };
  /**
   * Échap et un clic à côté l’appellent au lieu de tout fermer : retour à la fenêtre d’où celle-ci
   * s’est ouverte, ou question avant de perdre une saisie (Synthèse).
   */
  onClose?: () => void;
}

export function Overlay({ children, label, top = 80, alert, onClose }: OverlayProps) {
  const shell = useRef<HTMLDivElement>(null);
  useDialogFocus(shell, onClose);
  return (
    <div
      className="overlay"
      style={{ "--overlay-top": `${top}px` } as CSSProperties}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) (onClose ?? closeModal)();
      }}
    >
      <div
        ref={shell}
        tabIndex={-1}
        role={alert ? "alertdialog" : "dialog"}
        aria-modal="true"
        aria-label={alert ? undefined : label}
        aria-labelledby={alert?.title}
        aria-describedby={alert?.text}
        className="dialog-shell"
      >
        {children}
      </div>
    </div>
  );
}

export function DialogHead({
  title,
  sub,
  onClose = closeModal,
}: {
  title: string;
  sub: ReactNode;
  onClose?: () => void;
}) {
  return (
    <div className="dialog-head">
      <div className="dialog-head-text">
        <h2>{title}</h2>
        <p>{sub}</p>
      </div>
      <button type="button" className="icon-btn icon-btn-lg" onClick={onClose} aria-label="Fermer" title="Fermer">
        <IconClose />
      </button>
    </div>
  );
}

// ---------------------------------------------------------------- annuaire

/** Ce que l’on sait d’une personne trouvée, sous son nom. */
function personInfo(p: Person, noAccount: string) {
  if (!p.userId) return noAccount;
  return p.email ? "Compte Tchap trouvé pour cette adresse" : p.userId;
}

/** Une personne trouvée, son nom en entier (#1485), puis ce qu’on peut lui faire : `children`. */
function PersonRow({ p, noAccount, error, children }: { p: Person; noAccount: string; error?: string | null; children: ReactNode }) {
  return (
    <div className="browse-row">
      <Avatar id={personKey(p)} name={p.name} size={32} avatar={p.avatar} />
      <div className="grow">
        <div className="full-text" style={{ fontWeight: 700 }}>
          {isolated(p.name)}
          {p.external && (
            <span className="ext-tag" style={{ marginLeft: 6 }} title="Externe">
              EXT
            </span>
          )}
        </div>
        <div className="browse-info full-text">{personInfo(p, noAccount)}</div>
        {error && <div className="row-error" role="alert">{error}</div>}
      </div>
      {children}
    </div>
  );
}

// ---------------------------------------------------------------- Aller à…

const score = (c: Channel | Team, q: string) => nameScore(c.name, q);

/** `link` : lien vers un canal dont on n’est pas membre (il s’ouvre dans Tchap). */
type SwitchItem =
  | { kind: "channel"; c: Channel }
  | { kind: "team"; t: Team }
  | { kind: "person"; p: Person; from: "link" | "known" | "directory" }
  | { kind: "link"; href: string }
  | { kind: "message"; h: Hit }
  | { kind: "search"; text: string; count: number };

/** Raccourci qui ouvre tous les messages trouvés dans le panneau de recherche. */
const ALL_KEYS = IS_MAC ? "⌘ ↵" : "Ctrl ↵";

function allLabel(text: string, n: number): string {
  if (n === 0) return `Rechercher « ${text} » dans les messages`;
  if (n === 1) return `Voir le message qui contient « ${text} »`;
  if (n >= HIT_LIMIT) return `Voir les messages qui contiennent « ${text} »`;
  return `Voir les ${n} messages qui contiennent « ${text} »`;
}

/**
 * « Aller à ou rechercher » (⌘ K, #178) : les canaux, les équipes et les personnes, puis
 * les messages les plus récents qui contiennent le texte. Avec ⌘ F, la recherche porte sur
 * le canal ouvert : la puce « Dans #canal » le rappelle, le retour arrière la retire.
 */
export function QuickSwitcher() {
  const channels = useStore((s) => s.channels);
  const allTeams = useStore((s) => s.teams);
  const timelines = useStore((s) => s.timelines);
  const [scope, setScope] = useState(() => getState().modalRoom);
  const scoped = useMemo(() => channels.find((c) => c.id === scope) ?? null, [channels, scope]);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  // Le résultat choisi n’est dit qu’après une touche. Dit dès l’ouverture, c’est lui, et non le
  // champ, que Windows donne pour actif : le Narrateur reste en mode balayage et garde les
  // lettres et les flèches pour lui (#1744).
  const [told, setTold] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const text = query.trim();
  // Lien Tchap collé (vu dans un document, un courriel…) : il mène au canal ou à la personne.
  const permalink = useMemo(() => (scoped ? null : parsePermalink(query)), [query, scoped]);
  // Les messages : sur le bureau ; le téléphone a son onglet Rechercher.
  const findMessages = !permalink && !IS_MOBILE && longEnough(text);

  const rooms = useMemo(() => {
    if (scoped) return [];
    if (permalink) return channels.filter((c) => isPermalinkTo(c, permalink));
    const q = fold(query.trim());
    return channels
      .map((c) => ({ c, score: score(c, q) }))
      .filter((x) => x.score > 0)
      .sort(
        (a, b) =>
          b.score - a.score ||
          Number(b.c.mentions > 0) - Number(a.c.mentions > 0) ||
          Number(b.c.unread) - Number(a.c.unread) ||
          byRecency(a.c, b.c),
      )
      .slice(0, 50)
      .map((x) => x.c);
  }, [channels, query, permalink, scoped]);

  // Puis les équipes (espaces Tchap), quand on tape leur nom.
  const teams = useMemo(() => {
    const q = fold(query.trim());
    if (!q || permalink || scoped) return [];
    return allTeams
      .map((t) => ({ t, score: score(t, q) }))
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, 5)
      .map((x) => x.t);
  }, [allTeams, query, permalink, scoped]);
  const other = useStore(onOtherServer);

  // Puis les personnes, comme dans Element : celles que l’on connaît, et l’annuaire (#1582).
  // Une conversation déjà listée ne revient pas en double.
  const unlisted = useMemo(() => {
    const listed = new Set(rooms.filter((c) => c.kind === "dm").map((c) => c.peer));
    return (p: Person) => !!p.userId && !listed.has(p.userId);
  }, [rooms]);
  const people = usePeople(permalink || scoped ? "" : query, { limit: 5, directoryLimit: 8, accepts: unlisted });
  const linked = useMemo((): Person[] => {
    if (permalink?.kind !== "user" || rooms.length) return [];
    const { id } = permalink;
    return [{ userId: id, name: nameFromId(id), avatar: null, email: null, external: !other && isExternalUser(id) }];
  }, [rooms, permalink, other]);

  const hits = useMemo(
    () => (findMessages ? searchHits(getState(), { ...NO_FILTERS, text, room: scope }) : []),
    // timelines : de nouveaux messages arrivent pendant la saisie.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [findMessages, text, scope, timelines],
  );

  const items: SwitchItem[] = [
    ...rooms.map((c) => ({ kind: "channel" as const, c })),
    ...teams.map((t) => ({ kind: "team" as const, t })),
    ...linked.map((p) => ({ kind: "person" as const, p, from: "link" as const })),
    ...people.known.map((p) => ({ kind: "person" as const, p, from: "known" as const })),
    ...(permalink?.kind === "room" && !rooms.length ? [{ kind: "link" as const, href: text }] : []),
    // Puis les messages les plus récents, et de quoi les voir tous dans le panneau.
    ...hits.slice(0, scoped ? 8 : 3).map((h) => ({ kind: "message" as const, h })),
    ...(findMessages ? [{ kind: "search" as const, text, count: hits.length }] : []),
    // L’annuaire répond après tout le reste : en dernier, il ne déplace rien (#1582).
    ...people.directory.map((p) => ({ kind: "person" as const, p, from: "directory" as const })),
  ];
  const listField = useListField({
    list: "switch-list",
    chosen: told && items[index] ? `switch-${index}` : undefined,
    index,
    count: items.length,
  });
  const lookingUp = !permalink && !scoped && text.length >= 2;
  const firstMessage = items.findIndex((x) => x.kind === "message");
  const firstKnown = items.findIndex((x) => x.kind === "person" && x.from === "known");
  const firstOfDirectory = items.findIndex((x) => x.kind === "person" && x.from === "directory");
  const where = scoped ? channelTitle(scoped) : "";
  const title = scoped
    ? `Rechercher dans ${where}`
    : IS_MOBILE
      ? "Aller à un canal, une personne ou une équipe"
      : "Aller à ou rechercher";
  const roomName = (id: string) => {
    const c = channelById(getState(), id);
    return !c ? "Canal quitté" : isDirect(c) ? "Message privé" : channelName(c);
  };

  useEffect(() => setIndex(0), [query]);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-index="${index}"]`)?.scrollIntoView({ block: "nearest" });
  }, [index]);

  /** Tous les messages trouvés, dans le panneau de recherche. */
  const all = () => {
    closeModal();
    openSearch({ text, room: scope });
  };

  const pick = (item: SwitchItem | undefined) => {
    if (item?.kind === "channel") void openChannel(item.c.id, true);
    else if (item?.kind === "team") {
      closeModal();
      selectTeam(item.t.id);
    } else if (item?.kind === "message") {
      closeModal();
      openHit(item.h);
    } else if (item?.kind === "search") all();
    else if (item?.kind === "person") void messagePerson(item.p);
    else if (item?.kind === "link" && permalink) {
      closeModal();
      openPermalink(permalink, item.href);
    }
  };

  return (
    <Overlay label={title} top={96}>
      <div className="dialog">
        <div className="switch-input">
          <IconSearch size={18} />
          {scoped && (
            <span className="switch-scope">
              <span className="ellipsis">Dans {channelName(scoped)}</span>
              <button
                type="button"
                aria-label={`Chercher dans tous les canaux, pas seulement ${where}`}
                title="Chercher partout (retour arrière)"
                onClick={() => {
                  setScope(null);
                  input.current?.focus();
                }}
              >
                <IconClose size={12} />
              </button>
            </span>
          )}
          <label htmlFor="switch" className="sr-only">
            {title}
          </label>
          <input
            ref={input}
            id="switch"
            value={query}
            autoFocus
            autoComplete="off"
            spellCheck={false}
            // L’étiquette est masquée et le texte indicatif s’efface à la saisie : le title
            // la reprend, au survol (RGAA 11.1.3, #1471).
            title={title}
            placeholder={
              scoped
                ? "Mot ou expression…"
                : IS_MOBILE
                  ? "Canal, personne, équipe ou lien Tchap…"
                  : "Canal, personne, équipe ou mot à chercher…"
            }
            {...listField}
            onChange={(e) => {
              setTold(true);
              setQuery(e.target.value);
            }}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") setTold(true);
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setIndex((i) => Math.min(i + 1, items.length - 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setIndex((i) => Math.max(i - 1, 0));
              } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                e.preventDefault();
                if (findMessages) all();
              } else if (e.key === "Enter") {
                e.preventDefault();
                pick(items[index]);
              } else if (e.key === "Backspace" && scoped && !query) {
                e.preventDefault();
                setScope(null);
              } else if (e.key === "Escape") {
                e.preventDefault();
                closeModal();
              }
            }}
          />
          <button type="button" className="icon-btn icon-btn-lg" onClick={closeModal} aria-label="Fermer" title="Fermer">
            <IconClose />
          </button>
        </div>
        <div className="switch-list" id="switch-list" role="listbox" aria-label="Résultats" ref={list} onFocus={followFocus(setIndex)}>
          {items.map((item, i) => [
            // Intitulés avant la première équipe et la première personne de chaque groupe.
            i === rooms.length && item.kind === "team" && (
              <div key="teams" className="switch-group" role="presentation">
                Équipes
              </div>
            ),
            i === firstKnown && (
              <div key="known" className="switch-group" role="presentation">
                {KNOWN_PEOPLE}
              </div>
            ),
            i === firstOfDirectory && (
              <div key="directory" className="switch-group" role="presentation">
                {firstKnown < 0 ? "Personnes de l’annuaire Tchap" : DIRECTORY_PEOPLE}
              </div>
            ),
            i === firstMessage && (
              <div key="messages" className="switch-group" role="presentation">
                {scoped ? sentence`Messages de ${channelName(scoped)}` : "Messages"}
              </div>
            ),
            item.kind === "search" ? (
              <button
                key="search"
                id={`switch-${i}`}
                data-index={i}
                type="button"
                role="option"
                tabIndex={-1}
                aria-selected={i === index}
                className="switch-item switch-search"
                aria-keyshortcuts={IS_MAC ? "Meta+Enter" : "Control+Enter"}
                onMouseMove={() => setIndex(i)}
                onClick={() => pick(item)}
              >
                <IconSearch />
                <span className="ellipsis" style={{ flex: 1 }}>
                  {allLabel(item.text, item.count)}
                </span>
                <kbd aria-hidden="true">{ALL_KEYS}</kbd>
              </button>
            ) : item.kind === "message" ? (
              <button
                key={`msg:${item.h.m.id}`}
                id={`switch-${i}`}
                data-index={i}
                type="button"
                role="option"
                tabIndex={-1}
                aria-selected={i === index}
                className="switch-item switch-msg"
                onMouseMove={() => setIndex(i)}
                onClick={() => pick(item)}
              >
                <Avatar id={item.h.m.sender} name={item.h.m.senderName} size={20} avatar={item.h.m.senderAvatar} />
                <span className="switch-msg-text">
                  <span className="ellipsis">
                    <strong>{isolated(item.h.m.senderName)}</strong> · {roomName(item.h.roomId)}
                    {item.h.threadRoot ? " · dans un fil" : ""}
                  </span>
                  <span className="switch-msg-body ellipsis">
                    <Marked text={snippet(quotePreview(shownText(item.h.m)), text)} query={text} />
                  </span>
                </span>
                <span className="switch-team">
                  {new Date(item.h.m.ts).toLocaleDateString("fr-FR", { day: "numeric", month: "short" })}
                </span>
              </button>
            ) : item.kind === "team" ? (
              <button
                key={`team:${item.t.id}`}
                id={`switch-${i}`}
                data-index={i}
                type="button"
                role="option"
                tabIndex={-1}
                aria-selected={i === index}
                className="switch-item"
                onMouseMove={() => setIndex(i)}
                onClick={() => pick(item)}
              >
                <Avatar id={item.t.id} name={item.t.name} size={20} avatar={item.t.avatar} />
                <span className="ellipsis" style={{ flex: 1 }}>
                  {item.t.name}
                </span>
                <span className="switch-team">Équipe</span>
              </button>
            ) : item.kind === "link" ? (
              <button
                key="link"
                id={`switch-${i}`}
                data-index={i}
                type="button"
                role="option"
                tabIndex={-1}
                aria-selected={i === index}
                className="switch-item"
                onMouseMove={() => setIndex(i)}
                onClick={() => pick(item)}
              >
                <IconExternal />
                <span className="ellipsis" style={{ flex: 1 }}>
                  Canal dont vous n’êtes pas membre
                </span>
                <span className="switch-team">Ouvrir dans Tchap</span>
              </button>
            ) : item.kind === "channel" ? (
              <button
                key={item.c.id}
                id={`switch-${i}`}
                data-index={i}
                type="button"
                role="option"
                tabIndex={-1}
                aria-selected={i === index}
                className={`switch-item${item.c.unread || item.c.mentions ? " unread" : ""}`}
                onMouseMove={() => setIndex(i)}
                onClick={() => pick(item)}
              >
                <ChannelIcon channel={item.c} />
                <span className="ellipsis" style={{ flex: 1 }}>
                  {channelTitle(item.c)}
                </span>
                {item.c.mentions > 0 && <span className="badge">{item.c.mentions}</span>}
                <span className="switch-team">{teamLabel(getState(), item.c)}</span>
              </button>
            ) : (
              <button
                key={`person:${item.p.userId}`}
                id={`switch-${i}`}
                data-index={i}
                type="button"
                role="option"
                tabIndex={-1}
                aria-selected={i === index}
                className="switch-item"
                onMouseMove={() => setIndex(i)}
                onClick={() => pick(item)}
              >
                <Avatar id={item.p.userId ?? item.p.name} name={item.p.name} size={20} avatar={item.p.avatar} />
                <span className="ellipsis" style={{ flex: 1 }}>
                  {item.p.name}
                </span>
                {item.p.external && (
                  <span className="ext-tag" title="Externe">
                    EXT
                  </span>
                )}
                <span className="switch-team">Écrire</span>
              </button>
            ),
          ])}
          {lookingUp && people.searching && <p className="switch-note">Recherche dans l’annuaire Tchap…</p>}
          {lookingUp && !people.searching && people.error && <NoMatch className="switch-note">{people.error}</NoMatch>}
          {items.length === 0 && !(lookingUp && people.searching) && <NoMatch>Aucun résultat.</NoMatch>}
        </div>
        <div className="switch-foot">Flèches pour naviguer · Entrée pour ouvrir · Échap pour fermer</div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- parcourir

/** L’étiquette du filtre de « Parcourir les canaux », pour le lecteur d’écran et l’infobulle (#1471). */
const FILTRE_CANAUX = "Filtrer les canaux";

export function BrowseDialog() {
  const teamId = useStore((s) => s.teamId);
  const team = useStore((s) => railTeams(s.teams, s.channels).find((t) => t.id === s.teamId)?.name ?? "");
  const [items, setItems] = useState<BrowseItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const isSpace = teamId !== OTHER_TEAM;

  useEffect(() => {
    if (!isSpace) return;
    let live = true;
    browseTeam(teamId)
      .then((list) => live && setItems(list))
      .catch((e) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
  }, [teamId, isSpace]);

  const shown = useMemo(() => {
    const q = fold(query.trim());
    return (items ?? [])
      .filter((b) => !q || fold(`${b.name} ${b.topic}`).includes(q))
      .sort((a, b) => Number(a.kind === "space") - Number(b.kind === "space") || a.name.localeCompare(b.name, "fr"));
  }, [items, query]);

  const join = async (b: BrowseItem) => {
    setBusy(b.id);
    if (await joinChannel(b.id, b.via)) closeModal();
    setBusy(null);
  };

  return (
    <Overlay label="Parcourir les canaux" top={72}>
      <div className="dialog dialog-wide">
        <DialogHead
          title="Parcourir les canaux"
          sub={isSpace ? sentence`${team} · canaux ouverts à toute l’équipe` : "Salons hors espace"}
        />
        {isSpace ? (
          <>
            <div style={{ padding: "0 20px 12px" }}>
              <label htmlFor="browse" className="sr-only">
                {FILTRE_CANAUX}
              </label>
              <input
                id="browse"
                className="field"
                type="search"
                value={query}
                autoFocus
                autoComplete="off"
                // L’étiquette est masquée et le texte indicatif s’efface à la saisie : le title
                // la reprend, au survol (RGAA 11.1.3, #1471).
                title={FILTRE_CANAUX}
                placeholder="Filtrer par nom ou par objet"
                onChange={(e) => setQuery(e.target.value)}
              />
            </div>
            <div className="browse-list">
              {!items && !error && (
                <div className="history-status">
                  <div className="spinner" style={{ margin: "8px auto" }} />
                </div>
              )}
              {error && <p className="empty" role="alert">Impossible de lire l’espace : {error}</p>}
              {shown.map((b) => (
                <div className="browse-row" key={b.id}>
                  <span className="browse-icon" aria-hidden="true">
                    {b.kind === "space" ? <IconGrid /> : b.kind === "team" ? <IconHash /> : <IconLock />}
                    <AvatarImage avatar={b.avatar} />
                  </span>
                  <div className="grow">
                    <div className="full-text" style={{ fontWeight: 700 }}>
                      {isolated(b.name)}
                      {b.kind === "space" && <span className="msg-time"> · sous-espace</span>}
                    </div>
                    <div className="browse-info full-text">
                      {plural(b.memberCount, "membre", "membres")}
                      {b.topic ? sentence` · ${b.topic}` : ""}
                    </div>
                  </div>
                  {b.joined ? (
                    <button type="button" className="btn btn-secondary btn-sm" onClick={() => void openChannel(b.id, true)}>
                      Ouvrir
                    </button>
                  ) : b.kind === "invite" ? (
                    <span className="msg-time">Sur invitation</span>
                  ) : (
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      disabled={busy === b.id}
                      onClick={() => void join(b)}
                    >
                      {busy === b.id ? "…" : "Rejoindre"}
                    </button>
                  )}
                </div>
              ))}
              {items && shown.length === 0 && <NoMatch>Aucun canal ne correspond.</NoMatch>}
            </div>
          </>
        ) : (
          <p className="empty" style={{ padding: "0 20px 12px" }}>
            Ces salons ne sont rangés dans aucun espace Tchap : il n’y a rien à parcourir ici. Utilisez « Aller à… » ou
            demandez une invitation.
          </p>
        )}
        <div className="dialog-foot">
          <span className="grow">Les canaux sur invitation n’apparaissent pas ici.</span>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- nom saisi (#437)

/** Un nom saisi, mais sans caractère visible : refusé (#437). Vide, le champ obligatoire suffit. */
const invisibleName = (name: string) => name !== "" && !hasVisibleText(name);

/** Attributs du champ de nom : invalide, et relié au message qui dit pourquoi. */
const nameFieldError = (name: string, errorId: string) =>
  invisibleName(name) ? { "aria-invalid": true as const, "aria-describedby": errorId } : {};

/** Le message sous le champ, annoncé dès qu’il paraît. */
function InvisibleNameError({ id, name }: { id: string; name: string }) {
  if (!invisibleName(name)) return null;
  return (
    <p id={id} className="row-error" role="alert">
      Ce nom ne contient aucun caractère visible. Écrivez au moins une lettre, un chiffre ou un emoji.
    </p>
  );
}

// ---------------------------------------------------------------- nouveau canal

export function CreateChannelDialog() {
  const teamId = useStore((s) => s.teamId);
  const team = useStore((s) => railTeams(s.teams, s.channels).find((t) => t.id === s.teamId)?.name ?? "");
  // Sur Tchap, seuls les administrateurs d’un espace peuvent y ranger un canal.
  const allowed = useStore((s) => s.teams.find((t) => t.id === s.teamId)?.canAddChannels ?? true);
  const inTeam = teamId !== "" && teamId !== OTHER_TEAM;
  const [name, setName] = useState("");
  const [topic, setTopic] = useState("");
  const [choice, setChoice] = useState<NewChannel["access"]>("team");
  const [external, setExternal] = useState(false);
  const other = useStore(onOtherServer);
  // Un forum n’existe que sur Tchap (#1750) ; un canal d’équipe, que dans une équipe.
  const access = (choice === "team" && !inTeam) || (choice === "forum" && other) ? "invite" : choice;
  const forum = access === "forum";
  const closed = useStore((s) => (s.session.kind === "ready" ? closedForumsOf(s.session.userId) : undefined));
  const [busy, setBusy] = useState(false);
  const available = canCreateChannels();
  const ready = hasVisibleText(name) && available && allowed && !busy;

  const submit = async () => {
    if (!ready) return;
    setBusy(true);
    await createChannel({
      teamId: inTeam ? teamId : null,
      name: name.trim(),
      topic: topic.trim(),
      access,
      external: external && !forum,
    });
    setBusy(false);
  };

  return (
    <Overlay label="Nouveau canal" top={56}>
      <div className="dialog">
        <DialogHead title="Nouveau canal" sub={inTeam ? sentence`Dans l’équipe ${team}` : "Hors équipe"} />
        <form
          className="dialog-body"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          {!available && (
            <div className="note warn">
              <IconAlert />
              <span>La création de canaux n’est pas disponible ici. Créez le canal depuis Tchap : il apparaîtra ici.</span>
            </div>
          )}
          {available && !allowed && (
            <div className="note warn">
              <IconAlert />
              <span>
                Seuls les administrateurs de l’équipe {isolated(team)} peuvent y ajouter un canal. Demandez-leur de le
                créer ou de vous donner ce droit.
              </span>
            </div>
          )}
          <div>
            <label htmlFor="cname" className="label">
              Nom
            </label>
            <input
              id="cname"
              required
              className="field"
              value={name}
              autoFocus
              autoComplete="off"
              maxLength={100}
              placeholder="ex. : Projet Atlas"
              onChange={(e) => setName(e.target.value)}
              {...nameFieldError(name, "cname-error")}
            />
            <InvisibleNameError id="cname-error" name={name} />
          </div>
          <div>
            <label htmlFor="cpurpose" className="label">
              Objet <small>(facultatif)</small>
            </label>
            <input
              id="cpurpose"
              className="field"
              value={topic}
              autoComplete="off"
              placeholder="À quoi sert ce canal ?"
              onChange={(e) => setTopic(e.target.value)}
            />
          </div>
          {inTeam || !other ? (
            <fieldset style={{ margin: 0, padding: 0, border: "none", display: "flex", flexDirection: "column", gap: 8 }}>
              <legend className="label" style={{ padding: 0 }}>
                Qui peut le rejoindre ?
              </legend>
              {inTeam && (
                <label className={`choice${access === "team" ? " on" : ""}`}>
                  <input type="radio" name="access" checked={access === "team"} onChange={() => setChoice("team")} />
                  <span>
                    <span className="choice-title">Toute l’équipe</span>
                    <span className="choice-desc">
                      Visible dans « Parcourir les canaux ». Les membres de {isolated(team || "l’équipe")} le rejoignent
                      en un clic, sans invitation.
                    </span>
                  </span>
                </label>
              )}
              <label className={`choice${access === "invite" ? " on" : ""}`}>
                <input type="radio" name="access" checked={access === "invite"} onChange={() => setChoice("invite")} />
                <span>
                  <span className="choice-title">Sur invitation</span>
                  <span className="choice-desc">
                    {inTeam ? "Invisible pour les autres membres : vous" : "Vous"} y invitez ensuite qui vous voulez.
                  </span>
                </span>
              </label>
              {!other && (
                <label className={`choice${forum ? " on" : ""}`}>
                  <input type="radio" name="access" checked={forum} onChange={() => setChoice("forum")} />
                  <span>
                    <span className="choice-title">Forum</span>
                    <span className="choice-desc">
                      {closed
                        ? sentence`Les agents du serveur ${closed} peuvent le trouver et le rejoindre sans invitation. Ceux des autres serveurs de Tchap ne pourront jamais le rejoindre.`
                        : "Tous les agents de Tchap peuvent le trouver et le rejoindre sans invitation."}{" "}
                      Il n’est pas chiffré.
                    </span>
                  </span>
                </label>
              )}
            </fieldset>
          ) : (
            <p className="field-hint" style={{ margin: 0 }}>
              Hors équipe, un canal est toujours sur invitation.
            </p>
          )}
          {!other && !forum && (
            <label className="choice" style={{ border: "none", padding: 0 }}>
              <input type="checkbox" checked={external} onChange={(e) => setExternal(e.target.checked)} />
              <span>
                <span className="choice-title">Autoriser les invités externes</span>
                <span className="choice-desc">
                  Prestataires et partenaires, invités nommément. Les messages restent chiffrés. Ce choix est définitif :
                  Tchap ne permet pas de refermer ensuite le canal aux externes.
                </span>
              </span>
            </label>
          )}
          {forum ? (
            <div className="note warn">
              <IconAlert />
              <span>
                Son nom et son objet sont publics dès la création. N’y écrivez rien de confidentiel : les nouveaux
                membres voient tous les messages, même anciens. Les externes n’y ont pas accès.
              </span>
            </div>
          ) : (
            <div className="note">
              <IconLock size={14} />
              <span>Chiffré de bout en bout. Les nouveaux membres voient les messages publiés à partir de leur arrivée.</span>
            </div>
          )}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Annuler
            </button>
            <button type="submit" className="btn btn-primary" disabled={!ready}>
              {busy ? "Création…" : forum ? "Créer le forum" : "Créer le canal"}
            </button>
          </div>
        </form>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- inviter

/** Hors Tchap (#1179), pas de recherche par adresse e-mail. */
const peopleField = (other: boolean) => (other ? "Nom ou identifiant" : "Nom ou adresse e-mail");

/**
 * « Aucun résultat » et autres phrases d’une liste vide : montrées, et dites aux lecteurs
 * d’écran (RGAA 7.5, #1462). Une région `status` ajoutée avec son texte n’est pas toujours lue :
 * la phrase passe par celle de l’app, déjà en place.
 */
function NoMatch({ className = "empty", children }: { className?: string; children: string }) {
  useEffect(() => announce(children), [children]);
  return <p className={className}>{children}</p>;
}

const nobodyFound = (other: boolean) =>
  other
    ? "Personne ne correspond. Essayez avec son identifiant (@nom:serveur)."
    : "Personne ne correspond dans l’annuaire Tchap. Essayez avec son adresse e-mail.";

const personKey = (p: Person) => p.userId ?? `email:${p.email}`;

/**
 * Les personnes trouvées (#1582) : celles que l’on connaît, tout de suite, puis l’annuaire dessous
 * quand il répond. Le premier titre est là dès la première personne connue : ajouté avec l’annuaire,
 * il ferait descendre la liste. En panne, l’annuaire laisse les personnes connues affichées.
 */
function FoundPeople({ people, children }: { people: ReturnType<typeof usePeople>; children: (p: Person) => ReactNode }) {
  const { known, directory, searching, error, nobody } = people;
  const other = useStore(onOtherServer);
  const knownId = useId();
  const directoryId = useId();
  const both = known.length > 0 && directory.length > 0;
  return (
    <>
      {known.length > 0 && (
        <div role="group" aria-labelledby={knownId}>
          <div className="browse-label" id={knownId}>
            {KNOWN_PEOPLE}
          </div>
          {known.map(children)}
        </div>
      )}
      {error && (
        <p className="empty" role="alert">
          {error}
        </p>
      )}
      {nobody && <NoMatch>{nobodyFound(other)}</NoMatch>}
      {directory.length > 0 && (
        <div role={both ? "group" : undefined} aria-labelledby={both ? directoryId : undefined}>
          {both && (
            <div className="browse-label" id={directoryId}>
              {DIRECTORY_PEOPLE}
            </div>
          )}
          {directory.map(children)}
        </div>
      )}
      {searching && (
        <div className="history-status">
          <div className="spinner" style={{ margin: "8px auto" }} />
        </div>
      )}
    </>
  );
}

export function InviteDialog() {
  const roomId = useStore((s) => s.modalRoom ?? s.channelId);
  const isTeam = useStore((s) => s.teams.some((t) => t.id === (s.modalRoom ?? s.channelId)));
  const team = useStore((s) => s.teams.find((t) => t.id === (s.modalRoom ?? s.channelId)));
  const channel = useStore((s) => channelById(s, s.modalRoom ?? s.channelId));
  const sub = team ? sentence`Dans l’équipe ${team.name}` : channel ? sentence`Dans ${channelName(channel)}` : "";
  const place = isTeam ? "cette équipe" : "ce canal";
  const other = useStore(onOtherServer);
  const [info, setInfo] = useState<Members | null>(null);
  const [query, setQuery] = useState("");
  // Sans rien taper : les personnes connues que l’on peut inviter ici (#1582).
  const suggest = useMemo(() => {
    if (!info?.canInvite) return undefined;
    const here = new Set(info.members.map((m) => m.userId));
    return (p: Person) => !!p.userId && !here.has(p.userId) && (info.externalAllowed || !p.external);
  }, [info]);
  const people = usePeople(query, { suggest });
  // Par personne : "busy", "done" ou le message d’erreur de Tchap.
  const [rows, setRows] = useState<Record<string, string>>({});
  const [opening, setOpening] = useState<"idle" | "confirm" | "busy">("idle");

  useEffect(() => {
    if (!roomId) return;
    let alive = true;
    loadMembers(roomId).then(
      (members) => alive && setInfo(members),
      () => {},
    );
    return () => {
      alive = false;
    };
  }, [roomId]);

  const known = new Map((info?.members ?? []).map((m) => [m.userId, m]));
  const closedToExternals = (p: Person) => p.external && !(info?.externalAllowed ?? false);
  // Une seule explication, juste avant la première personne concernée : au-dessus de la liste, elle
  // ferait descendre les personnes déjà affichées quand l’annuaire apporte un externe (#1582).
  const firstBlocked = [...people.known, ...people.directory].find(closedToExternals);

  const invite = async (p: Person) => {
    if (!roomId) return;
    const key = personKey(p);
    setRows((r) => ({ ...r, [key]: "busy" }));
    const failure = await invitePerson(roomId, p);
    setRows((r) => ({ ...r, [key]: failure ?? "done" }));
  };

  const openExternals = async () => {
    if (!roomId) return;
    if (opening !== "confirm") {
      setOpening("confirm");
      return;
    }
    setOpening("busy");
    if (await openToExternals(roomId)) setInfo((i) => i && { ...i, externalAllowed: true, canOpenToExternals: false });
    setOpening("idle");
  };

  const closedNote = (
    <div className="note warn" style={{ margin: "12px 20px" }}>
      <IconAlert />
      <span>
        {isTeam ? "Cette équipe est fermée" : "Ce canal est fermé"} aux externes.{" "}
        {info?.canOpenToExternals
          ? `Vous pouvez l’ouvrir, mais c’est définitif : Tchap ne permet pas de ${isTeam ? "la" : "le"} refermer ensuite.`
          : `Seul un administrateur de ${place} peut l’ouvrir aux externes.`}
        {info?.canOpenToExternals && (
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            style={{ display: "block", marginTop: 8 }}
            disabled={opening === "busy"}
            onClick={() => void openExternals()}
          >
            {opening === "busy"
              ? "…"
              : opening === "confirm"
                ? "Confirmer : ouvrir définitivement"
                : `Ouvrir ${isTeam ? "l’équipe" : "le canal"} aux externes`}
          </button>
        )}
      </span>
    </div>
  );

  return (
    <Overlay label="Inviter des personnes" top={72}>
      <div className="dialog dialog-wide">
        <DialogHead title="Inviter des personnes" sub={sub} />
        <div style={{ padding: "0 20px 12px" }}>
          <label htmlFor="invite-q" className="sr-only">
            {peopleField(other)}
          </label>
          <input
            id="invite-q"
            className="field"
            type="search"
            value={query}
            autoFocus
            autoComplete="off"
            // L’étiquette est masquée et le texte indicatif s’efface à la saisie : le title
            // la reprend, au survol (RGAA 11.1.3, #1471).
            title={peopleField(other)}
            placeholder={peopleField(other)}
            onChange={(e) => setQuery(e.target.value)}
          />
          <p className="field-hint" style={{ margin: "6px 0 0" }}>
            {other
              ? "Cherchez une personne par son nom, ou saisissez son identifiant (@nom:serveur)."
              : "Cherchez un agent par son nom, ou saisissez une adresse e-mail. Une personne sans compte Tchap reçoit l’invitation par e-mail."}
          </p>
        </div>
        {info && !info.canInvite && (
          <div className="note warn" style={{ margin: "0 20px 12px" }}>
            <IconAlert />
            <span>Seuls les modérateurs et les administrateurs de {place} peuvent y inviter des personnes.</span>
          </div>
        )}
        <div className="browse-list">
          <FoundPeople people={people}>
            {(p) => {
              const key = personKey(p);
              const state = rows[key];
              const member = p.userId ? known.get(p.userId) : undefined;
              return (
                <Fragment key={key}>
                  {p === firstBlocked && closedNote}
                  <PersonRow
                    p={p}
                    noAccount="Pas encore de compte Tchap : l’invitation partira par e-mail"
                    error={state && state !== "busy" && state !== "done" ? state : null}
                  >
                    {member ? (
                      <span className="msg-time">{member.invited ? "Déjà invité" : "Déjà membre"}</span>
                    ) : state === "done" ? (
                      <span className="msg-time">{p.userId ? "Invité ✓" : "E-mail envoyé ✓"}</span>
                    ) : closedToExternals(p) ? (
                      <span className="msg-time">Fermé aux externes</span>
                    ) : (
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        disabled={state === "busy" || !info?.canInvite}
                        onClick={() => void invite(p)}
                      >
                        {state === "busy" ? "…" : "Inviter"}
                      </button>
                    )}
                  </PersonRow>
                </Fragment>
              );
            }}
          </FoundPeople>
        </div>
        <div className="dialog-foot">
          <span className="grow">
            {info?.externalAllowed
              ? `${isTeam ? "Équipe ouverte" : "Canal ouvert"} aux externes.`
              : other
                ? ""
                : "Les règles d’accès de Tchap s’appliquent."}
          </span>
          <button type="button" className="btn btn-secondary" onClick={closeModal}>
            Terminé
          </button>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- paramètres

/** Nom et description d’une équipe (ou d’un canal), modifiables par ses administrateurs. */
export function RoomSettingsDialog() {
  const roomId = useStore((s) => s.modalRoom ?? s.channelId);
  const isTeam = useStore((s) => s.teams.some((t) => t.id === (s.modalRoom ?? s.channelId)));
  const [settings, setSettings] = useState<RoomSettings | null>(null);
  const [name, setName] = useState("");
  const [topic, setTopic] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!roomId) return;
    let alive = true;
    loadRoomSettings(roomId).then(
      (loaded) => {
        if (!alive) return;
        setSettings(loaded);
        setName(loaded.name);
        setTopic(loaded.topic);
      },
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [roomId]);

  const ofWhat = isTeam ? "de l’équipe" : "du canal";
  const changed = !!settings && (name.trim() !== settings.name || topic.trim() !== settings.topic);
  const ready = changed && hasVisibleText(name) && !busy;
  const readOnly = !!settings && !settings.canEditName && !settings.canEditTopic;

  const submit = async () => {
    if (!roomId || !ready) return;
    setBusy(true);
    setError(null);
    const failure = await saveRoomSettings(roomId, name, topic);
    setBusy(false);
    if (failure) setError(failure);
    else closeModal();
  };

  return (
    <Overlay label={isTeam ? "Paramètres de l’équipe" : "Paramètres du canal"} top={56}>
      <div className="dialog">
        <DialogHead title={isTeam ? "Paramètres de l’équipe" : "Paramètres du canal"} sub={settings?.name ?? ""} />
        <form
          className="dialog-body"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          {readOnly && (
            <div className="note warn">
              <IconAlert />
              <span>Seuls les administrateurs {ofWhat} peuvent changer son nom et sa description.</span>
            </div>
          )}
          <div>
            <label htmlFor="sname" className="label">
              Nom
            </label>
            <input
              id="sname"
              required
              className="field"
              value={name}
              maxLength={100}
              autoComplete="off"
              readOnly={!settings?.canEditName}
              onChange={(e) => setName(e.target.value)}
              {...nameFieldError(settings?.canEditName ? name : "", "sname-error")}
            />
            {/* Nom venu d’un autre compte, qu’on ne peut pas changer : rien à demander. */}
            <InvisibleNameError id="sname-error" name={settings?.canEditName ? name : ""} />
          </div>
          <div>
            <label htmlFor="stopic" className="label">
              Description <small>(facultatif)</small>
            </label>
            <textarea
              id="stopic"
              className="field field-area"
              rows={3}
              value={topic}
              readOnly={!settings?.canEditTopic}
              placeholder={isTeam ? "À quoi sert cette équipe ?" : "À quoi sert ce canal ?"}
              onChange={(e) => setTopic(e.target.value)}
            />
          </div>
          {error && <p className="row-error" role="alert">{error}</p>}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Annuler
            </button>
            <button type="submit" className="btn btn-primary" disabled={!ready}>
              {busy ? "Enregistrement…" : "Enregistrer"}
            </button>
          </div>
        </form>
      </div>
    </Overlay>
  );
}

const THEMES: { id: ThemeChoice; name: string }[] = [
  { id: "system", name: "Système" },
  { id: "light", name: "Clair" },
  { id: "dark", name: "Sombre" },
];

/** Apparence : thème clair, sombre ou celui du système, propre à cet appareil. */
export function AppearanceDialog() {
  const [choice, setChoice] = useState(themeChoice);
  const [contrast, setContrast] = useState(contrastChoice);
  const emoticons = useStore((s) => s.emoticons);
  const linkPreviews = useStore((s) => s.linkPreviews);
  const sendTyping = useStore((s) => s.sendTyping);
  const sendWithModifier = useStore((s) => s.sendWithModifier);
  const unreadFirst = useStore((s) => s.unreadFirst);
  const compact = useStore((s) => s.compact);
  const centered = useStore((s) => s.centered);
  const foldImages = useStore((s) => s.foldImages);
  const nameColors = useStore((s) => s.nameColors);
  const pick = (next: ThemeChoice) => {
    setChoice(next);
    setThemeChoice(next);
  };
  const pickContrast = (next: ContrastChoice) => {
    setContrast(next);
    setContrastChoice(next);
  };
  return (
    <Overlay label="Apparence" top={56}>
      <div className="dialog">
        <DialogHead title="Apparence" sub={IS_MOBILE ? "Sur ce téléphone" : "Sur cet ordinateur"} />
        <div className="dialog-body">
          <div className="theme-options" role="radiogroup" aria-label="Thème">
            {THEMES.map((t) => (
              <label key={t.id} className={`theme-option${choice === t.id ? " on" : ""}`}>
                <span className={`theme-preview ${t.id}`} aria-hidden="true">
                  <span className="tp-rail" />
                  <span className="tp-side" />
                  <span className="tp-main">
                    <span />
                    <span />
                    <span />
                  </span>
                </span>
                <span className="theme-option-name">
                  <input type="radio" name="theme" checked={choice === t.id} onChange={() => pick(t.id)} />
                  {t.name}
                </span>
              </label>
            ))}
          </div>
          <p className="field-hint" style={{ margin: 0 }}>
            « Système » suit le réglage clair ou sombre {IS_MOBILE ? "du téléphone" : IS_MAC ? "de macOS" : "de Windows"},
            y compris quand il change au fil de la journée.
          </p>
          <fieldset className="choice-group">
            <legend className="label">Contraste</legend>
            <label className={`choice${contrast === "system" ? " on" : ""}`}>
              <input type="radio" name="contraste" checked={contrast === "system"} onChange={() => pickContrast("system")} />
              <span>
                <span className="choice-title">Système</span>
                <span className="choice-desc">
                  Suit le réglage de contraste {IS_MOBILE ? "du téléphone" : IS_MAC ? "de macOS" : "de l’ordinateur"}.
                </span>
              </span>
            </label>
            <label className={`choice${contrast === "more" ? " on" : ""}`}>
              <input type="radio" name="contraste" checked={contrast === "more"} onChange={() => pickContrast("more")} />
              <span>
                <span className="choice-title">Renforcé</span>
                <span className="choice-desc">
                  Textes, traits et bords plus marqués, dans Alpaga seulement, en clair comme en sombre.
                </span>
              </span>
            </label>
          </fieldset>
          {!IS_MOBILE && (
            <fieldset className="choice-group">
              <legend className="label">Densité des messages</legend>
              <label className={`choice${compact ? "" : " on"}`}>
                <input type="radio" name="densite" checked={!compact} onChange={() => setCompact(false)} />
                <span>
                  <span className="choice-title">Standard</span>
                  <span className="choice-desc">L’avatar de l’auteur, son nom au-dessus du message.</span>
                </span>
              </label>
              <label className={`choice${compact ? " on" : ""}`}>
                <input type="radio" name="densite" checked={compact} onChange={() => setCompact(true)} />
                <span>
                  <span className="choice-title">Compact</span>
                  <span className="choice-desc">
                    Une ligne par message, l’heure au début : plus de messages à l’écran.
                  </span>
                </span>
              </label>
            </fieldset>
          )}
          {!IS_MOBILE && (
            <fieldset className="choice-group">
              <legend className="label">Largeur de la conversation</legend>
              <label className={`choice${centered ? "" : " on"}`}>
                <input type="radio" name="largeur" checked={!centered} onChange={() => setCentered(false)} />
                <span>
                  <span className="choice-title">Pleine largeur</span>
                  <span className="choice-desc">Les messages occupent toute la largeur de la fenêtre.</span>
                </span>
              </label>
              <label className={`choice${centered ? " on" : ""}`}>
                <input type="radio" name="largeur" checked={centered} onChange={() => setCentered(true)} />
                <span>
                  <span className="choice-title">Centrée</span>
                  <span className="choice-desc">
                    Une colonne au milieu, aux lignes plus courtes : plus facile à lire sur un grand écran.
                  </span>
                </span>
              </label>
            </fieldset>
          )}
          {!IS_MOBILE && !isNarrow() && <SideWidthSetting />}
          {!IS_MOBILE && (
            <label className={`choice${foldImages ? " on" : ""}`}>
              <input type="checkbox" checked={foldImages} onChange={(e) => setFoldImages(e.target.checked)} />
              <span>
                <span className="choice-title">Replier les images</span>
                <span className="choice-desc">
                  Dans une conversation, une image ne montre que son nom et sa taille. La flèche à côté l’affiche.
                </span>
              </span>
            </label>
          )}
          <label className={`choice${nameColors ? " on" : ""}`}>
            <input type="checkbox" checked={nameColors} onChange={(e) => setNameColors(e.target.checked)} />
            <span>
              <span className="choice-title">Noms en couleur</span>
              <span className="choice-desc">
                Le nom de chaque auteur prend la couleur de son avatar : on suit mieux qui parle.
              </span>
            </span>
          </label>
          <label className={`choice${emoticons ? " on" : ""}`}>
            <input type="checkbox" checked={emoticons} onChange={(e) => setEmoticons(e.target.checked)} />
            <span>
              <span className="choice-title">Transformer les émoticônes en emojis</span>
              <span className="choice-desc">
                <kbd>:)</kbd> devient 🙂 dès l’espace qui suit. De même <kbd>:(</kbd> <kbd>;)</kbd> <kbd>:D</kbd>{" "}
                <kbd>:P</kbd> <kbd>8)</kbd> <kbd>{"<3"}</kbd> et <kbd>:'(</kbd>. Pour garder le texte tapé, effacez juste
                après.
              </span>
            </span>
          </label>
          <label className={`choice${linkPreviews ? " on" : ""}`}>
            <input type="checkbox" checked={linkPreviews} onChange={(e) => setLinkPreviews(e.target.checked)} />
            <span>
              <span className="choice-title">Aperçus de liens</span>
              <span className="choice-desc">
                Quand vous écrivez un lien, Alpaga lit la page pour joindre son titre et sa description au message.
                Les destinataires voient l’aperçu sans contacter le site. Coupés, Alpaga ne lit aucune page.
              </span>
            </span>
          </label>
          {!IS_MOBILE && (
            <label className={`choice${sendWithModifier ? " on" : ""}`}>
              <input
                type="checkbox"
                checked={sendWithModifier}
                onChange={(e) => setSendWithModifier(e.target.checked)}
              />
              <span>
                <span className="choice-title">Envoyer avec {IS_MAC ? "⌘" : "Ctrl"} + Entrée</span>
                <span className="choice-desc">
                  Entrée passe à la ligne, pour écrire de longs messages sans les envoyer trop tôt. Sinon, Entrée
                  envoie et Maj + Entrée passe à la ligne.
                </span>
              </span>
            </label>
          )}
          <label className={`choice${unreadFirst ? " on" : ""}`}>
            <input type="checkbox" checked={unreadFirst} onChange={(e) => setUnreadFirst(e.target.checked)} />
            <span>
              <span className="choice-title">Regrouper les non-lus en tête</span>
              <span className="choice-desc">
                Les canaux et conversations non lus de l’équipe passent dans une section « Non lus », en haut
                de la liste, mentions en premier. Lus, ils retrouvent leur section. Les sections de Tchap ne changent pas.
              </span>
            </span>
          </label>
          <label className={`choice${sendTyping ? " on" : ""}`}>
            <input type="checkbox" checked={sendTyping} onChange={(e) => setSendTyping(e.target.checked)} />
            <span>
              <span className="choice-title">Signaler quand j’écris</span>
              <span className="choice-desc">
                Les membres du canal voient « … écrit… » pendant que vous écrivez, comme dans Tchap, mais pas ce que vous
                écrivez. Coupé, Alpaga ne le signale plus ; vous voyez toujours qui écrit chez les autres.
              </span>
            </span>
          </label>
          {!IS_MOBILE && <LaunchAtLogin />}
          {!IS_MOBILE && isTauri() && <CasesOnglets />}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-primary" onClick={closeModal}>
              Terminé
            </button>
          </div>
        </div>
      </div>
    </Overlay>
  );
}

/**
 * Mots-clés de notification (#785), comme dans les préférences de Mattermost et d’Element : un
 * message qui en contient un prévient comme une mention. Ce sont des règles du compte Tchap :
 * elles valent aussi dans Tchap, et sur les autres appareils.
 */
/** L’étiquette du champ d’ajout de mot-clé, pour le lecteur d’écran et l’infobulle (#1471). */
const NOUVEAU_MOT_CLE = "Nouveau mot-clé";

function NotifyKeywords() {
  const [keywords, setKeywords] = useState<string[] | null>(null);
  const [draft, setDraft] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const id = useId();

  useEffect(() => {
    let alive = true;
    loadNotifyKeywords().then(
      (loaded) => alive && setKeywords(loaded),
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, []);

  const run = (change: Promise<string[]>, done?: () => void) => {
    setBusy(true);
    setError(null);
    change
      .then(
        (list) => {
          setKeywords(list);
          done?.();
        },
        (e) => setError(errorText(e)),
      )
      .finally(() => {
        setBusy(false);
        // Le bouton « Retirer » a disparu avec sa ligne : le focus revient au champ.
        field.current?.focus();
      });
  };

  return (
    <fieldset style={{ margin: 0, padding: 0, border: "none", display: "flex", flexDirection: "column", gap: 8 }}>
      <legend className="label" style={{ padding: 0 }}>
        Mots-clés
      </legend>
      <p className="field-hint" id={`${id}-aide`} style={{ margin: 0 }}>
        Un message qui contient l’un de ces mots vous prévient, comme une mention. Ils sont enregistrés dans votre
        compte Tchap : ils valent aussi dans Tchap et sur vos autres appareils.
      </p>
      {keywords && keywords.length > 0 && (
        <ul
          aria-label="Mots-clés suivis"
          style={{ margin: 0, padding: 0, listStyle: "none", display: "flex", flexDirection: "column", gap: 4 }}
        >
          {keywords.map((keyword) => (
            <li key={keyword} style={{ display: "flex", alignItems: "center", gap: 8, minHeight: 32 }}>
              <span className="full-text grow">{keyword}</span>
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                disabled={busy}
                aria-label={`Retirer le mot-clé ${keyword}`}
                onClick={() => run(removeNotifyKeyword(keyword))}
              >
                Retirer
              </button>
            </li>
          ))}
        </ul>
      )}
      {keywords && keywords.length === 0 && (
        <p className="field-hint" style={{ margin: 0 }}>
          Aucun mot-clé pour l’instant.
        </p>
      )}
      <form
        style={{ display: "flex", gap: 8 }}
        onSubmit={(e) => {
          e.preventDefault();
          if (draft.trim()) run(addNotifyKeyword(draft), () => setDraft(""));
        }}
      >
        <label htmlFor={`${id}-mot`} className="sr-only">
          {NOUVEAU_MOT_CLE}
        </label>
        <input
          id={`${id}-mot`}
          ref={field}
          className="field"
          value={draft}
          maxLength={60}
          autoComplete="off"
          // L’étiquette est masquée et le texte indicatif s’efface à la saisie : le title
          // la reprend, au survol (RGAA 11.1.3, #1471).
          title={NOUVEAU_MOT_CLE}
          placeholder="ex. : astreinte"
          aria-describedby={`${id}-aide`}
          disabled={!keywords}
          onChange={(e) => setDraft(e.target.value)}
        />
        <button type="submit" className="btn btn-secondary" disabled={busy || !keywords || !draft.trim()}>
          Ajouter
        </button>
      </form>
      {error && (
        <p className="row-error" role="alert" style={{ margin: 0 }}>
          {error}
        </p>
      )}
    </fieldset>
  );
}

/**
 * « Ouvrir Alpaga à l’ouverture de session » (#778), décochée par défaut. L’état est celui
 * que le système a enregistré, relu à chaque ouverture du dialogue. La démo a la sienne (#895).
 */
function LaunchAtLogin() {
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    loadAutostart().then(
      (on) => live && setEnabled(on),
      () => live && setEnabled(false),
    );
    return () => {
      live = false;
    };
  }, []);
  const toggle = async (on: boolean) => {
    setEnabled(on);
    setError(null);
    try {
      await saveAutostart(on);
    } catch (e) {
      setEnabled(!on);
      setError(`Réglage non enregistré : ${errorText(e)}`);
    }
  };
  const on = enabled === true;
  return (
    <>
      <label className={`choice${on ? " on" : ""}`}>
        <input
          type="checkbox"
          checked={on}
          disabled={enabled === null}
          onChange={(e) => void toggle(e.target.checked)}
        />
        <span>
          <span className="choice-title">Ouvrir Alpaga à l’ouverture de session</span>
          <span className="choice-desc">
            Alpaga s’ouvre seul quand vous ouvrez votre session {IS_MAC ? "sur le Mac" : "sur l’ordinateur"}, fenêtre
            fermée, dans la barre {IS_MAC ? "des menus" : "des tâches"} : il vous prévient des nouveaux messages sans
            que vous ayez à le lancer.
          </span>
        </span>
      </label>
      {error && (
        <p className="row-error" role="alert" style={{ margin: 0 }}>
          {error}
        </p>
      )}
    </>
  );
}

/**
 * Le son des bannières, sous Linux (#993) : le volume, et le son joué, celui d’Alpaga ou
 * un fichier choisi. La page le joue : un bureau comme Cinnamon ne joue pas le son qu’une
 * bannière demande.
 */
function SoundSettings({
  prefs,
  disabled,
  change,
  replace,
}: {
  prefs: NotificationPrefs;
  disabled: boolean;
  change: (patch: Partial<NotificationPrefs>) => void;
  replace: (prefs: NotificationPrefs) => void;
}) {
  const picker = useRef<HTMLInputElement>(null);
  const choose = useRef<HTMLButtonElement>(null);
  const hint = useId();
  // L’erreur du son, sous ses boutons : visible là où l’on vient d’agir, et annoncée.
  const [problem, setProblem] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  // Un changement à la fois. Les boutons ne se désactivent pas pendant ce temps : un
  // bouton désactivé perd le focus, qui tomberait sur la page (RGAA 12.8).
  const busy = useRef(false);
  const run = async (action: () => Promise<NotificationPrefs>) => {
    if (busy.current) return;
    busy.current = true;
    setProblem(null);
    setChecking(true);
    try {
      replace(await action());
    } catch (e) {
      setProblem(errorText(e));
    } finally {
      busy.current = false;
      setChecking(false);
    }
  };
  // « Revenir au son d’Alpaga » part avec le son choisi : le focus passe à « Choisir un
  // son… », au lieu de tomber sur la page (RGAA 12.8).
  const returning = useRef(false);
  useLayoutEffect(() => {
    if (!returning.current || prefs.customSound) return;
    returning.current = false;
    if (focusIsLost()) choose.current?.focus();
  }, [prefs.customSound]);
  const pick = (file: File | undefined) => {
    // Le même fichier, choisi de nouveau, doit encore se voir.
    if (picker.current) picker.current.value = "";
    if (file) void run(() => chooseNotificationSound(file));
  };
  const listen = () => {
    setProblem(null);
    previewNotificationSound(prefs).catch((e) => {
      setProblem(`Le son ne se joue pas. ${errorText(e)}`);
      // Le moteur a pu oublier un son choisi dont le fichier a disparu : la fenêtre montre
      // alors le son qui sera joué, au lieu de l’ancien nom.
      loadNotificationPrefs().then(replace, (r) =>
        console.warn("réglages des notifications non relus\u00a0:", errorText(r)),
      );
    });
  };
  return (
    <div
      role="group"
      aria-label="Son des notifications"
      style={{ display: "flex", flexDirection: "column", gap: 8, padding: "0 12px 4px 40px", opacity: disabled ? 0.55 : 1 }}
    >
      <label style={{ display: "flex", alignItems: "center", gap: 10 }}>
        <span>Volume</span>
        <input
          type="range"
          min={0}
          max={100}
          step={5}
          value={prefs.volume}
          disabled={disabled}
          aria-valuetext={`${prefs.volume}\u00a0%`}
          style={{ flex: 1 }}
          onChange={(e) => change({ volume: Number(e.target.value) })}
        />
        <span aria-hidden="true" style={{ minWidth: "4ch", textAlign: "right" }}>
          {`${prefs.volume}\u00a0%`}
        </span>
      </label>
      <p style={{ margin: 0, overflowWrap: "anywhere" }}>
        Son{"\u00a0"}: <strong>{prefs.customSound?.name ?? "le son d’Alpaga"}</strong>
      </p>
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
        <button type="button" className="btn btn-secondary" disabled={disabled} onClick={listen}>
          Écouter
        </button>
        <button
          ref={choose}
          type="button"
          className="btn btn-secondary"
          disabled={disabled}
          aria-describedby={hint}
          onClick={() => picker.current?.click()}
        >
          Choisir un son…
        </button>
        {prefs.customSound && (
          <button
            type="button"
            className="btn btn-secondary"
            disabled={disabled}
            onClick={() => {
              returning.current = true;
              void run(resetNotificationSound);
            }}
          >
            Revenir au son d’Alpaga
          </button>
        )}
      </div>
      <input
        ref={picker}
        type="file"
        accept="audio/*"
        hidden
        aria-label="Fichier du son des notifications"
        onChange={(e) => pick(e.target.files?.[0])}
      />
      <p role="status" className="field-hint" style={{ margin: 0 }}>
        {checking ? "Vérification du son…" : ""}
      </p>
      {problem && (
        <p className="row-error" role="alert" style={{ margin: 0 }}>
          {problem}
        </p>
      )}
      <p id={hint} className="field-hint" style={{ margin: 0 }}>
        Un fichier MP3, OGG ou WAV de 2{"\u00a0"}Mo et 10{"\u00a0"}secondes au plus.
      </p>
    </div>
  );
}

/** « Me prévenir seulement à ces heures » (#1813) : les jours, et deux heures. */
function HoursSetting({
  hours,
  disabled,
  onChange,
}: {
  hours: NotifyHours;
  disabled: boolean;
  onChange: (hours: NotifyHours) => void;
}) {
  const id = useId();
  const toggle = (day: number) => {
    const days = hours.days.includes(day) ? hours.days.filter((d) => d !== day) : [...hours.days, day].sort((a, b) => a - b);
    // Il en reste toujours un : pour ne plus rien recevoir, la première case coupe tout.
    if (days.length) onChange({ ...hours, days });
  };
  const clock = (side: "from" | "to", label: string) => (
    <label>
      <span className="label">{label}</span>
      <input
        className="field"
        type="time"
        required
        autoComplete="off"
        value={hours[side]}
        // Vidée pendant la frappe : l’heure d’avant reste réglée.
        onChange={(e) => e.target.value && onChange({ ...hours, [side]: e.target.value })}
      />
    </label>
  );
  return (
    <>
      <label className={`choice plain${disabled ? " off" : ""}`}>
        <input
          type="checkbox"
          checked={hours.enabled}
          disabled={disabled}
          onChange={(e) => onChange({ ...hours, enabled: e.target.checked })}
        />
        <span>
          <span className="choice-title">Me prévenir seulement à ces heures</span>
          <span className="choice-desc">
            Le reste du temps, ni bannière ni son. Les pastilles et la liste des canaux restent à jour.
          </span>
        </span>
      </label>
      {hours.enabled && !disabled && (
        <div className="notify-hours">
          <fieldset aria-describedby={id}>
            <legend className="label">Jours</legend>
            {WEEK.map((name, index) => (
              <label key={name}>
                <input
                  type="checkbox"
                  checked={hours.days.includes(index + 1)}
                  onChange={() => toggle(index + 1)}
                />
                {name}
              </label>
            ))}
          </fieldset>
          <p className="field-hint" id={id}>
            Au moins un jour reste choisi.
          </p>
          <div className="notify-hours-range">
            {clock("from", "De")}
            {clock("to", "À")}
            {overnight(hours) && <span className="field-hint">le lendemain</span>}
          </div>
        </div>
      )}
    </>
  );
}

/** Notifications système : réglages propres à cet ordinateur, enregistrés aussitôt. */
export function NotificationsDialog() {
  const mode = useStore((s) => s.mode);
  const [prefs, setPrefs] = useState<NotificationPrefs | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tested, setTested] = useState(false);

  useEffect(() => {
    let alive = true;
    loadNotificationPrefs().then(
      (loaded) => alive && setPrefs(loaded),
      (e) => alive && setError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, []);

  const change = (patch: Partial<NotificationPrefs>) => {
    if (!prefs) return;
    const next = { ...prefs, ...patch };
    setPrefs(next);
    setTested(false);
    saveNotificationPrefs(next).catch((e) => setError(errorText(e)));
  };

  const test = () => {
    setError(null);
    sendTestNotification().then(
      () => {
        setTested(true);
        announce(mode === "demo" ? testedHint : `Notification envoyée. ${testedHint}`);
      },
      (e) => setError(errorText(e)),
    );
  };

  const off = !prefs?.enabled;
  const settingsPath = IS_MOBILE
    ? IS_ANDROID
      ? "Paramètres, Applications, puis Alpaga"
      : "Réglages, puis Notifications"
    : IS_MAC
      ? "Réglages Système, puis Notifications"
      : "Paramètres, Système, puis Notifications";
  const testedHint =
    mode === "demo"
      ? "En démo, aucune notification n’est envoyée."
      : `Rien ne s’affiche ? Autorisez Alpaga dans ${settingsPath}.`;
  return (
    <Overlay label="Notifications" top={56}>
      <div className="dialog">
        <DialogHead title="Notifications" sub={IS_MOBILE ? "Sur ce téléphone" : "Sur cet ordinateur"} />
        <div className="dialog-body">
          <label className={`choice${prefs?.enabled ? " on" : ""}`}>
            <input
              type="checkbox"
              checked={!!prefs?.enabled}
              disabled={!prefs}
              onChange={(e) => change({ enabled: e.target.checked })}
            />
            <span>
              <span className="choice-title">Me prévenir des messages qui me concernent</span>
              <span className="choice-desc">
                Messages privés, mentions et mots-clés{IS_MOBILE ? "" : ", même fenêtre fermée"}. Rien pour le canal que
                vous avez sous les yeux.
              </span>
            </span>
          </label>
          <label className={`choice plain${off ? " off" : ""}`}>
            <input
              type="checkbox"
              checked={!!prefs?.sound}
              disabled={off}
              onChange={(e) => {
                if (!e.target.checked) stopNotificationSound();
                change({ sound: e.target.checked });
              }}
            />
            <span className="choice-title">Jouer un son</span>
          </label>
          {/* Le son des bannières (#993) : sous Linux, la page le joue elle-même. */}
          {!IS_MOBILE && prefs?.ownSound && (
            <SoundSettings
              prefs={prefs}
              disabled={off || !prefs.sound}
              change={change}
              replace={(next) => {
                setPrefs(next);
                setTested(false);
              }}
            />
          )}
          <label className={`choice plain${off ? " off" : ""}`}>
            <input
              type="checkbox"
              checked={!!prefs?.preview}
              disabled={off}
              onChange={(e) => change({ preview: e.target.checked })}
            />
            <span>
              <span className="choice-title">Montrer le texte des messages</span>
              <span className="choice-desc">Sinon, seulement leur auteur : utile en réunion ou en partage d’écran.</span>
            </span>
          </label>
          {prefs && <HoursSetting hours={prefs.hours ?? DEFAULT_HOURS} disabled={off} onChange={(hours) => change({ hours })} />}
          {/* Pastille de l'icône (#358) : sur l'ordinateur, quand le moteur connaît ce réglage. */}
          {!IS_MOBILE && prefs && prefs.badge !== undefined && (
            <fieldset style={{ margin: 0, padding: 0, border: "none", display: "flex", flexDirection: "column", gap: 8 }}>
              <legend className="label" style={{ padding: 0 }}>
                Pastille de l’icône d’Alpaga
              </legend>
              <label className={`choice${prefs.badge === "all" ? " on" : ""}`}>
                <input type="radio" name="badge" checked={prefs.badge === "all"} onChange={() => change({ badge: "all" })} />
                <span>
                  <span className="choice-title">Tous les messages non lus</span>
                  <span className="choice-desc">
                    Le nombre des mentions et des messages privés, et un point pour les autres messages.
                  </span>
                </span>
              </label>
              <label className={`choice${prefs.badge === "mentions" ? " on" : ""}`}>
                <input
                  type="radio"
                  name="badge"
                  checked={prefs.badge === "mentions"}
                  onChange={() => change({ badge: "mentions" })}
                />
                <span>
                  <span className="choice-title">Mentions et messages privés seulement</span>
                  <span className="choice-desc">Les autres messages ne changent pas la pastille.</span>
                </span>
              </label>
              <p className="field-hint" style={{ margin: 0 }}>
                {IS_MAC
                  ? "Dans le Dock et la barre des menus."
                  : "Sur le bouton de la barre des tâches, et sur l’icône près de l’horloge."}
              </p>
            </fieldset>
          )}
          <NotifyKeywords />
          <div className="note">
            <span>
              Vos réglages Tchap s’appliquent aussi : un canal en sourdine reste silencieux, un canal réglé sur « Tous
              les messages » prévient à chaque message.
            </span>
          </div>
          {IS_MOBILE ? (
            <div className="note">
              <span>
                Sur téléphone, Alpaga prévient tant qu’il est ouvert ou vient de passer en arrière-plan : les
                notifications app fermée ne sont pas encore disponibles.
              </span>
            </div>
          ) : (
            <div className="note">
              <span>
                Fermer la fenêtre ne quitte pas Alpaga. Pour le quitter :{" "}
                {IS_MAC
                  ? "menu Alpaga, puis « Quitter Alpaga » (⌘Q)."
                  : "clic droit sur son icône près de l’horloge, puis « Quitter Alpaga »."}
              </span>
            </div>
          )}
          {error && (
            <p className="row-error" role="alert">
              {error}
            </p>
          )}
          {tested && (
            <p className="field-hint" style={{ margin: 0 }}>
              {testedHint}
            </p>
          )}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" disabled={off} onClick={test}>
              {tested ? "Notification envoyée ✓" : "Essayer une notification"}
            </button>
            <span className="grow" />
            <button type="button" className="btn btn-primary" onClick={closeModal}>
              Terminé
            </button>
          </div>
        </div>
      </div>
    </Overlay>
  );
}

/** Délai avant d’envoyer un niveau choisi aux flèches : on ne règle pas le canal à chaque pas. */
const NOTIFY_SETTLE_MS = 400;

/**
 * « Notifications de #canal » (#500) : le niveau du canal, expliqué. C’est un réglage du
 * compte, qui vaut sur tous les appareils et dans Tchap web ; la note du bas rappelle ce que
 * fait cet ordinateur, réglé pour tous les canaux dans la fenêtre « Notifications ». Chaque
 * choix part aussitôt, comme dans le menu du canal.
 */
export function ChannelNotificationsDialog() {
  const channel = useStore((s) => channelById(s, s.modalRoom ?? s.channelId));
  const [prefs, setPrefs] = useState<NotificationPrefs | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Niveau choisi aux flèches, pas encore envoyé.
  const [waiting, setWaiting] = useState<{ mode: NotifyMode | null } | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const flush = useRef<(() => void) | null>(null);
  const byKeyboard = useRef(false);

  useEffect(() => {
    let alive = true;
    // Sans réponse du moteur, la note garde son lien, sans dire l’état de l’ordinateur.
    loadNotificationPrefs().then(
      (loaded) => alive && setPrefs(loaded),
      () => undefined,
    );
    return () => {
      alive = false;
      // Fenêtre fermée pendant le délai : le dernier choix part quand même.
      flush.current?.();
    };
  }, []);

  if (!channel) return null;
  const direct = isDirect(channel);
  const title = notifyTitle(channel);
  const saved = channel.notify ?? null;
  const shown = waiting ? waiting.mode : saved;

  const send = (mode: NotifyMode | null) => {
    window.clearTimeout(timer.current);
    flush.current = null;
    setWaiting(null);
    if (mode === (channelById(getState(), channel.id)?.notify ?? null)) return;
    void setNotifyMode(channel.id, mode, true).then((refusal) => {
      if (refusal) setError(notifyRefusal(refusal));
      else announce(notifySaved(channel, mode));
    });
  };
  // En sourdine, la case reste atteignable au clavier et dit pourquoi elle est sans objet.
  const muted = shown === "mute";
  const ignoreRoom = (ignored: boolean) => {
    if (muted) return;
    setError(null);
    // Un niveau choisi aux flèches part d’abord : le moteur traite les deux dans l’ordre.
    flush.current?.();
    void setRoomMentionIgnored(channel.id, ignored).then((refusal) => {
      if (refusal) setError(notifyRefusal(refusal));
      else announce(roomMentionSaved(channel, ignored));
    });
  };
  const pick = (mode: NotifyMode | null) => {
    setError(null);
    if (!byKeyboard.current) return send(mode);
    // Aux flèches, chaque pas coche un niveau : seul celui où l’on s’arrête est envoyé.
    window.clearTimeout(timer.current);
    setWaiting({ mode });
    flush.current = () => send(mode);
    timer.current = window.setTimeout(() => send(mode), NOTIFY_SETTLE_MS);
  };

  const where = direct ? "cette conversation" : "ce canal";
  return (
    <Overlay label={title} top={56}>
      <div className="dialog">
        <DialogHead title={title} sub={notifyScope(channel)} />
        <div className="dialog-body">
          <fieldset
            className="choice-group"
            onKeyDown={() => {
              byKeyboard.current = true;
            }}
            onPointerDown={() => {
              byKeyboard.current = false;
            }}
          >
            <legend className="label">Me prévenir</legend>
            {notifyLevels(channel).map((level) => {
              // Le nom du bouton radio est son libellé ; l’explication est sa description.
              const id = `notify-${level.mode ?? "default"}`;
              return (
                <label key={id} className={`choice${shown === level.mode ? " on" : ""}`}>
                  <input
                    type="radio"
                    name="channel-notify"
                    checked={shown === level.mode}
                    aria-labelledby={`${id}-title`}
                    aria-describedby={`${id}-desc`}
                    onChange={() => pick(level.mode)}
                  />
                  <span>
                    <span className="choice-title" id={`${id}-title`}>
                      {level.title}
                    </span>
                    <span className="choice-desc" id={`${id}-desc`}>
                      {level.desc}
                    </span>
                  </span>
                </label>
              );
            })}
          </fieldset>
          {!direct && (
            <label className={`choice plain${muted ? " off explained" : ""}`}>
              <input
                type="checkbox"
                checked={!muted && !!channel.ignoreRoomMention}
                aria-disabled={muted || undefined}
                aria-labelledby="notify-room-title"
                aria-describedby="notify-room-desc"
                onChange={(e) => ignoreRoom(e.target.checked)}
              />
              <span>
                <span className="choice-title" id="notify-room-title">
                  {ROOM_MENTION.title}
                </span>
                <span className="choice-desc" id="notify-room-desc">
                  {muted ? ROOM_MENTION.muted : ROOM_MENTION.desc}
                </span>
              </span>
            </label>
          )}
          {error && (
            <p className="row-error" role="alert" style={{ margin: 0 }}>
              {error}
            </p>
          )}
          {prefs && !prefs.enabled ? (
            <div className="note warn">
              <IconBellOff />
              <span>
                Les notifications sont coupées sur cet ordinateur : {where} ne vous y préviendra pas.{" "}
                <button type="button" className="btn-link" onClick={() => openModal("notifications")}>
                  Les rétablir…
                </button>
              </span>
            </div>
          ) : (
            <div className="note">
              <IconInfo />
              <span>
                {prefs && `Sur cet ordinateur : bannières activées, ${prefs.sound ? "avec le son" : "sans le son"}. `}
                <button type="button" className="btn-link" onClick={() => openModal("notifications")}>
                  Notifications de cet ordinateur…
                </button>
              </span>
            </div>
          )}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <span className="grow">Chaque choix est enregistré aussitôt.</span>
            <button type="button" className="btn btn-primary" onClick={closeModal}>
              Terminé
            </button>
          </div>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- Mon compte

/** Pages de la page de compte Tchap qui s’ouvrent directement (MSC4191). */
const ACCOUNT_PAGES = [
  {
    action: "org.matrix.profile",
    title: "Mot de passe et adresses e-mail",
    desc: "Changer de mot de passe, voir les adresses de votre compte.",
  },
  {
    action: "org.matrix.devices_list",
    title: "Appareils connectés",
    desc: "Voir où votre compte est ouvert, déconnecter un appareil perdu.",
  },
];

function accountPage(account: Account, action: string | null): string | null {
  if (!account.accountUrl) return null;
  try {
    const url = new URL(account.accountUrl);
    if (action) url.searchParams.set("action", action);
    return url.toString();
  } catch {
    return null;
  }
}

/** Mon compte : photo, liste rouge, page de compte Tchap et signature mail. */
export function AccountDialog() {
  const session = useStore((s) => s.session);
  const mode = useStore((s) => s.mode);
  const [account, setAccount] = useState<Account | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const other = useStore(onOtherServer);
  const [error, setError] = useState<string | null>(null);
  const [photo, setPhoto] = useState<File | null>(null);
  const [busy, setBusy] = useState(false);
  const [savingRedList, setSavingRedList] = useState(false);
  const [copied, setCopied] = useState<"id" | "signature" | null>(null);
  const picker = useRef<HTMLInputElement>(null);
  const preview = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let alive = true;
    loadAccount().then(
      (loaded) => alive && setAccount(loaded),
      (e) => alive && setLoadError(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, []);

  // Échap pendant le recadrage : l’annule sans fermer la fenêtre.
  useEffect(() => {
    if (!photo) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      if (!busy) setPhoto(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [photo, busy]);

  // L’aperçu de la signature ne s’ouvre pas : ses liens sortent du parcours au clavier.
  useEffect(() => {
    preview.current?.querySelectorAll("a").forEach((a) => (a.tabIndex = -1));
  }, [account]);

  if (session.kind !== "ready") return null;

  const flash = (what: "id" | "signature") => {
    setCopied(what);
    window.setTimeout(() => setCopied((c) => (c === what ? null : c)), 2000);
  };
  const upload = (data: Uint8Array, mime: string) => {
    setBusy(true);
    setError(null);
    changeAvatar(data, mime).then(
      () => {
        setPhoto(null);
        setBusy(false);
      },
      (e) => {
        setError(errorText(e));
        setBusy(false);
      },
    );
  };
  const remove = () => {
    setBusy(true);
    setError(null);
    removeAvatar().then(
      () => setBusy(false),
      (e) => {
        setError(errorText(e));
        setBusy(false);
      },
    );
  };
  const toggleRedList = (hidden: boolean) => {
    if (!account) return;
    const before = account.redList;
    setAccount({ ...account, redList: hidden });
    setSavingRedList(true);
    setError(null);
    saveRedList(hidden).then(
      () => setSavingRedList(false),
      (e) => {
        setAccount((a) => a && { ...a, redList: before });
        setError(errorText(e));
        setSavingRedList(false);
      },
    );
  };
  const copyId = () => {
    copyText(session.userId).then(
      () => flash("id"),
      (e) => setError(errorText(e)),
    );
  };
  const copySignature = () => {
    if (!account) return;
    copyRich(signatureHtml(account.permalink), signatureText(account.permalink), preview.current).then(
      () => flash("signature"),
      (e) => setError(errorText(e)),
    );
  };

  const pages = account ? ACCOUNT_PAGES.filter((p) => account.accountActions.includes(p.action)) : [];
  const anyPage = account && pages.length === 0 ? accountPage(account, null) : null;
  return (
    <Overlay label="Mon compte" top={56}>
      <div className="dialog">
        <DialogHead title="Mon compte" sub={mode === "demo" ? "Mode démo : données fictives" : "Votre profil Tchap"} />
        <div className="dialog-body">
          {photo ? (
            <AvatarCropper
              file={photo}
              busy={busy}
              onCancel={() => setPhoto(null)}
              onDone={upload}
              onError={(message) => {
                setError(message);
                setPhoto(null);
              }}
            />
          ) : (
            <div className="account-profile">
              <Avatar id={session.userId} name={session.displayName} size={72} avatar={session.avatar} />
              <div className="account-who">
                <div className="account-name">{session.displayName}</div>
                {account && !account.canSetName && (
                  <div className="account-hint">Nom tiré de votre adresse e-mail par Tchap, non modifiable.</div>
                )}
                <div className="account-id">
                  <span className="ellipsis" title={session.userId}>
                    {session.userId}
                  </span>
                  <button
                    type="button"
                    className="icon-btn"
                    onClick={copyId}
                    aria-label="Copier l’identifiant"
                    title="Copier l’identifiant"
                  >
                    {copied === "id" ? <span aria-hidden="true">✓</span> : <IconCopy size={14} />}
                  </button>
                </div>
                {account?.canSetAvatar && (
                  <div className="account-photo">
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      disabled={busy}
                      onClick={() => picker.current?.click()}
                    >
                      {session.avatar ? "Changer la photo" : "Ajouter une photo"}
                    </button>
                    {session.avatar && (
                      <button type="button" className="btn btn-link btn-sm" disabled={busy} onClick={remove}>
                        Retirer
                      </button>
                    )}
                  </div>
                )}
              </div>
            </div>
          )}
          <input
            ref={picker}
            type="file"
            accept="image/*"
            hidden
            onChange={(e) => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) {
                setError(null);
                setPhoto(file);
              }
            }}
          />
          {error && <p className="row-error" role="alert">{error}</p>}
          {loadError && <p className="row-error" role="alert">{loadError}</p>}
          {!account && !loadError && <p className="field-hint">Chargement…</p>}

          {account && !other && (
            <section className="account-section">
              <h3>Annuaire</h3>
              <label className={`choice${account.redList ? " on" : ""}${account.redList === null ? " off" : ""}`}>
                <input
                  type="checkbox"
                  checked={!!account.redList}
                  disabled={account.redList === null || savingRedList}
                  onChange={(e) => toggleRedList(e.target.checked)}
                />
                <span>
                  <span className="choice-title">Liste rouge : ne pas apparaître dans l’annuaire</span>
                  <span className="choice-desc">
                    {account.redList === null
                      ? "Réglage illisible pour le moment : réessayez plus tard."
                      : "Les autres utilisateurs de Tchap ne vous trouveront plus en cherchant votre nom."}
                  </span>
                </span>
              </label>
            </section>
          )}

          {account?.accountUrl && (
            <section className="account-section">
              <h3>Compte Tchap</h3>
              {pages.map((page) => (
                <button
                  key={page.action}
                  type="button"
                  className="account-link"
                  onClick={() => openExternal(accountPage(account, page.action) ?? "")}
                >
                  <span>
                    <span className="choice-title">{page.title}</span>
                    <span className="choice-desc">{page.desc}</span>
                  </span>
                  <IconExternal />
                </button>
              ))}
              {anyPage && (
                <button type="button" className="account-link" onClick={() => openExternal(anyPage)}>
                  <span>
                    <span className="choice-title">Page de compte Tchap</span>
                    <span className="choice-desc">Mot de passe, adresses e-mail, appareils connectés.</span>
                  </span>
                  <IconExternal />
                </button>
              )}
              <p className="field-hint">S’ouvre dans votre navigateur.</p>
            </section>
          )}

          {account && (
            <section className="account-section">
              <h3>Signature mail</h3>
              <p className="field-hint account-lead">
                À coller dans la signature de votre messagerie : vos correspondants vous écrivent sur Tchap d’un clic.
              </p>
              <div
                ref={preview}
                className="signature-preview"
                role="group"
                aria-label="Aperçu de la signature"
                onClickCapture={(e) => e.preventDefault()}
                dangerouslySetInnerHTML={{ __html: signatureHtml(account.permalink) }}
              />
              <button type="button" className="btn btn-secondary btn-sm" onClick={copySignature}>
                {copied === "signature" ? "Signature copiée ✓" : "Copier la signature"}
              </button>
            </section>
          )}

          <IgnoredPeople />

          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <span className="grow" />
            <button type="button" className="btn btn-primary" onClick={closeModal}>
              Terminé
            </button>
          </div>
        </div>
      </div>
    </Overlay>
  );
}

/**
 * Ignorer une personne (#783), comme dans Tchap : la confirmation dit ce qui change, et où
 * revenir en arrière.
 */
export function IgnorePersonDialog() {
  const person = useStore((s) => s.ignoring);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const id = useId();
  if (!person) return null;

  const ignore = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    const refusal = await setUserIgnored(person.userId, person.name, true);
    setBusy(false);
    if (refusal) setError(refusal);
    else closeModal();
  };

  return (
    <Overlay label="Ignorer cette personne" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>{sentence`Ignorer ${person.name} ?`}</h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            Vous ne verrez plus ses messages ni ses invitations, dans Alpaga comme dans Tchap, sur tous vos appareils.
            Cette personne n’en est pas prévenue. Pour revenir en arrière, ouvrez « Mon compte », puis « Personnes
            ignorées ».
          </p>
          {error && (
            <div className="row-error" role="alert">
              {error}
            </div>
          )}
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            Annuler
          </button>
          <button type="button" className="btn btn-danger" disabled={busy} onClick={() => void ignore()}>
            {busy ? "Un instant…" : "Ignorer"}
          </button>
        </div>
      </div>
    </Overlay>
  );
}

/** « Mon compte » : les personnes ignorées (#783), pour ne plus les ignorer. */
function IgnoredPeople() {
  const ignored = useStore((s) => s.ignoredUsers);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  useEffect(() => void loadIgnoredUsers(), []);
  const title = useRef<HTMLHeadingElement>(null);
  // La ligne qui part, et le bouton de sa voisine. Quand elle disparaît avec son bouton, le
  // focus passe à ce bouton, ou au titre si la liste se vide : il ne tombe pas sur la page
  // (RGAA 12.8). Rien ne bouge si le focus est allé ailleurs pendant l'attente.
  const leaving = useRef<{ userId: string; next: HTMLElement | null } | null>(null);
  useLayoutEffect(() => {
    const gone = leaving.current;
    if (!gone || ignored.includes(gone.userId)) return;
    leaving.current = null;
    if (focusIsLost()) (gone.next?.isConnected ? gone.next : title.current)?.focus();
  }, [ignored]);

  const stop = async (userId: string, name: string, button: HTMLElement) => {
    // Pas de `disabled` pendant l'attente : le bouton perdrait le focus. Un second clic ne fait rien.
    if (busy !== null) return;
    setBusy(userId);
    setError(null);
    leaving.current = { userId, next: nearestRow(button) };
    const refusal = await setUserIgnored(userId, name, false);
    setBusy(null);
    if (!refusal) return;
    leaving.current = null;
    setError(refusal);
  };

  return (
    <section className="account-section">
      <h3 ref={title} tabIndex={-1}>
        Personnes ignorées
      </h3>
      <p className="field-hint account-lead">
        {ignored.length > 0
          ? "Vous ne voyez ni leurs messages ni leurs invitations, dans Alpaga comme dans Tchap."
          : "Vous n’ignorez personne. Pour ignorer quelqu’un, cliquez sur son nom dans une conversation, puis « Ignorer cette personne… »."}
      </p>
      {ignored.length > 0 && (
        <ul
          aria-label="Personnes ignorées"
          style={{ margin: 0, padding: 0, listStyle: "none", display: "flex", flexDirection: "column", gap: 4 }}
        >
          {ignored.map((userId) => {
            const name = personName(getState(), userId);
            return (
              <li key={userId} style={{ display: "flex", alignItems: "center", gap: 8, minHeight: 32 }}>
                <span className="full-text grow" title={userId}>
                  {name}
                </span>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  aria-disabled={busy !== null || undefined}
                  aria-label={`Ne plus ignorer ${name}`}
                  onClick={(e) => void stop(userId, name, e.currentTarget)}
                >
                  Ne plus ignorer
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {error && (
        <p className="row-error" role="alert" style={{ margin: 0 }}>
          {error}
        </p>
      )}
    </section>
  );
}

/**
 * La fenêtre ouverte. Si elle ne s’affiche pas, une autre le dit à sa place et se ferme comme elle
 * (#1694) : sans cela elle emporterait l’app, et reviendrait à chaque « Réessayer ».
 */
export function Modals() {
  const modal = useStore((s) => s.modal);
  return (
    <Protection
      subject="Cette fenêtre"
      watch={modal}
      close={{ label: "Fermer", run: closeModal }}
      frame={(content) => (
        <Overlay label="Fenêtre en erreur">
          <div className="dialog">{content}</div>
        </Overlay>
      )}
    >
      <OpenModal />
    </Protection>
  );
}

function OpenModal() {
  const modal = useStore((s) => s.modal);
  if (modal === "switcher") return <QuickSwitcher />;
  if (modal === "browse") return <BrowseDialog />;
  if (modal === "create") return <CreateChannelDialog />;
  if (modal === "invite") return <InviteDialog />;
  if (modal === "settings") return <RoomSettingsDialog />;
  if (modal === "notifications") return <NotificationsDialog />;
  if (modal === "channel-notifications") return <ChannelNotificationsDialog />;
  if (modal === "appearance") return <AppearanceDialog />;
  if (modal === "account") return <AccountDialog />;
  if (modal === "new-message") return <NewMessageDialog />;
  if (modal === "new-section" || modal === "rename-section") return <SectionNameDialog key={modal} />;
  if (modal === "delete-section") return <DeleteSectionDialog />;
  if (modal === "delete-message") return <DeleteMessageDialog />;
  if (modal === "notify-room") return <NotifyRoomDialog />;
  if (modal === "poll-create") return <PollCreateDialog />;
  if (modal === "shortcuts") return <ShortcutsDialog />;
  if (modal === "welcome") return <WelcomeDialog />;
  if (modal === "forward-message") return <ForwardDialog />;
  if (modal === "mark-all-read") return <MarkAllReadDialog />;
  if (modal === "leave-channel") return <LeaveChannelDialog />;
  if (modal === "call-question") return <CallQuestionDialog />;
  if (modal === "team-invite") return <TeamInviteDialog />;
  if (modal === "ignore-person") return <IgnorePersonDialog />;
  if (modal === "report-message") return <ReportMessageDialog />;
  if (modal === "message-versions") return <MessageVersionsDialog />;
  if (modal === "uncleaned-files") return <UncleanedFilesDialog />;
  if (modal === "visio") return <VisioDialog />;
  if (modal === "bookmark") return <BookmarkDialog />;
  if (modal === "about") return <AboutDialog />;
  if (modal === "error-reports") return <ErrorReportsDialog />;
  if (modal === "release-notes") return <ReleaseNotesDialog onClose={closeModal} />;
  if (modal === "remind") return <RemindDialog />;
  if (modal === "send-later") return <SendLaterDialog />;
  if (modal === "send-again") return <SendAgainDialog />;
  if (modal === "logout") return <LogoutDialog />;
  if (modal === "go-to-date") return <GoToDateDialog />;
  if (modal === "do-not-disturb") return <DoNotDisturbDialog />;
  if (modal === "digest") return <DigestSetupDialog />;
  if (modal === "viewer") return <ImageViewer />;
  return null;
}

// ---------------------------------------------------------------- ne pas déranger (#645)

const MINUTE = 60_000;

/** Durées de « Ne pas déranger », comme dans Mattermost ; null : jusqu’à ce qu’on l’arrête. */
const QUIET_CHOICES: { label: string; until: () => number | null }[] = [
  { label: "30 minutes", until: () => Date.now() + 30 * MINUTE },
  { label: "1 heure", until: () => Date.now() + 60 * MINUTE },
  { label: "2 heures", until: () => Date.now() + 120 * MINUTE },
  { label: "Jusqu’à demain 9 h", until: () => tomorrowAtNine() },
  { label: "Jusqu’à ce que je l’arrête", until: () => null },
];

/** « Ne pas déranger » : la durée, d’un clic. */
function DoNotDisturbDialog() {
  return (
    <Overlay label="Ne pas déranger" top={56}>
      <div className="dialog">
        <DialogHead
          title="Ne pas déranger"
          sub={`${IS_MOBILE ? "Sur ce téléphone" : "Sur cet ordinateur"}\u00a0: ni bannière ni son. Les pastilles et la liste des canaux restent à jour.`}
        />
        <div className="dialog-body">
          <div className="quiet-choices" role="group" aria-label="Pendant">
            {QUIET_CHOICES.map((choice, i) => (
              <button
                key={choice.label}
                type="button"
                className="btn btn-secondary"
                autoFocus={i === 0}
                onClick={() => {
                  // Au téléphone (#959), l'heure de fin se dit : le bureau la montre dans le menu du compte.
                  void startDoNotDisturb(choice.until()).then((quiet) => {
                    if (quiet && IS_MOBILE) notify(`Ne pas déranger ${doNotDisturbEnd(quiet.until)}.`);
                  });
                  closeModal();
                }}
              >
                {choice.label}
              </button>
            ))}
          </div>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- accueil

/** Une touche, pour le Mac ou pour Windows et Linux. */
const keyOf = (mac: string, other: string) => (IS_MAC ? mac : other);

/** Les trois écrans de l’accueil (#676) : se repérer, le clavier, rester tranquille. */
const WELCOME_STEPS: { title: string; body: ReactNode }[] = [
  {
    title: "Bienvenue dans Alpaga",
    body: (
      <ul className="welcome-tour-list">
        <li>
          <strong>À gauche, vos équipes</strong> : ce sont les espaces de Tchap.
        </li>
        <li>
          <strong>Puis vos canaux et vos conversations</strong>, rangés dans les mêmes sections que dans Tchap : Favoris,
          Canaux, Messages directs, et les vôtres.
        </li>
        <li>
          <strong>En haut de la liste</strong>, « Fils de discussion » rassemble vos fils, et « Mentions » les messages qui
          vous citent.
        </li>
        <li>
          <strong>À droite</strong>, le fil d’un message s’ouvre sans quitter le canal.
        </li>
      </ul>
    ),
  },
  {
    title: "Le clavier, pour aller vite",
    body: (
      <ul className="welcome-tour-list">
        <li>
          <kbd>{keyOf("⌘ K", "Ctrl K")}</kbd> va à un canal, une personne ou un message.
        </li>
        <li>
          <kbd>{keyOf("⌥ ↓", "Alt ↓")}</kbd> et <kbd>{keyOf("⌥ ↑", "Alt ↑")}</kbd> passent au canal suivant ou précédent ;
          avec Maj, au prochain non lu.
        </li>
        <li>
          <kbd>{keyOf("⌘ /", "Ctrl /")}</kbd> donne tous les raccourcis.
        </li>
      </ul>
    ),
  },
  {
    title: "Être prévenu, ou pas",
    body: (
      <ul className="welcome-tour-list">
        <li>
          <strong>Canal par canal</strong>, le menu du canal (son nom, en haut) règle ses notifications : tous les messages,
          les mentions, ou rien.
        </li>
        <li>
          <strong>« Ne pas déranger »</strong>, dans le menu de votre compte (en bas à gauche), coupe les bannières et les
          sons pendant une réunion.
        </li>
        <li>
          Cet accueil reste dans le même menu, sous « Découvrir Alpaga ».
        </li>
      </ul>
    ),
  },
];

/** Accueil du premier lancement (#676) : trois écrans, qu’on peut passer. */
function WelcomeDialog() {
  const [step, setStep] = useState(0);
  const heading = useRef<HTMLHeadingElement>(null);
  // Le focus va au titre de l’écran : le lecteur d’écran lit le nouvel écran.
  useEffect(() => {
    if (step > 0) heading.current?.focus();
  }, [step]);
  const last = step === WELCOME_STEPS.length - 1;
  const current = WELCOME_STEPS[step];
  return (
    <Overlay label="Bienvenue dans Alpaga" top={72}>
      <div className="dialog welcome-tour">
        <div className="dialog-body">
          <p className="welcome-tour-count">
            Étape {step + 1} sur {WELCOME_STEPS.length}
          </p>
          <h2 ref={heading} tabIndex={-1}>
            {current.title}
          </h2>
          {current.body}
          <div className="welcome-tour-dots" aria-hidden="true">
            {WELCOME_STEPS.map((_, i) => (
              <span key={i} className={i === step ? "on" : undefined} />
            ))}
          </div>
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" onClick={closeModal}>
            {last ? "Fermer" : "Passer"}
          </button>
          <span className="grow" />
          {step > 0 && (
            <button type="button" className="btn btn-secondary" onClick={() => setStep(step - 1)}>
              Précédent
            </button>
          )}
          <button
            type="button"
            className="btn btn-primary"
            autoFocus={step === 0}
            onClick={() => (last ? closeModal() : setStep(step + 1))}
          >
            {last ? "C’est parti" : "Suivant"}
          </button>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- rappels (#661)

/** Heures proposées pour un rappel, comme dans Mattermost. */
const REMIND_CHOICES: { label: string; at: () => number }[] = [
  { label: "Dans 30 minutes", at: () => Date.now() + 30 * 60_000 },
  { label: "Dans 1 heure", at: () => Date.now() + 60 * 60_000 },
  { label: "Dans 2 heures", at: () => Date.now() + 120 * 60_000 },
  { label: "Demain à 9 h", at: () => tomorrowAtNine() },
];

/** Valeur d’un champ `datetime-local` : l’heure de l’appareil, à la minute. */
function localInput(ts: number): string {
  const d = new Date(ts);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/**
 * Un moment choisi, et son bouton : un rappel, un envoi, une date. Un moment refusé se dit sous le
 * champ, annoncé et relié à lui ; le bouton n’est jamais grisé sans explication (#1985).
 */
function MomentForm({
  type,
  label,
  action,
  start,
  bounds,
  accepts,
  refusal,
  onChoose,
}: {
  type: "datetime-local" | "date";
  label: string;
  action: string;
  start: () => string;
  bounds: { min?: string; max?: string };
  accepts: (at: number) => boolean;
  refusal: string;
  onChoose: (at: number) => void;
}) {
  const [value, setValue] = useState(start);
  // Combien de refus de suite : chacun s’annonce, même le même.
  const [refusals, setRefusals] = useState(0);
  const id = useId();
  return (
    <>
      <label className="label" htmlFor={`${id}-at`}>
        {label}
      </label>
      <form
        className="remind-custom"
        noValidate
        onSubmit={(e) => {
          e.preventDefault();
          const at = new Date(type === "date" ? `${value}T00:00` : value).getTime();
          if (Number.isFinite(at) && accepts(at)) onChoose(at);
          else setRefusals((n) => n + 1);
        }}
      >
        <input
          id={`${id}-at`}
          className="field"
          type={type}
          autoComplete="off"
          value={value}
          {...bounds}
          aria-invalid={refusals > 0 || undefined}
          aria-describedby={refusals > 0 ? `${id}-error` : undefined}
          onChange={(e) => {
            setValue(e.target.value);
            setRefusals(0);
          }}
        />
        <button type="submit" className="btn btn-primary">
          {action}
        </button>
        {refusals > 0 && (
          <p key={refusals} id={`${id}-error`} className="row-error" role="alert">
            {refusal}
          </p>
        )}
      </form>
    </>
  );
}

const TO_COME = "Choisissez une heure à venir.";

/** « Me le rappeler » : l’heure, d’un clic, ou une heure choisie. */
function RemindDialog() {
  const target = useStore((s) => s.remindTarget);
  if (!target) return null;
  return (
    <Overlay label="Me le rappeler" top={56}>
      <div className="dialog">
        <DialogHead
          title="Me le rappeler"
          sub={sentence`Une bannière vous ramènera au message de ${target.senderName}.`}
        />
        <div className="dialog-body">
          <div className="quiet-choices" role="group" aria-label="Quand">
            {REMIND_CHOICES.map((choice, i) => (
              <button
                key={choice.label}
                type="button"
                className="btn btn-secondary"
                autoFocus={i === 0}
                onClick={() => void addReminder(choice.at())}
              >
                {choice.label}
              </button>
            ))}
          </div>
          <MomentForm
            type="datetime-local"
            label="Une autre heure"
            action="Programmer"
            start={() => localInput(Date.now() + 60 * 60_000)}
            bounds={{ min: localInput(Date.now()) }}
            accepts={(at) => at > Date.now()}
            refusal={TO_COME}
            onChoose={(at) => void addReminder(at)}
          />
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- envoyer plus tard (#1776)

/** « Envoyer plus tard » : l’heure, d’un clic, ou une heure choisie. C’est l’app qui envoie, et elle le dit. */
function SendLaterDialog() {
  const [tomorrow, monday] = [tomorrowAtNine(), mondayAtNine()];
  return (
    <Overlay label="Envoyer plus tard" top={56}>
      <div className="dialog">
        <DialogHead title="Envoyer plus tard" sub="Le message attend sur cet ordinateur, chiffré." />
        <div className="dialog-body">
          <div className="note">
            <IconAlert />
            <span>
              Alpaga doit être ouvert et l’ordinateur allumé à l’heure choisie. Sinon, le message ne part pas : Alpaga
              vous prévient, et vous décidez.
            </span>
          </div>
          <div className="quiet-choices" role="group" aria-label="Quand">
            <button type="button" className="btn btn-secondary" autoFocus onClick={() => void scheduleMessage(tomorrow)}>
              Demain à 9 h
            </button>
            {monday !== tomorrow && (
              <button type="button" className="btn btn-secondary" onClick={() => void scheduleMessage(monday)}>
                Lundi à 9 h
              </button>
            )}
          </div>
          <MomentForm
            type="datetime-local"
            label="Une autre heure"
            action="Programmer"
            start={() => localInput(Date.now() + 60 * 60_000)}
            bounds={{ min: localInput(Date.now()) }}
            accepts={(at) => at > Date.now()}
            refusal={TO_COME}
            onChoose={(at) => void scheduleMessage(at)}
          />
        </div>
      </div>
    </Overlay>
  );
}

/** Le message est peut-être déjà dans la conversation : le renvoyer se confirme. */
function SendAgainDialog() {
  const message = useStore((s) => s.resending);
  const id = useId();
  if (!message) return null;
  return (
    <Overlay label="Renvoyer le message" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>Renvoyer le message ?</h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            Il est peut-être déjà parti : vérifiez d’abord dans la conversation. S’il y est, le renvoyer peut
            l’afficher deux fois.
          </p>
          <blockquote className="confirm-quote">
            <div className="confirm-quote-body">
              <div className="confirm-quote-text">{quotePreview(message.text)}</div>
            </div>
          </blockquote>
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            Annuler
          </button>
          <button type="button" className="btn btn-primary" onClick={confirmResend}>
            Renvoyer
          </button>
        </div>
      </div>
    </Overlay>
  );
}

/** Se déconnecter efface les messages programmés (#1912), et avec eux les brouillons et les rappels. */
function LogoutDialog() {
  const count = useStore((s) => s.scheduled.length);
  // Envoi en cours ou sans réponse claire : il est peut-être parti, comme le dit sa liste.
  const maybe = useStore((s) => s.scheduled.filter(({ fate }) => fate === "sending" || fate === "retrying" || fate === "doubtful").length);
  const drafts = useStore((s) => draftList(s).length);
  const reminders = useStore((s) => s.reminders.length);
  const demo = useStore((s) => s.mode === "demo");
  const id = useId();
  const others = [drafts && plural(drafts, "brouillon", "brouillons"), reminders && plural(reminders, "rappel", "rappels")];
  const lost = frenchList(others.filter((other) => typeof other === "string"));
  const kept = count - maybe;
  const fates = [
    kept && `${plural(kept, "message programmé ne partira pas", "messages programmés ne partiront pas")}.`,
    maybe &&
      `${kept ? plural(maybe, "autre est peut-être déjà parti", "autres sont peut-être déjà partis") : plural(maybe, "message programmé est peut-être déjà parti", "messages programmés sont peut-être déjà partis")} : vérifiez dans la conversation avant de ${maybe > 1 ? "les" : "le"} renvoyer.`,
  ];
  const text = count
    ? `${fates.filter(Boolean).join(" ")} La déconnexion ${count > 1 ? "les efface" : "l’efface"} de cet appareil${lost && `, avec ${lost}`}.`
    : `Vos messages programmés sont partis.${lost && ` La déconnexion efface ${lost} de cet appareil.`}`;
  const leave = () => {
    closeModal();
    void logout();
  };
  return (
    <Overlay label="Se déconnecter" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>{demo ? "Quitter la démo ?" : "Se déconnecter ?"}</h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            {text}
          </p>
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            Annuler
          </button>
          {count > 0 && (
            <button type="button" className="btn btn-secondary" onClick={showScheduled}>
              {count > 1 ? "Voir les messages" : "Voir le message"}
            </button>
          )}
          <button type="button" className="btn btn-danger" onClick={leave}>
            {demo ? "Quitter la démo" : "Se déconnecter"}
          </button>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- aller à une date (#968)

/** Le même jour, `days` jours ou `months` mois plus tôt, à minuit. */
function daysBefore(days: number, months = 0): number {
  const d = new Date(dayStart(Date.now()));
  d.setMonth(d.getMonth() - months, d.getDate() - days);
  return d.getTime();
}

/** Jours proposés, comme dans Element. */
const DATE_CHOICES = [
  { label: "Aujourd’hui", day: () => daysBefore(0) },
  { label: "Hier", day: () => daysBefore(1) },
  { label: "Il y a une semaine", day: () => daysBefore(7) },
  { label: "Il y a un mois", day: () => daysBefore(0, 1) },
];

/** Valeur d’un champ `date` : le jour de l’appareil. */
function localDay(ts: number): string {
  return localInput(ts).slice(0, 10);
}

/** « Aller à une date » : un jour proposé, d’un clic, ou une date choisie. */
function GoToDateDialog() {
  const roomId = useStore((s) => s.modalRoom);
  const channel = useStore((s) => channelById(s, s.modalRoom));
  if (!roomId) return null;
  const go = (day: number) => {
    closeModal();
    void goToDate(roomId, day).then((failure) => failure && notify(failure));
  };
  return (
    <Overlay label="Aller à une date" top={56}>
      <div className="dialog">
        <DialogHead
          title="Aller à une date"
          sub={channel ? sentence`Le premier message du jour, dans ${channelName(channel)}` : ""}
        />
        <div className="dialog-body">
          <div className="quiet-choices" role="group" aria-label="Quel jour">
            {DATE_CHOICES.map((choice, i) => (
              <button
                key={choice.label}
                type="button"
                className="btn btn-secondary"
                autoFocus={i === 0}
                onClick={() => go(choice.day())}
              >
                {choice.label}
              </button>
            ))}
          </div>
          <MomentForm
            type="date"
            label="Une autre date"
            action="Y aller"
            start={() => localDay(Date.now())}
            bounds={{ max: localDay(Date.now()) }}
            accepts={(day) => day <= Date.now()}
            refusal="Choisissez la date d’aujourd’hui ou une date passée."
            onChoose={go}
          />
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- à propos

const VERSIONS = "https://github.com/SocialGouv-OpenSource/alpaga/releases";

/** À propos d’Alpaga : la mascotte, la version, le site public. */
function AboutDialog() {
  // Les notes prennent la place de cette fenêtre. Au retour, le focus revient à leur bouton.
  const [notes, setNotes] = useState<"closed" | "open" | "left">("closed");
  if (notes === "open") return <ReleaseNotesDialog onClose={() => setNotes("left")} />;
  return (
    <Overlay label="À propos d’Alpaga" top={96}>
      <div className="dialog about">
        <button
          type="button"
          className="icon-btn icon-btn-lg about-close"
          onClick={closeModal}
          aria-label="Fermer"
          title="Fermer"
        >
          <IconClose />
        </button>
        <img className="about-mark" src={icone} width={88} height={88} alt="" draggable={false} />
        <h2>Alpaga</h2>
        <p className="about-version">Version {version}</p>
        <p className="about-text">
          Client {IS_MOBILE ? "mobile" : "de bureau"} pour Tchap, organisé comme Mattermost : des équipes, des canaux et
          des fils de discussion.
        </p>
        <p className="about-note">Application non officielle : Alpaga n’est édité ni par la DINUM ni par l’équipe Tchap.</p>
        <div className="about-links">
          <button type="button" className="btn btn-secondary" onClick={() => openExternal(SITE)}>
            Site d’Alpaga
            <IconExternal size={14} />
          </button>
          <button type="button" className="btn btn-secondary" onClick={() => openExternal(VERSIONS)}>
            Toutes les versions
            <IconExternal size={14} />
          </button>
        </div>
        {!IS_MOBILE && <AboutUpdates onNotes={() => setNotes("open")} backFromNotes={notes === "left"} />}
        {isTauri() && <AboutPushers />}
      </div>
    </Overlay>
  );
}

/**
 * Diagnostic des notifications push (#681, pour #203) : les abonnements que le compte a
 * déclarés au serveur Tchap, en lecture seule. Le jeton de l’appareil n’est jamais montré
 * en entier.
 */
function AboutPushers() {
  const [pushers, setPushers] = useState<PusherInfo[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    loadPushers().then(
      (list) => live && setPushers(list),
      (e) => live && setError(errorText(e)),
    );
    return () => {
      live = false;
    };
  }, []);
  return (
    <details className="about-pushers">
      <summary>Notifications push : diagnostic</summary>
      {error ? (
        <p className="about-update-status" role="alert">Abonnements illisibles : {error}</p>
      ) : pushers === null ? (
        <p className="about-update-status">Lecture des abonnements…</p>
      ) : pushers.length === 0 ? (
        <p className="about-update-status">Aucun abonnement push sur ce compte : le serveur Tchap n’en préviendra aucun appareil.</p>
      ) : (
        <ul>
          {pushers.map((p, i) => (
            <li key={`${p.appId}-${p.pushkeyEnd}-${i}`}>
              <strong>{p.deviceName || "Appareil sans nom"}</strong> · {p.appName} ({p.appId})
              <br />
              {p.kind === "http" ? (
                <>
                  Passerelle : <code>{p.url}</code>
                  {p.format ? ` · format ${p.format}` : ""}
                </>
              ) : (
                `Genre : ${p.kind}`
              )}
              <br />
              Jeton de l’appareil : {p.pushkeyEnd}
            </li>
          ))}
        </ul>
      )}
    </details>
  );
}

/** Où en est la mise à jour (#10), en une phrase. */
function updateLine(update: UpdateStatus): string {
  switch (update.kind) {
    case "idle":
      return "Alpaga cherche une nouvelle version au lancement, puis toutes les 6\u00a0heures.";
    case "checking":
      return "Recherche d’une nouvelle version…";
    case "current":
      return "Alpaga est à jour.";
    case "available":
      return `Alpaga ${update.version} est disponible.`;
    case "blocked":
      return blockedLine(update);
    case "installing":
      return `Installation d’Alpaga ${update.version}…`;
    case "failed":
      return `Échec de la mise à jour\u00a0: ${update.message}`;
  }
}

/** Bureau : la mise à jour de l’app (#10). */
function AboutUpdates({ onNotes, backFromNotes }: { onNotes: () => void; backFromNotes: boolean }) {
  const update = useStore((s) => s.update);
  const mode = useStore((s) => s.updateMode);
  // Le paquet `.deb` ne se remplace pas lui-même (#918) : une recherche répondrait toujours
  // « Alpaga est à jour ». Le dire, et renvoyer au site.
  if (mode !== "auto") {
    return (
      <div className="about-updates">
        <p className="about-update-status">
          {mode === "dev"
            ? "Compilation de développement\u00a0: Alpaga ne cherche pas de nouvelle version."
            : "Cette installation ne se met pas à jour toute seule. Chaque nouvelle version se télécharge sur le site d’Alpaga, et s’installe par-dessus celle-ci."}
        </p>
        {mode === "manual" && (
          <button type="button" className="btn btn-secondary" onClick={() => openExternal(SITE)}>
            Télécharger la dernière version
            <IconExternal size={14} />
          </button>
        )}
      </div>
    );
  }
  const canInstall = update.kind === "available" || (update.kind === "failed" && update.version !== null);
  return (
    <div className="about-updates">
      <p className="about-update-status" role="status">
        {updateLine(update)}
        {/* Le pourcentage se voit, sans être annoncé à chaque pas. */}
        {update.kind === "installing" && update.percent !== null && (
          <span aria-hidden="true">{` ${update.percent}\u00a0%`}</span>
        )}
      </p>
      {notesOf(update).length > 0 && (
        <button type="button" className="btn btn-secondary" autoFocus={backFromNotes} onClick={onNotes}>
          Nouveautés
        </button>
      )}
      {canInstall ? (
        <button type="button" className="btn btn-primary" onClick={() => void installUpdate()}>
          {update.kind === "failed" ? "Réessayer l’installation" : "Installer et redémarrer"}
        </button>
      ) : (
        <button
          type="button"
          className="btn btn-secondary"
          disabled={update.kind === "checking" || update.kind === "installing"}
          onClick={() => void checkForUpdate(true)}
        >
          Rechercher une mise à jour
        </button>
      )}
    </div>
  );
}

// ---------------------------------------------------------------- nouveautés

/** Les notes de toutes les versions que la mise à jour apporte (#1340). */
function ReleaseNotesDialog({ onClose }: { onClose: () => void }) {
  const update = useStore((s) => s.update);
  const notes = useMemo(() => notesOf(update), [update]);
  // L'installation a commencé, ou une recherche n'a plus rien trouvé : il n'y a plus rien à lire.
  const gone = notes.length === 0;
  useEffect(() => {
    if (gone) onClose();
  }, [gone, onClose]);
  if (gone) return null;
  return (
    <Overlay label="Nouveautés" top={64} onClose={onClose}>
      <div className="dialog release-notes">
        <DialogHead title="Nouveautés" sub={`Ce qui change depuis la version ${version}, la vôtre.`} onClose={onClose} />
        {/* Atteint par Tab : au clavier, les flèches font défiler les notes. */}
        <div className="dialog-body release-notes-body" tabIndex={0} role="region" aria-label="Notes de version">
          {notes.map((note) => (
            <section key={note.version}>
              <h3>
                Version {note.version} <span>{note.date}</span>
              </h3>
              <RichBody body={note.body} />
            </section>
          ))}
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" onClick={onClose}>
            Fermer
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => {
              // La barre du haut montre l'avancement.
              closeModal();
              void installUpdate();
            }}
          >
            Installer et redémarrer
          </button>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- nouveau message

/**
 * Nouveau message à une personne de l’annuaire Tchap. Comme dans Element, la
 * conversation à deux qui existe déjà s’ouvre ; sinon elle sera créée au
 * premier message. Avec plusieurs personnes (#1777), un canal sur invitation se crée : Tchap
 * refuse une conversation directe à plus de deux. Celui qui existe déjà avec elles se rouvre.
 */
export function NewMessageDialog() {
  const other = useStore(onOtherServer);
  const channels = useStore((s) => s.channels);
  const me = useStore((s) => (s.session.kind === "ready" ? s.session.displayName : ""));
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<Person[]>([]);
  // Tant que l’agent n’y touche pas, le nom suit les personnes choisies.
  const [typedName, setTypedName] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  const people = usePeople(query);
  const several = picked.length > 1;
  const name = typedName ?? namedAfter(picked.map((p) => p.name), me);
  const [existing, setExisting] = useState<Channel | null>(null);
  useEffect(() => {
    setExisting(null);
    if (picked.length < 2) return;
    let current = true;
    void groupWith(picked).then((c) => current && setExisting(c));
    return () => void (current = false);
  }, [picked]);
  const outsiders = picked.filter((p) => p.external).map((p) => p.name);
  const canPick = canCreateChannels();
  const isPicked = (p: Person) => picked.some((x) => x.userId === p.userId);
  // Sans recherche : les conversations récentes.
  const recent = people.typing ? [] : people.directs.slice(0, 8);
  const open = new Set(channels.filter((c) => c.kind === "dm" && !c.invited).map((c) => c.peer));
  const found = [...recent, ...people.known, ...people.directory].filter((p) => p.userId);

  const choose = (next: Person[]) => {
    setPicked(next);
    announce(next.length ? plural(next.length, "personne choisie", "personnes choisies") : "Aucune personne choisie");
  };
  const add = (p: Person) => {
    choose([...picked, p]);
    // La recherche a servi : place à la personne suivante.
    if (!query) return;
    setQuery("");
    field.current?.focus();
  };
  const remove = (p: Person) => choose(picked.filter((x) => x.userId !== p.userId));
  const create = async () => {
    if (busy || !several || !(existing || hasVisibleText(name))) return;
    setBusy(true);
    await createChannelWith(picked, name.trim());
    setBusy(false);
  };

  const row = (p: Person) => (
    <PersonRow
      key={personKey(p)}
      p={p}
      noAccount="Pas encore de compte Tchap : invitez cette personne dans un canal, elle recevra un e-mail"
    >
      {p.userId && canPick && (
        <button
          type="button"
          className="btn btn-secondary btn-sm"
          aria-label={isPicked(p) ? `Retirer ${p.name}` : `Ajouter ${p.name}`}
          disabled={busy}
          onClick={() => (isPicked(p) ? remove(p) : add(p))}
        >
          {isPicked(p) ? "Retirer" : "Ajouter"}
        </button>
      )}
      {p.userId && picked.length === 0 && (
        <button type="button" className="btn btn-primary btn-sm" onClick={() => void messagePerson(p)}>
          {open.has(p.userId) ? "Ouvrir" : "Écrire"}
        </button>
      )}
    </PersonRow>
  );

  return (
    <Overlay label="Nouveau message" top={72}>
      <div className="dialog dialog-wide">
        <DialogHead title="Nouveau message" sub={other ? "Conversation privée" : "Conversation privée avec une personne, ou plusieurs"} />
        <form
          style={{ padding: "0 20px 12px" }}
          onSubmit={(e) => {
            e.preventDefault();
            if (busy) return;
            if (picked.length === 0) {
              if (found[0]) void messagePerson(found[0]);
              return;
            }
            const next = people.typing && found.find((p) => !isPicked(p));
            if (next) add(next);
          }}
        >
          <label htmlFor="message-q" className="sr-only">
            {peopleField(other)}
          </label>
          <input
            id="message-q"
            ref={field}
            className="field"
            type="search"
            value={query}
            autoFocus
            autoComplete="off"
            // L’étiquette est masquée et le texte indicatif s’efface à la saisie : le title
            // la reprend, au survol (RGAA 11.1.3, #1471).
            title={peopleField(other)}
            placeholder={peopleField(other)}
            onChange={(e) => setQuery(e.target.value)}
          />
          <p className="field-hint" style={{ margin: "6px 0 0" }}>
            {other
              ? "Cherchez une personne par son nom, ou saisissez son identifiant (@nom:serveur)."
              : "Cherchez un agent par son nom, ou saisissez son adresse e-mail."}
            {!several && " La conversation est créée à l’envoi du premier message."}
          </p>
          {picked.length > 0 && (
            <ul className="picked" aria-label="Personnes choisies">
              {picked.map((p) => (
                <li key={personKey(p)}>
                  <button
                    type="button"
                    aria-label={`Retirer ${p.name}`}
                    title="Retirer"
                    disabled={busy}
                    onClick={() => {
                      remove(p);
                      // L’étiquette disparaît avec le focus : il revient au champ.
                      field.current?.focus();
                    }}
                  >
                    {isolated(p.name)}
                    <IconClose size={14} />
                  </button>
                </li>
              ))}
            </ul>
          )}
        </form>
        <div className={`browse-list${several ? " short" : ""}`}>
          {recent.length > 0 && <div className="browse-label">Conversations récentes</div>}
          {recent.map(row)}
          <FoundPeople people={people}>{row}</FoundPeople>
        </div>
        {several ? (
          <form
            className="dialog-body group-form"
            onSubmit={(e) => {
              e.preventDefault();
              void create();
            }}
          >
            {existing ? (
              <div className="note">
                <IconLock size={14} />
                <span>
                  Vous avez déjà une conversation avec exactement ces {picked.length} personnes : « {isolated(existing.name)} ».
                </span>
              </div>
            ) : (
              <>
                <div>
                  <label htmlFor="group-name" className="label">
                    Nom du canal
                  </label>
                  <input
                    id="group-name"
                    required
                    className="field"
                    value={name}
                    autoComplete="off"
                    maxLength={100}
                    onChange={(e) => setTypedName(e.target.value)}
                    {...nameFieldError(name, "group-name-error")}
                  />
                  <InvisibleNameError id="group-name-error" name={name} />
                </div>
                <div className="note">
                  <IconLock size={14} />
                  <span>
                    {other ? "Une conversation directe n’est qu’à deux." : "Dans Tchap, une conversation directe n’est qu’à deux."}{" "}
                    Alpaga crée donc un canal chiffré, sur invitation, avec ces {picked.length} personnes. Il se range dans vos
                    « Messages directs ».
                  </span>
                </div>
                {outsiders.length > 0 && (
                  <div className="note warn">
                    <IconAlert />
                    <span>
                      Ce canal sera ouvert aux externes, pour {isolated(frenchList(outsiders))}. Ce choix est définitif : Tchap
                      ne permet pas de le leur refermer ensuite.
                    </span>
                  </div>
                )}
              </>
            )}
            <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
              <button type="button" className="btn btn-secondary" onClick={closeModal}>
                Annuler
              </button>
              <button type="submit" className="btn btn-primary" disabled={busy || !(existing || hasVisibleText(name))}>
                {existing ? "Ouvrir la conversation" : busy ? "Création…" : "Créer le canal"}
              </button>
            </div>
          </form>
        ) : (
          <div className="dialog-foot">
            <span className="grow">
              {picked.length === 1
                ? "Ajoutez une autre personne pour écrire à plusieurs."
                : "Les conversations directes sont chiffrées."}
            </span>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Fermer
            </button>
            {picked.length === 1 && (
              <button type="button" className="btn btn-primary" onClick={() => void messagePerson(picked[0])}>
                {open.has(picked[0].userId) ? "Ouvrir" : "Écrire"}
              </button>
            )}
          </div>
        )}
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- sections

/** Nouvelle section (avec, s’il est donné, le canal à y ranger) ou nouveau nom d’une section. */
export function SectionNameDialog() {
  const renaming = useStore((s) => s.modal === "rename-section");
  const target = useStore((s) => s.modalRoom);
  const section = useStore((s) => (renaming ? s.sections.find((x) => x.id === s.modalRoom) : undefined));
  const channel = useStore((s) => (renaming ? undefined : channelById(s, s.modalRoom)));
  const [name, setName] = useState(section?.name ?? "");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const n = name.trim();
  const ready = hasVisibleText(n) && !busy && (!renaming || (!!section && n !== section.name));
  const title = renaming ? "Renommer la section" : "Nouvelle section";

  const submit = async () => {
    if (!ready) return;
    setBusy(true);
    setError(null);
    const failure = renaming && target ? await renameSection(target, n) : await createSection(n, channel?.id ?? null);
    setBusy(false);
    if (failure) setError(failure);
    else closeModal();
  };

  return (
    <Overlay label={title} top={56}>
      <div className="dialog">
        <DialogHead title={title} sub="Visible par vous seul, ici et dans Tchap web" />
        <form
          className="dialog-body"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          <div>
            <label htmlFor="section-name" className="label">
              Nom de la section
            </label>
            <input
              id="section-name"
              required
              className="field"
              value={name}
              maxLength={60}
              autoComplete="off"
              autoFocus
              placeholder="Projets, Équipe, Veille…"
              onChange={(e) => setName(e.target.value)}
              {...nameFieldError(name, "section-name-error")}
            />
            <InvisibleNameError id="section-name-error" name={name} />
          </div>
          {channel && (
            <p className="field-hint" style={{ margin: 0 }}>
              {channelName(channel)} y sera rangé.
            </p>
          )}
          {error && <p className="row-error" role="alert">{error}</p>}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Annuler
            </button>
            <button type="submit" className="btn btn-primary" disabled={!ready}>
              {busy ? (renaming ? "Enregistrement…" : "Création…") : renaming ? "Enregistrer" : "Créer"}
            </button>
          </div>
        </form>
      </div>
    </Overlay>
  );
}

/** Suppression d’une section : ses canaux retournent dans Canaux (ou Messages directs). */
export function DeleteSectionDialog() {
  const section = useStore((s) => s.sections.find((x) => x.id === s.modalRoom));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const remove = async () => {
    if (!section || busy) return;
    setBusy(true);
    setError(null);
    const failure = await deleteSection(section.id);
    setBusy(false);
    if (failure) setError(failure);
    else closeModal();
  };

  return (
    <Overlay label="Supprimer la section" top={56}>
      <div className="dialog">
        <DialogHead title="Supprimer la section ?" sub={section?.name ?? ""} />
        <div className="dialog-body">
          <p style={{ margin: 0 }}>
            Ses canaux retournent dans Canaux, et ses messages directs dans Messages directs. La section disparaît
            aussi de Tchap web.
          </p>
          {error && <p className="row-error" role="alert">{error}</p>}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Annuler
            </button>
            <button type="button" className="btn btn-danger" disabled={!section || busy} onClick={() => void remove()}>
              {busy ? "Suppression…" : "Supprimer"}
            </button>
          </div>
        </div>
      </div>
    </Overlay>
  );
}

/** Suppression d’un message, le sien ou, pour un modérateur, celui d’un autre : pour tout le monde. */
export function DeleteMessageDialog() {
  const target = useStore((s) => s.deleting);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const id = useId();
  if (!target) return null;

  const remove = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    const failure = await confirmDelete();
    setBusy(false);
    if (failure) setError(failure);
  };

  return (
    <Overlay label="Supprimer le message" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>
              {target.own ? "Supprimer le message ?" : sentence`Supprimer le message de ${target.senderName} ?`}
            </h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            Il sera remplacé par « Message supprimé » pour tous les membres du canal, sur Tchap aussi. Vous ne pourrez
            pas le récupérer.
          </p>
          <blockquote className="confirm-quote">
            <Avatar id={target.sender} name={target.senderName} size={24} avatar={target.senderAvatar} />
            <div className="confirm-quote-body">
              <div className="confirm-quote-meta">
                <strong>{target.senderName}</strong>
                <MessageTime ts={target.ts} />
              </div>
              <div className="confirm-quote-text">{quotePreview(target.body)}</div>
            </div>
          </blockquote>
          {error && (
            <div className="row-error" role="alert">
              {error}
            </div>
          )}
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            Annuler
          </button>
          <button type="button" className="btn btn-danger" disabled={busy} onClick={() => void remove()}>
            {busy ? "Suppression…" : "Supprimer"}
          </button>
        </div>
      </div>
    </Overlay>
  );
}

/** « @room » dans un grand canal (#1827) : rien ne part sans cette confirmation. */
export function NotifyRoomDialog() {
  const notice = useStore((s) => s.roomNotice);
  const channel = useStore((s) => [...s.channels, ...s.replaced].find((c) => c.id === s.roomNotice?.roomId));
  const id = useId();
  if (!notice || !channel) return null;
  const edit = notice.body === null;

  const confirm = () => {
    confirmRoomNotice();
    // La zone d’une modification sur place a disparu avec elle.
    if (edit) backToComposer(tlKey(notice.roomId, notice.threadRoot));
  };

  return (
    <Overlay label="Prévenir tout le canal" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>
              {sentence`Prévenir les ${String(notice.count)} membres de ${channelName(channel)} ?`}
            </h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            Avec « @room », {edit ? "cette modification" : "ce message"}{" "}
            {notice.at ? `enverra une notification à tout le canal ${reminderWhen(notice.at)}` : "envoie une notification à tout le canal"}.
          </p>
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            Annuler
          </button>
          <button type="button" className="btn btn-primary" onClick={confirm}>
            {edit ? "Enregistrer" : notice.at ? "Programmer" : "Envoyer"}
          </button>
        </div>
      </div>
    </Overlay>
  );
}

/** Ce qu’est une version dans l’historique : la plus récente, une étape, ou le message d’origine. */
const versionLabel = (version: MessageVersion, first: boolean) =>
  version.original ? "Message d’origine" : first ? "Version actuelle" : "Modification";

/**
 * Historique des modifications d’un message (#965), ouvert par « (modifié) » : ses versions, de
 * la plus récente à celle d’origine, avec leurs heures. Lues sur le serveur à chaque ouverture.
 */
export function MessageVersionsDialog() {
  const target = useStore((s) => s.versionsOf);
  const [versions, setVersions] = useState<MessageVersion[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!target) return;
    let live = true;
    loadMessageVersions(target.roomId, target.eventId).then(
      (list) => live && setVersions(list),
      (e) => live && setError(errorText(e)),
    );
    return () => {
      live = false;
    };
  }, [target]);
  if (!target) return null;

  return (
    <Overlay label="Historique des modifications" top={72}>
      <div className="dialog">
        <DialogHead title="Historique des modifications" sub={sentence`Message de ${target.senderName}`} />
        <div className="dialog-body">
          {error ? (
            <div className="row-error" role="alert">
              Historique illisible{"\u00a0"}: {error}
            </div>
          ) : versions === null ? (
            <p role="status">Lecture des versions…</p>
          ) : (
            <ol className="versions">
              {versions.map((version, i) => (
                <li key={version.eventId} className="version">
                  <div className="confirm-quote-meta">
                    <strong>{versionLabel(version, i === 0)}</strong>
                    <MessageTime ts={version.ts}>{formatFullDate(version.ts)}</MessageTime>
                  </div>
                  {version.body === null ? (
                    <p className="version-text version-unreadable">
                      Version illisible{"\u00a0"}: sa clé de déchiffrement n’est pas sur cet appareil.
                    </p>
                  ) : (
                    <p className="version-text">{version.body}</p>
                  )}
                </li>
              ))}
            </ol>
          )}
        </div>
      </div>
    </Overlay>
  );
}

/**
 * Signaler un message à la modération de Tchap (#784), comme « Signaler le contenu » dans Tchap
 * et Element : un motif facultatif, et une confirmation qui dit qui reçoit le signalement.
 */
export function ReportMessageDialog() {
  const target = useStore((s) => s.reporting);
  const [reason, setReason] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const id = useId();
  if (!target) return null;

  const report = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    const failure = await confirmReport(reason);
    setBusy(false);
    if (failure) setError(failure);
  };

  return (
    <Overlay label="Signaler le message" top={56}>
      <form
        className="dialog dialog-confirm"
        onSubmit={(e) => {
          e.preventDefault();
          void report();
        }}
      >
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2>{sentence`Signaler le message de ${target.senderName} ?`}</h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            Le signalement part à l’équipe de modération de Tchap, avec votre motif.{" "}
            {target.encrypted
              ? "Ce canal est chiffré : elle ne peut pas lire le message. Dites dans le motif ce qu’il contient."
              : "Elle pourra lire le message."}{" "}
            L’auteur du message n’en est pas prévenu.
          </p>
          <blockquote className="confirm-quote">
            <Avatar id={target.sender} name={target.senderName} size={24} avatar={target.senderAvatar} />
            <div className="confirm-quote-body">
              <div className="confirm-quote-meta">
                <strong>{target.senderName}</strong>
                <MessageTime ts={target.ts} />
              </div>
              <div className="confirm-quote-text">{quotePreview(target.body)}</div>
            </div>
          </blockquote>
          <div>
            <label htmlFor={`${id}-motif`} className="label">
              Motif <small>(facultatif)</small>
            </label>
            <textarea
              id={`${id}-motif`}
              className="field field-area"
              rows={3}
              value={reason}
              maxLength={1000}
              autoFocus
              aria-describedby={`${id}-text`}
              placeholder="ex. : hameçonnage, propos injurieux"
              onChange={(e) => setReason(e.target.value)}
            />
          </div>
          {error && (
            <div className="row-error" role="alert">
              {error}
            </div>
          )}
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" onClick={closeModal}>
            Annuler
          </button>
          <button type="submit" className="btn btn-danger" disabled={busy}>
            {busy ? "Envoi…" : "Signaler"}
          </button>
        </div>
      </form>
    </Overlay>
  );
}

/**
 * Répondre à une invitation à une équipe (#1080). Une équipe ne s’ouvre pas comme un canal : la
 * réponse se donne ici, et l’équipe acceptée s’ouvre dès qu’elle arrive dans la liste.
 */
export function TeamInviteDialog() {
  const invite = useStore((s) => s.teamInvites.find((t) => t.id === s.modalRoom));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Répondue ailleurs, ou retirée par la personne qui invite : plus rien à demander.
  useEffect(() => {
    if (!invite) closeModal();
  }, [invite]);
  if (!invite) return null;

  const answer = async (accept: boolean) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    const failure = await answerTeamInvite(invite.id, accept);
    setBusy(false);
    if (failure) setError(failure);
  };
  return (
    <Overlay label="Invitation à une équipe" top={56}>
      <div className="dialog dialog-confirm">
        <DialogHead title="Invitation à une équipe" sub={sentence`Équipe ${invite.name}`} />
        <div className="dialog-body">
          <p>
            {invite.inviter
              ? sentence`${invite.inviter} vous invite à rejoindre cette équipe.`
              : "Une invitation à rejoindre cette équipe vous attend."}
          </p>
          {invite.topic && <p>{isolated(invite.topic)}</p>}
          <p>Vous pourrez ensuite parcourir ses canaux et choisir ceux que vous rejoignez.</p>
          {error && (
            <div className="row-error" role="alert">
              {error}
            </div>
          )}
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" disabled={busy} onClick={() => void answer(false)}>
            Refuser
          </button>
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void answer(true)}>
            Rejoindre l’équipe
          </button>
        </div>
      </div>
    </Overlay>
  );
}

/**
 * Quitter un canal rejoint (#604), après confirmation. Le texte dit comment y revenir :
 * « Parcourir les canaux » pour un canal ouvert à l’équipe, une invitation sinon. Le seul
 * administrateur est prévenu : après lui, personne ne pourra plus changer les réglages.
 */
export function LeaveChannelDialog() {
  const channel = useStore((s) => channelById(s, s.modalRoom));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // null : vérification en cours. « Quitter » attend la réponse, « Annuler » non.
  const [alone, setAlone] = useState<boolean | null>(null);
  const id = useId();
  const roomId = channel?.id;
  const direct = channel ? isDirect(channel) : false;
  useEffect(() => {
    if (!roomId) return;
    if (direct) {
      setAlone(false);
      return;
    }
    let live = true;
    void soleAdmin(roomId).then((yes) => live && setAlone(yes));
    return () => {
      live = false;
    };
  }, [roomId, direct]);
  if (!channel) return null;

  const leave = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    const failure = await leaveChannel(channel.id);
    setBusy(false);
    if (failure) setError(failure);
  };
  const title =
    channel.kind === "dm"
      ? sentence`Quitter la conversation avec ${channel.name} ?`
      : direct
        ? "Quitter la conversation ?"
        : sentence`Quitter ${channelName(channel)} ?`;
  const back =
    channel.kind === "team"
      ? "Vous pourrez le rejoindre à nouveau depuis « Parcourir les canaux »."
      : channel.kind === "invite"
        ? "Ce canal est sur invitation : pour y revenir, il faudra qu’un de ses membres vous invite à nouveau."
        : channel.kind === "forum"
          ? "Ce canal est public : vous pourrez le rejoindre à nouveau."
          : (
            <>
              {channel.kind === "dm" ? sentence`${channel.name} la garde.` : "Les autres participants la gardent."}{" "}
              Pour écrire à nouveau, utilisez « Nouveau message » : une autre conversation commencera.
            </>
          );

  return (
    <Overlay
      label={direct ? "Quitter la conversation" : "Quitter le canal"}
      top={56}
      alert={{ title: `${id}-title`, text: `${id}-text` }}
    >
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>{title}</h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            {direct ? "Vous ne recevrez plus ses messages, et elle sortira de votre liste." : "Vous ne recevrez plus ses messages."}{" "}
            {back}
          </p>
          {error && (
            <div className="row-error" role="alert">
              {error}
            </div>
          )}
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            Annuler
          </button>
          <button type="button" className="btn btn-danger" disabled={busy || alone === null} onClick={() => void leave()}>
            {busy ? "Départ…" : direct ? "Quitter la conversation" : "Quitter le canal"}
          </button>
        </div>
        {/* Sous les boutons, car il arrive après l’ouverture : au-dessus, il les déplaçait sous le clic (#1115).
            La zone polie, toujours montée, le dit aux lecteurs d’écran. */}
        <div aria-live="polite">
          {alone && (
            <div className="note warn dialog-late-note">
              <IconAlert />
              <span>
                Vous êtes son seul administrateur : après votre départ, personne ne pourra plus changer ses réglages ni
                nommer d’administrateur. Avant de partir, donnez ce rôle à un autre membre, dans « Membres du canal ».
              </span>
            </div>
          )}
        </div>
      </div>
    </Overlay>
  );
}

/**
 * Tout marquer comme lu (#606) : les canaux non lus d’une équipe ou d’une section, après
 * confirmation, car un accusé de lecture ne recule pas. Le nombre de canaux est dit.
 */
function MarkAllReadDialog() {
  const scope = useStore((s) => s.modalRoom);
  const team = useStore((s) => s.teams.find((t) => t.id === s.modalRoom));
  const section = useStore((s) => s.sections.find((x) => x.id === s.modalRoom));
  const count = useStore((s) => (s.modalRoom ? unreadIn(s, s.modalRoom).length : 0));
  const id = useId();
  if (!scope || (!team && !section)) return null;
  const where = team ? sentence`de ${team.name}` : sentence`de la section ${section!.name}`;
  return (
    <Overlay label="Tout marquer comme lu" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>
              {count === 0
                ? "Rien à marquer comme lu"
                : count === 1
                  ? "Marquer 1 canal comme lu ?"
                  : `Marquer ${count} canaux comme lus ?`}
            </h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            {count === 0 ? (
              <>Tous les canaux {where} sont déjà lus.</>
            ) : (
              <>
                Les canaux non lus {where} passeront en lus, ici et dans Tchap, et leurs mentions ne seront plus
                comptées. Vous ne pourrez pas revenir en arrière d’un coup. Les fils
                {team ? " et les messages directs ne changent pas." : " ne changent pas."}
              </>
            )}
          </p>
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            {count === 0 ? "Fermer" : "Annuler"}
          </button>
          {count > 0 && (
            <button type="button" className="btn btn-primary" onClick={() => void markAllRead(scope)}>
              Marquer comme lus
            </button>
          )}
        </div>
      </div>
    </Overlay>
  );
}

/** De 2 à 20 réponses, comme dans Tchap (MSC3381). */
const POLL_MIN = 2;
const POLL_MAX = 20;

/** L’étiquette d’un champ de réponse du sondage, pour le lecteur d’écran et l’infobulle (#1471). */
const reponse = (n: number) => `Réponse ${n}`;

/**
 * Créer un sondage (#637), comme dans Tchap : une question, de 2 à 20 réponses, des votes
 * visibles tout de suite ou à la clôture, une ou plusieurs réponses possibles.
 */
function PollCreateDialog() {
  const roomId = useStore((s) => s.modalRoom);
  const channel = useStore((s) => channelById(s, s.modalRoom));
  const [question, setQuestion] = useState("");
  const [answers, setAnswers] = useState(["", ""]);
  const [disclosed, setDisclosed] = useState(true);
  const [multiple, setMultiple] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const list = useRef<HTMLOListElement>(null);
  const id = useId();
  if (!roomId) return null;
  const filled = answers.filter((a) => a.trim());
  const ready = !!question.trim() && filled.length >= POLL_MIN && !busy;

  const setAnswer = (i: number, text: string) => setAnswers((all) => all.map((a, j) => (j === i ? text : a)));
  const add = () => {
    setAnswers((all) => [...all, ""]);
    // Le focus va dans la réponse ajoutée.
    requestAnimationFrame(() => list.current?.querySelector<HTMLInputElement>("li:last-child input")?.focus());
  };
  const remove = (i: number) => {
    setAnswers((all) => all.filter((_, j) => j !== i));
    // Le bouton disparaît avec sa réponse : le focus va à la réponse d’avant (#666).
    const target = Math.max(0, i - 1);
    requestAnimationFrame(() => list.current?.querySelectorAll<HTMLInputElement>("li input")[target]?.focus());
  };
  const submit = async () => {
    if (!ready) return;
    setBusy(true);
    setError(null);
    const failure = await createPoll(roomId, {
      question,
      answers: filled,
      disclosed,
      maxSelections: multiple ? filled.length : 1,
    });
    setBusy(false);
    if (failure) setError(failure);
  };

  return (
    <Overlay label="Créer un sondage" top={56}>
      <div className="dialog">
        <DialogHead title="Créer un sondage" sub={channel ? sentence`Dans ${channelName(channel)}` : ""} />
        <form
          className="dialog-body poll-form"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          <div>
            <label htmlFor={`${id}-question`} className="label">
              Question
            </label>
            <input
              id={`${id}-question`}
              required
              className="field"
              value={question}
              autoFocus
              autoComplete="off"
              maxLength={340}
              placeholder="ex. : Quel jour pour le pot de fin d’année ?"
              onChange={(e) => setQuestion(e.target.value)}
            />
          </div>
          <fieldset className="poll-form-answers">
            <legend className="label">Réponses</legend>
            <ol ref={list}>
              {answers.map((a, i) => (
                <li key={i}>
                  <input
                    className="field"
                    value={a}
                    autoComplete="off"
                    maxLength={340}
                    aria-label={reponse(i + 1)}
                    // Le nom vient de l’attribut seul : le texte indicatif s’efface à la saisie,
                    // le title reprend l’étiquette, au survol (RGAA 11.1.3, #1471).
                    title={reponse(i + 1)}
                    placeholder={reponse(i + 1)}
                    onChange={(e) => setAnswer(i, e.target.value)}
                  />
                  {answers.length > POLL_MIN && (
                    <button
                      type="button"
                      className="icon-btn"
                      aria-label={`Retirer la réponse ${i + 1}`}
                      title="Retirer cette réponse"
                      onClick={() => remove(i)}
                    >
                      <IconClose size={16} />
                    </button>
                  )}
                </li>
              ))}
            </ol>
            {answers.length < POLL_MAX && (
              <button type="button" className="btn-link" onClick={add}>
                Ajouter une réponse
              </button>
            )}
          </fieldset>
          <fieldset className="poll-form-kind">
            <legend className="label">Votes</legend>
            <label className={`choice${disclosed ? " on" : ""}`}>
              <input type="radio" name={`${id}-kind`} checked={disclosed} onChange={() => setDisclosed(true)} />
              <span>
                <span className="choice-title">Visibles tout de suite</span>
                <span className="choice-desc">Chacun voit les résultats en votant.</span>
              </span>
            </label>
            <label className={`choice${!disclosed ? " on" : ""}`}>
              <input type="radio" name={`${id}-kind`} checked={!disclosed} onChange={() => setDisclosed(false)} />
              <span>
                <span className="choice-title">Visibles à la clôture</span>
                <span className="choice-desc">Les résultats restent cachés jusqu’à ce que vous closiez le sondage.</span>
              </span>
            </label>
          </fieldset>
          <label className="choice" style={{ border: "none", padding: 0 }}>
            <input type="checkbox" checked={multiple} onChange={(e) => setMultiple(e.target.checked)} />
            <span>
              <span className="choice-title">Plusieurs réponses possibles</span>
              <span className="choice-desc">Sinon, une seule réponse par personne.</span>
            </span>
          </label>
          {error && (
            <div className="row-error" role="alert">
              {error}
            </div>
          )}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Annuler
            </button>
            <button type="submit" className="btn btn-primary" disabled={!ready}>
              {busy ? "Envoi…" : "Créer le sondage"}
            </button>
          </div>
        </form>
      </div>
    </Overlay>
  );
}

/**
 * Choix d’un canal ou d’une conversation, par la recherche ou dans la liste, comme dans
 * « Aller à… » : « Transférer » (#616), et un partage reçu au téléphone (#962).
 */
export function ChannelPicker({
  label,
  placeholder,
  busy,
  blocked = () => null,
  onPick,
}: {
  label: string;
  placeholder: string;
  /** Ce qui se fait pendant l’attente, ou null. */
  busy: string | null;
  /** Pourquoi ce canal ne peut pas être choisi, ou null. */
  blocked?: (c: Channel) => string | null;
  /** Rend l’erreur à afficher, ou null. */
  onPick: (c: Channel) => Promise<string | null>;
}) {
  const channels = useStore((s) => s.channels);
  const teams = useStore((s) => s.teams);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  // Comme dans « Aller à… » : la destination choisie n’est dite qu’après une touche (#1744).
  const [told, setTold] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  const options = useMemo(() => {
    const words = fold(query.trim());
    return channels
      .filter((c) => !c.invited && (!words || fold(c.name).includes(words)))
      .sort(byRecency)
      .slice(0, 50);
  }, [channels, query]);
  const listField = useListField({
    list: `${id}-list`,
    chosen: told && options[index] ? `${id}-${index}` : undefined,
    index,
    count: options.length,
  });
  useEffect(() => setIndex(0), [query]);
  useEffect(() => {
    list.current?.querySelector(`[data-index="${index}"]`)?.scrollIntoView({ block: "nearest" });
  }, [index]);
  const where = (c: Channel) => (isDirect(c) ? (c.kind === "dm" ? "Message direct" : "Groupe") : (teams.find((t) => c.teamIds.includes(t.id))?.name ?? "Hors équipe"));

  const pick = async (c: Channel | undefined) => {
    if (!c || busy || blocked(c)) return;
    setError(null);
    setError(await onPick(c));
  };

  return (
    <>
      <div className="switch-input">
        <IconSearch size={18} />
        <label htmlFor={`${id}-search`} className="sr-only">
          {label}
        </label>
        <input
          id={`${id}-search`}
          value={query}
          autoFocus
          autoComplete="off"
          spellCheck={false}
          // L’étiquette est masquée et le texte indicatif s’efface à la saisie : le title
          // la reprend, au survol (RGAA 11.1.3, #1471).
          title={label}
          placeholder={placeholder}
          {...listField}
          onChange={(e) => {
            setTold(true);
            setQuery(e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown" || e.key === "ArrowUp") setTold(true);
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setIndex((i) => Math.min(i + 1, options.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setIndex((i) => Math.max(i - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              void pick(options[index]);
            }
          }}
        />
      </div>
      <div className="switch-list" id={`${id}-list`} role="listbox" aria-label="Destinations" ref={list} onFocus={followFocus(setIndex)}>
        {options.length === 0 && <NoMatch className="forward-empty">Aucun canal ni conversation ne correspond.</NoMatch>}
        {options.map((c, i) => (
          <button
            key={c.id}
            id={`${id}-${i}`}
            data-index={i}
            type="button"
            role="option"
            tabIndex={-1}
            aria-selected={i === index}
            aria-disabled={blocked(c) !== null || undefined}
            className="switch-item switch-dest"
            onMouseMove={() => setIndex(i)}
            onClick={() => void pick(c)}
          >
            <ChannelIcon channel={c} />
            <span className="ellipsis grow">{channelName(c)}</span>
            <span className="switch-team">{blocked(c) ?? where(c)}</span>
          </button>
        ))}
      </div>
      {(busy || error) && (
        <div className="switch-foot" role="status">
          {busy ?? <span className="row-error">{error}</span>}
        </div>
      )}
    </>
  );
}

/**
 * Transférer un message (#616) : le choix du canal ou de la conversation, comme dans
 * « Aller à… » (flèches, Entrée). Le message repart tel quel, sans mention « Transféré »,
 * comme dans Tchap et Element. Une pièce jointe chiffrée ne va que vers un canal chiffré.
 */
function ForwardDialog() {
  const target = useStore((s) => s.forwarding);
  const [busy, setBusy] = useState(false);
  const id = useId();
  if (!target) return null;
  const blocked = (c: Channel) => (target.encryptedFile && !c.encrypted ? "Non chiffré" : null);

  const send = async (c: Channel) => {
    setBusy(true);
    const failure = await forwardTo(c.id);
    setBusy(false);
    return failure;
  };

  return (
    <Overlay label="Transférer le message" top={96}>
      <div className="dialog">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>Transférer le message</h2>
          </div>
          <button type="button" className="icon-btn icon-btn-lg" onClick={closeModal} aria-label="Fermer" title="Fermer">
            <IconClose />
          </button>
        </div>
        <div className="dialog-body forward-body">
          <blockquote className="confirm-quote">
            <Avatar id={target.sender} name={target.senderName} size={24} avatar={target.senderAvatar} />
            <div className="confirm-quote-body">
              <div className="confirm-quote-meta">
                <strong>{target.senderName}</strong>
                <MessageTime ts={target.ts} />
              </div>
              <div className="confirm-quote-text">{quotePreview(target.body)}</div>
            </div>
          </blockquote>
          {target.encryptedFile && (
            <p className="field-hint" style={{ margin: 0 }}>
              Ce fichier est chiffré : il ne peut aller que vers un canal ou une conversation chiffrés.
            </p>
          )}
        </div>
        <ChannelPicker
          label="Transférer vers"
          placeholder="Transférer vers un canal ou une personne…"
          busy={busy ? "Transfert…" : null}
          blocked={blocked}
          onPick={send}
        />
      </div>
    </Overlay>
  );
}

/** Une touche ou une suite de touches, pour le Mac ou pour Windows et Linux. */
const key = (mac: string, other: string) => (IS_MAC ? mac : other);

/** Les raccourcis d’Alpaga (#651), par thème, comme la liste de Mattermost (⌘/). */
const SHORTCUTS: { title: string; items: [keys: string[], what: string][] }[] = [
  {
    title: "Se déplacer",
    items: [
      [[key("⌘ K", "Ctrl K")], "Aller à un canal, une personne ou un message"],
      [[key("⌘ F", "Ctrl F")], "Chercher dans le canal ouvert"],
      [[key("⌘ ⇧ M", "Ctrl Maj M")], "Mentions récentes"],
      [[key("⌘ 1", "Ctrl 1"), key("⌘ 9", "Ctrl 9")], "De la première à la neuvième équipe"],
      [[key("⌥ ↓", "Alt ↓"), key("⌥ ↑", "Alt ↑")], "Canal suivant, canal précédent"],
      [[key("⌥ ⇧ ↓", "Alt Maj ↓"), key("⌥ ⇧ ↑", "Alt Maj ↑")], "Canal non lu suivant, précédent"],
      [[key("⌘ [", "Alt ←"), key("⌘ ]", "Alt →")], "Canal ouvert avant, canal ouvert après"],
      [[key("⌘ .", "Ctrl .")], "Fermer ou rouvrir le panneau de droite"],
      [[key("⌘ ⇧ L", "Ctrl Maj L")], "Revenir à la zone de saisie"],
      [["Tab"], "À la première pression : aller à la zone de saisie ou à la liste des canaux"],
      [["F6", "Maj F6"], "Zone suivante, précédente : équipes, canaux, messages, saisie, panneau de droite"],
      [["↑", "↓"], "Dans la liste des canaux : passer d’une ligne à l’autre"],
      [["Échap"], "Fermer une fenêtre, un menu ou le panneau de droite"],
    ],
  },
  {
    title: "Écrire",
    items: [
      [["Entrée"], "Envoyer le message"],
      [["Maj Entrée"], "Passer à la ligne"],
      [["↑"], "Dans une zone de saisie vide : modifier votre dernier message"],
      [["Maj ↑"], "Dans la zone de saisie vide du canal : répondre dans le fil du dernier message"],
      [["+:+1:"], "Envoyé seul : réagir au dernier message, ici avec 👍"],
      [[key("⌘ B", "Ctrl B"), key("⌘ I", "Ctrl I")], "Gras, italique"],
      [[key("⌘ ⇧ X", "Ctrl Maj X")], "Barré"],
      [[key("⌥ ⌘ K", "Ctrl Alt K")], "Lien"],
      [[key("⌘ ⇧ V", "Ctrl Maj V")], "Coller sans mise en forme"],
      [[key("⌘ U", "Ctrl U")], "Joindre un fichier"],
      [["@"], "Mentionner quelqu’un"],
      [[":pou"], "Proposer des emojis, ici 👍"],
    ],
  },
  {
    title: "Lire",
    items: [
      [["Maj Tab"], "Depuis la zone de saisie : aller au dernier message"],
      [["↑", "↓"], "Passer d’un message à l’autre"],
      [["Tab"], "Entrer dans les actions du message"],
      [["Maj F10"], "Ouvrir le menu du message choisi, comme un clic droit"],
      [["Échap"], "Revenir à la zone de saisie"],
      [[key("⌥ clic", "Alt clic")], "Sur un message : marquer comme non lu à partir de lui"],
    ],
  },
  {
    title: "Image en grand",
    items: [
      [["←", "→"], "Image précédente, suivante"],
      [["←", "→", "↑", "↓"], "Zoomée, la faire défiler"],
      [["+", "−"], "Zoomer, dézoomer"],
      [["0"], "Taille d’origine"],
    ],
  },
  {
    title: "Alpaga",
    items: [
      [[key("⌘ +", "Ctrl +"), key("⌘ −", "Ctrl −"), key("⌘ 0", "Ctrl 0")], "Agrandir, réduire le texte, taille réelle"],
      [[key("⌘ ,", "Ctrl ,")], "Réglages d’apparence"],
      [[key("⌘ /", "Ctrl /")], "Cette liste des raccourcis"],
      [[key("⌘ Q", "Ctrl Q")], "Quitter Alpaga"],
    ],
  },
];

/** La liste des raccourcis clavier (#651) : ⌘/ (Ctrl+/), menu du compte. */
function ShortcutsDialog() {
  return (
    <Overlay label="Raccourcis clavier" top={56}>
      <div className="dialog dialog-shortcuts">
        <DialogHead title="Raccourcis clavier" sub={IS_MAC ? "Sur Mac" : "Sous Windows et Linux"} />
        <div className="dialog-body">
          {SHORTCUTS.map((group) => (
            <section key={group.title} className="shortcut-group">
              <h3>{group.title}</h3>
              <dl>
                {group.items.map(([keys, what]) => (
                  <div key={what} className="shortcut">
                    <dt>
                      {keys.map((k, i) => (
                        <span key={k}>
                          {i > 0 && " "}
                          <kbd>{k}</kbd>
                        </span>
                      ))}
                    </dt>
                    <dd>{what}</dd>
                  </div>
                ))}
              </dl>
            </section>
          ))}
        </div>
      </div>
    </Overlay>
  );
}

/**
 * Photos et vidéos que le moteur n’a pas pu nettoyer de leur position (#450) : une
 * seule question pour toutes, avant de les envoyer. « Ne pas l’envoyer » a le focus,
 * et Échap ou un clic à côté valent ce choix : rien ne part, les fichiers restent
 * joints, et le focus revient à la zone de saisie.
 */
export function UncleanedFilesDialog() {
  const question = useStore((s) => s.uncleaned);
  const id = useId();
  if (!question) return null;
  const { names } = question;
  const one = names.length === 1;
  return (
    <Overlay label="Fichiers non nettoyés" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>
              {one ? "Envoyer ce fichier quand même ?" : `Envoyer ces ${names.length} fichiers quand même ?`}
            </h2>
          </div>
        </div>
        <div className="dialog-body" id={`${id}-text`}>
          <p>
            {one
              ? "Ce fichier n’a pas pu être nettoyé : il contient peut-être l’endroit où il a été pris."
              : "Ces fichiers n’ont pas pu être nettoyés : ils contiennent peut-être l’endroit où ils ont été pris."}
          </p>
          <ul className="uncleaned-files">
            {names.map((name, i) => (
              <li key={i}>{isolated(name)}</li>
            ))}
          </ul>
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={() => answerUncleaned(false)}>
            {one ? "Ne pas l’envoyer" : "Ne pas les envoyer"}
          </button>
          <button type="button" className="btn btn-danger" onClick={() => answerUncleaned(true)}>
            Envoyer quand même
          </button>
        </div>
      </div>
    </Overlay>
  );
}

// ---------------------------------------------------------------- La Suite numérique

/** Fenêtre ouverte sur un canal : son identifiant, son titre et s’il s’agit d’une conversation directe. */
function useModalChannel() {
  const roomId = useStore((s) => s.modalRoom ?? s.channelId);
  const channel = useStore((s) => channelById(s, s.modalRoom ?? s.channelId));
  const direct = channel?.kind === "dm" || channel?.kind === "group";
  return { roomId, where: channel ? channelName(channel) : "ce canal", direct };
}

function PinRightsNote({ where, what }: { where: ReactNode; what: string }) {
  return (
    <div className="note warn">
      <IconAlert />
      <span>
        Seuls les administrateurs de {where} peuvent épingler {what}. Vous pouvez quand même partager le lien dans la
        conversation.
      </span>
    </div>
  );
}

/** Canaux dont les épinglés ont déjà tardé une fois pendant cette session : on ne les attend plus (#1382). */
const gaveUpChannels = new Set<string>();
/** Dit à un lecteur d’écran tant que la recherche dure, et montré à l’écran (RGAA 7.5, #1382). */
const RECHERCHE = "Recherche d’une salle Visio déjà associée…";
/** Le temps de lire `RECHERCHE` : dit plus tôt, le résultat la couperait (#1870). */
const RECHERCHE_LUE_MS = 2500;

/**
 * Visio du canal : une salle Visio épinglée, que les membres rejoignent d’un
 * clic depuis l’en-tête. Le lien est envoyé dans le canal et épinglé : Tchap
 * le montre aussi.
 */
export function VisioDialog() {
  const { roomId, where, direct } = useModalChannel();
  const { visio, canPin, loaded, complete } = useChannelLinks(roomId);
  const [input, setInput] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Droit pas encore connu : on laisse essayer, le serveur tranchera.
  const mayPin = !loaded || canPin;
  const url = visioUrl(input);
  const room = visio?.suite?.room ?? null;
  const title = direct ? "Réunion Visio de la conversation" : "Réunion Visio du canal";
  // À l’ouverture, le focus va au bouton « Lancer » quand on sait qu’aucune salle n’est associée,
  // et au champ sinon : salle connue, ou épinglés pas encore tous lus — un bouton qui se montrerait
  // alors pourrait disparaître, et le focus avec lui (#1382).
  const [launchAtOpen] = useState(() => complete && !room);
  // Épinglés pas encore tous lus (#1382), et aucune salle connue : une salle est peut-être déjà
  // associée, on ne propose pas d’en lancer une autre tant qu’on ne sait pas. Une salle qui
  // arrive y met fin, sa lecture finie ou pas. Si rien n’arrive, lancer redevient possible au
  // bout d’un temps, une fois par canal et par session.
  const [gaveUpOn, setGaveUpOn] = useState<string | null>(null);
  const waitedEnough = gaveUpOn === roomId || (!!roomId && gaveUpChannels.has(roomId));
  useEffect(() => {
    if (complete || room || !roomId || gaveUpChannels.has(roomId)) return;
    const timer = window.setTimeout(() => {
      gaveUpChannels.add(roomId);
      setGaveUpOn(roomId);
    }, PINS_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [complete, room, roomId]);
  // Une fois la lecture dite finie pour ce canal, la fenêtre n’attend plus : un message qui
  // s’épingle ensuite la dit un instant inachevée, et « Lancer » qui a le focus ne doit pas
  // disparaître pour rien (#1382).
  const completeSeen = useRef(false);
  if (complete) completeSeen.current = true;
  const waiting = !!roomId && !complete && !room && !waitedEnough && !completeSeen.current;
  // Ce qu’il y a à dire du résultat, une fois qu’on le connaît ou qu’on a cessé de l’attendre.
  const result = room
    ? `Salle ${room} déjà associée à ${direct ? "cette conversation" : "ce canal"}.`
    : complete
      ? "Vous pouvez lancer une réunion Visio."
      : waitedEnough
        ? `Les messages épinglés de ${direct ? "cette conversation" : "ce canal"} tardent à arriver. Vous pouvez lancer une réunion Visio.`
        : null;
  // Annonces (RGAA 7.5), par la région de l’app : la recherche si elle dure, puis son résultat,
  // seulement quand la fenêtre a attendu. Le paragraphe visible n’est pas une région `status` :
  // montée avec son texte, elle n’est pas toujours lue, ou l’est deux fois (#1474).
  const waited = useRef(false);
  /** Quand la recherche a été dite ; 0 : elle a fini avant. */
  const searchSaidAt = useRef(0);
  useEffect(() => {
    if (!waiting) return;
    waited.current = true;
    const dit = window.setTimeout(() => {
      searchSaidAt.current = Date.now();
      announce(RECHERCHE);
    }, 500);
    return () => window.clearTimeout(dit);
  }, [waiting]);
  // Un résultat se dit une fois : la salle qui arrive met fin à l’attente et se dit, lue ou pas ;
  // la lecture finie ensuite n’a rien de nouveau. Après une attente abandonnée, seule une salle
  // qui arrive encore en est une.
  const said = useRef<string | null>(null);
  useEffect(() => {
    if (waiting || !waited.current || result === null || said.current === result) return;
    if (said.current !== null && !room) return;
    // Un autre résultat qui arrive pendant ce délai prend la place du premier ; la fenêtre fermée,
    // rien ne se dit plus.
    const dit = window.setTimeout(
      () => {
        said.current = result;
        announce(result);
      },
      Math.max(0, searchSaidAt.current + RECHERCHE_LUE_MS - Date.now()),
    );
    return () => window.clearTimeout(dit);
  }, [result, waiting, room]);
  // La salle arrive, et « Lancer » qui avait le focus disparaît : « Rejoindre » le prend, au lieu
  // de « Fermer », premier bouton de la fenêtre.
  const join = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    if (room && focusIsLost()) join.current?.focus();
  }, [room]);

  const finish = (failure: string | null) => {
    setBusy(false);
    if (failure) setError(failure);
    else closeModal();
  };
  const submit = async () => {
    if (!roomId || !url || busy) return;
    setBusy(true);
    setError(null);
    finish(mayPin ? await pinLink(roomId, url, title, visio?.eventId ?? null) : await shareLink(roomId, url, null));
  };
  const remove = async () => {
    if (!roomId || !visio || busy) return;
    setBusy(true);
    await setPinned(roomId, visio.eventId, false);
    finish(null);
  };
  // Visio en un clic (#840) : une salle tirée au hasard, son lien posé dans la conversation.
  const launch = async () => {
    if (!roomId || busy) return;
    setBusy(true);
    setError(null);
    finish(await startVisio(roomId));
  };

  return (
    <Overlay label={title} top={56}>
      <div className="dialog">
        <DialogHead title={title} sub={where} />
        <form
          className="dialog-body"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          {visio && room && (
            <div className="link-card">
              <ServiceMark service={visio.suite?.service ?? null} size={36} />
              <div className="link-card-text">
                <div className="link-card-title ellipsis">Salle {room}</div>
                <div className="link-card-sub">Épinglée : chacun la rejoint depuis l’en-tête.</div>
              </div>
              <button
                ref={join}
                type="button"
                className="btn btn-sm btn-primary"
                onClick={() => openExternal(visio.href)}
              >
                Rejoindre
              </button>
              {canPin && (
                <button type="button" className="btn btn-sm btn-secondary" disabled={busy} onClick={() => void remove()}>
                  Retirer
                </button>
              )}
            </div>
          )}
          {waiting && <p style={{ margin: 0 }}>{RECHERCHE}</p>}
          {!room && !waiting && (
            <div className="link-card">
              <div className="link-card-text">
                <div className="link-card-title">Lancer une réunion Visio maintenant</div>
                <div className="link-card-sub">
                  Alpaga pose dans {where} le lien d’une nouvelle salle Visio. Qui a ce lien peut y entrer.
                </div>
              </div>
              <button
                type="button"
                className="btn btn-sm btn-primary"
                autoFocus={launchAtOpen}
                disabled={busy}
                onClick={() => void launch()}
              >
                Lancer une réunion Visio
              </button>
            </div>
          )}
          {!mayPin ? (
            <PinRightsNote where={where} what="une réunion Visio" />
          ) : room ? (
            <p style={{ margin: 0 }}>Pour changer de salle, collez le lien d’une autre.</p>
          ) : (
            <p style={{ margin: 0 }}>
              Ou associez une salle à {where} : un bouton « Rejoindre la réunion Visio » apparaîtra en haut, pour
              tous ses membres. Le lien est aussi envoyé dans la conversation et épinglé : Tchap l’affiche dans ses
              messages épinglés.
            </p>
          )}
          <div>
            <label htmlFor="visio-link" className="label">
              Lien de la salle Visio
            </label>
            <input
              id="visio-link"
              className="field"
              value={input}
              autoFocus={!launchAtOpen}
              autoComplete="off"
              spellCheck={false}
              placeholder="https://visio.numerique.gouv.fr/abc-defg-hij"
              onChange={(e) => setInput(e.target.value)}
            />
            {/* L’erreur de saisie est dite sans couper la frappe (zone polie toujours montée). */}
            <div aria-live="polite">
              {input.trim() && !url && (
                <p className="row-error">Ce n’est pas un lien de salle Visio (visio.numerique.gouv.fr/abc-defg-hij).</p>
              )}
            </div>
            {input.trim() && !url ? null : (
              <p className="field-hint">
                Pas encore de salle ?{" "}
                <button type="button" className="btn-link" onClick={() => openExternal(VISIO_HOME)}>
                  Créez-la sur Visio
                </button>{" "}
                (dans votre navigateur), puis copiez son lien ici.
              </p>
            )}
          </div>
          {error && <p className="row-error" role="alert">{error}</p>}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Annuler
            </button>
            <button type="submit" className="btn btn-primary" disabled={!url || busy}>
              {busy ? "Envoi…" : !mayPin ? "Partager le lien" : room ? "Changer de salle" : "Épingler la réunion Visio"}
            </button>
          </div>
        </form>
      </div>
    </Overlay>
  );
}

/** Nouveau signet : un lien (Docs, Grist, n’importe quel site) épinglé sous l’en-tête du canal. */
export function BookmarkDialog() {
  const { roomId, where } = useModalChannel();
  const { canPin, loaded } = useChannelLinks(roomId);
  const [link, setLink] = useState("");
  const [title, setTitle] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const mayPin = !loaded || canPin;
  const url = webUrl(link);
  const service = url ? (suiteLink(url)?.service ?? null) : null;
  const name = title.trim() || null;

  const submit = async () => {
    if (!roomId || !url || busy) return;
    setBusy(true);
    setError(null);
    const failure = mayPin ? await pinLink(roomId, url, name) : await shareLink(roomId, url, name);
    setBusy(false);
    if (failure) setError(failure);
    else closeModal();
  };

  return (
    <Overlay label="Ajouter un signet" top={56}>
      <div className="dialog">
        <DialogHead title="Ajouter un signet" sub={where} />
        <form
          className="dialog-body"
          onSubmit={(e) => {
            e.preventDefault();
            void submit();
          }}
        >
          {mayPin ? (
            <p style={{ margin: 0 }}>
              Le lien apparaîtra sous l’en-tête de {where}, pour tous ses membres. Il est aussi envoyé dans la
              conversation et épinglé : Tchap l’affiche dans ses messages épinglés.
            </p>
          ) : (
            <PinRightsNote where={where} what="un signet" />
          )}
          <div>
            <label htmlFor="bookmark-link" className="label">
              Lien
            </label>
            <input
              id="bookmark-link"
              required
              className="field"
              value={link}
              autoFocus
              autoComplete="off"
              spellCheck={false}
              placeholder="https://docs.numerique.gouv.fr/docs/…"
              onChange={(e) => setLink(e.target.value)}
            />
            {/* L’erreur de saisie est dite sans couper la frappe (zone polie toujours montée). */}
            <div aria-live="polite">{link.trim() && !url && <p className="row-error">Ce n’est pas une adresse web.</p>}</div>
            {link.trim() && !url ? null : service ? (
              <p className="field-hint bookmark-hint">
                <ServiceMark service={service} size={16} />
                {service.item}
              </p>
            ) : (
              <p className="field-hint">
                Un document à créer ?{" "}
                {SUITE.filter((s) => s.id === "docs" || s.id === "grist").map((s, i) => (
                  <span key={s.id}>
                    {i > 0 && " ou "}
                    <button type="button" className="btn-link" onClick={() => openExternal(serviceHome(s))}>
                      {s.name}
                    </button>
                  </span>
                ))}{" "}
                s’ouvrent dans votre navigateur : copiez ensuite le lien du document ici.
              </p>
            )}
          </div>
          <div>
            <label htmlFor="bookmark-title" className="label">
              Titre <small>(facultatif)</small>
            </label>
            <input
              id="bookmark-title"
              className="field"
              value={title}
              maxLength={80}
              autoComplete="off"
              placeholder={service ? service.item : "Ex. : Compte rendu des réunions"}
              onChange={(e) => setTitle(e.target.value)}
            />
          </div>
          {error && <p className="row-error" role="alert">{error}</p>}
          <div className="dialog-foot" style={{ padding: "4px 0 20px" }}>
            <button type="button" className="btn btn-secondary" onClick={closeModal}>
              Annuler
            </button>
            <button type="submit" className="btn btn-primary" disabled={!url || busy}>
              {busy ? "Envoi…" : mayPin ? "Ajouter le signet" : "Partager le lien"}
            </button>
          </div>
        </form>
      </div>
    </Overlay>
  );
}
