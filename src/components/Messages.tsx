// Liste de messages : regroupement par auteur, séparateurs de jour, réactions, fils.

import {
  Fragment,
  memo,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { arrivedBelow, lastSeen, type Seen } from "../lib/arrived";
import { captionOf } from "../lib/attachments";
import { jumboEmoji } from "../lib/emoji";
import {
  formatCoordinates,
  formatUncertainty,
  formatDay,
  formatRelative,
  frenchList,
  mapLink,
  nameColor,
  needsIsolation,
  plural,
  stripBidiControls,
  stripReplyFallback,
} from "../lib/format";
import { backToComposer, focusIsLost, returnFocusTo } from "../lib/focus";
import { RichBody, type MessageLink, type MessageTarget } from "../lib/markdown";
import { onMessageListKey, useMessageList } from "../lib/messagelist";
import { reducedMotion } from "../lib/motion";
import {
  channelById,
  askDelete,
  askReminder,
  askForward,
  askReport,
  askReaders,
  askVersions,
  canReport,
  canSeeReaders,
  canSeeVersions,
  canForward,
  canDelete,
  canEdit,
  canReply,
  copyMessageLink,
  copyMessageText,
  discardMessage,
  getState,
  goToMessage,
  markUnreadFrom,
  openModal,
  resendMessage,
  savedKey,
  setPinned,
  setState,
  startEdit,
  startReply,
  tlKey,
  followsThread,
  followThread,
  toggleSaved,
  useStore,
} from "../lib/store";
import { openExternal } from "../lib/links";
import { PINNABLE, type DeviceWarning, type Message, type ReplyTo, type SharedLocation } from "../lib/types";
import { buildRows, byDay } from "../lib/rows";
import { openSheet } from "../mobile/nav";
import { IS_MOBILE } from "../mobile/platform";
import { MessageAttachment } from "./Attachments";
import { Composer } from "./Composer";
import { LinkedMessages } from "./LinkedMessages";
import { LinkPreviews } from "./LinkPreviews";
import { PollCard } from "./Polls";
import {
  IconAlert,
  IconArrowDown,
  IconBookmark,
  IconClock,
  IconBell,
  IconBellOff,
  IconHistory,
  IconCopy,
  IconFile,
  IconForward,
  IconLink,
  IconLock,
  IconMapPin,
  IconMore,
  IconPen,
  IconPin,
  IconQuoteReply,
  IconReply,
  IconSmile,
  IconTrash,
  IconUnread,
  IconUsers,
} from "./icons";
import { useReaderFall } from "./readerFall";
import { QuickReactions, ReactButton, ReactionChip } from "./Reactions";
import { LinkCards } from "./Suite";
import { usePersonCard } from "./PersonCard";
import { Avatar, isolated, MessageTime, sentence, useMenu } from "./ui";

function SystemLine({ items }: { items: Message[] }) {
  const shown = items.slice(0, 3).map((m) => m.body);
  const more = items.length - shown.length;
  return (
    <div className="msg-system">
      {/* Chaque changement porte un nom : isolé des autres s’il le faut (#333). */}
      {shown.some(needsIsolation)
        ? shown.map((body, i) => (
            <Fragment key={i}>
              {i > 0 && " · "}
              {isolated(body)}
            </Fragment>
          ))
        : shown.join(" · ")}
      {more > 0 && ` · et ${plural(more, "autre changement", "autres changements")}`}
    </div>
  );
}

const FILE_LABEL: Record<string, string> = { image: "Image", file: "Fichier", video: "Vidéo", audio: "Audio" };

/** Sous le texte : une carte par lien Visio, Docs… */
const cards = (links: MessageLink[]) => <LinkCards links={links} />;

function MessageContent({ m, roomId, threadRoot }: { m: Message; roomId: string; threadRoot: string | null }) {
  // Sous le texte : les messages visés par ses liens (#1814), les cartes de la Suite numérique, puis
  // les aperçus joints par l’expéditeur (#16).
  const after = (links: MessageLink[], targets: MessageTarget[]) => (
    <>
      <LinkedMessages targets={targets} />
      {cards(links)}
      <LinkPreviews eventId={m.eventId} previews={m.linkPreviews} />
    </>
  );
  // Vérifiée et avec la sauvegarde des clés (#551) : la clé de récupération n'apporterait rien.
  const verified = useStore((s) => s.session.kind !== "ready" || (s.session.verified && !s.session.keysMissing));
  switch (m.kind) {
    case "poll":
      if (m.poll) return <PollCard m={m} roomId={roomId} threadRoot={threadRoot} />;
      return <RichBody body={m.body} html={null} after={after} />;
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
    case "location":
      if (m.location) return <LocationCard location={m.location} />;
      return <RichBody body={m.body} html={null} after={after} />;
    case "image":
    case "file":
    case "video":
    case "audio": {
      if (m.attachment) {
        const caption = captionOf(m);
        return (
          <>
            <MessageAttachment m={m} attachment={m.attachment} />
            {caption && <RichBody body={caption} html={m.html} after={after} />}
          </>
        );
      }
      return (
        <div className="msg-file" title="Aperçu et téléchargement : bientôt disponibles">
          <IconFile />
          <span className="ellipsis">{m.body}</span>
          <small>{FILE_LABEL[m.kind]}</small>
        </div>
      );
    }
    case "emote":
      return (
        <RichBody
          body={stripReplyFallback(m.body)}
          html={m.html}
          prefix={<em className="emote-who">* {isolated(m.senderName)} </em>}
          after={after}
        />
      );
    case "notice":
      return (
        <div style={{ color: "var(--text-2)" }}>
          <RichBody body={stripReplyFallback(m.body)} html={m.html} after={after} />
        </div>
      );
    default: {
      const body = stripReplyFallback(m.body);
      const rich = <RichBody body={body} html={m.html} after={after} />;
      // Un à trois emojis seuls (#791) : en grand, comme dans Mattermost et Element.
      return jumboEmoji(body) ? <div className="msg-jumbo">{rich}</div> : rich;
    }
  }
}

/** Textes qui peuvent se replier (#789) : ni sondage, ni image, ni fichier. */
const FOLDABLE = new Set<Message["kind"]>(["text", "notice", "emote", "other"]);
/** Hauteur d'un message replié : une vingtaine de lignes (#789). */
const FOLD_HEIGHT = 420;

/**
 * Message très long (#789) : replié au-delà d'une vingtaine de lignes, comme dans Mattermost,
 * avec « Afficher plus » et « Afficher moins ». Il ne se replie que s'il dépasse nettement,
 * et se déplie quand le focus arrive sur un lien caché, ou quand « Aller au message » y mène
 * (`showMessage`, dans le store).
 */
function Foldable({ id, children }: { id: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const more = useRef<HTMLButtonElement>(null);
  const [long, setLong] = useState(false);
  const [open, setOpen] = useState(false);
  useLayoutEffect(() => {
    const el = content.current;
    if (!el) return;
    const measure = () => setLong(el.offsetHeight > FOLD_HEIGHT * 1.25);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const folded = long && !open;
  return (
    <>
      <div
        ref={box}
        id={`${id}-fold`}
        className={folded ? "msg-fold folded" : "msg-fold"}
        style={folded ? { maxHeight: FOLD_HEIGHT } : undefined}
        onFocus={(e) => {
          // Un lien sous le pli prend le focus : le message se déplie (RGAA 10.2).
          const shown = box.current?.getBoundingClientRect();
          if (folded && shown && e.target.getBoundingClientRect().bottom > shown.bottom) setOpen(true);
        }}
      >
        <div ref={content}>{children}</div>
      </div>
      {long && (
        <button
          ref={more}
          type="button"
          className="btn-link msg-more"
          aria-expanded={open}
          aria-controls={`${id}-fold`}
          onClick={() => {
            setOpen(!open);
            // Replié de nouveau : le bouton reste en vue, sous le pli.
            if (open) requestAnimationFrame(() => more.current?.scrollIntoView({ block: "nearest" }));
          }}
        >
          {open ? "Afficher moins" : "Afficher plus"}
        </button>
      )}
    </>
  );
}

/**
 * Position partagée depuis Tchap ou Element (#782) : ses coordonnées, et un lien vers
 * OpenStreetMap. Aucune carte n’est chargée à l’affichage : rien ne part vers un service
 * tiers avant le clic. La carte reprend la forme de celle d’un fichier.
 */
function LocationCard({ location: { latitude, longitude, uncertainty } }: { location: SharedLocation }) {
  const coordinates = formatCoordinates(latitude, longitude);
  const precision = formatUncertainty(uncertainty);
  return (
    <div className="attachment">
      <span className="attachment-type" aria-hidden="true">
        <IconMapPin size={20} />
      </span>
      <span className="attachment-text">
        <span className="attachment-name">Position partagée</span>
        <span className="attachment-meta">
          {coordinates}
          {precision && ` · ${precision}`}
        </span>
      </span>
      <button
        type="button"
        className="icon-btn"
        aria-label={`Voir la position ${coordinates} sur OpenStreetMap`}
        title="Voir sur OpenStreetMap"
        onClick={() => openExternal(mapLink(latitude, longitude))}
      >
        <IconLink />
      </button>
    </div>
  );
}

/**
 * Message auquel celui-ci répond (#602), cité au-dessus du texte comme dans Tchap : son auteur
 * et deux lignes au plus. Les lecteurs d’écran entendent « En réponse à … : … ».
 */
function ReplyQuote({ reply, roomId, threadRoot }: { reply: ReplyTo; roomId: string; threadRoot: string | null }) {
  const text =
    reply.state === "missing"
      ? "Message introuvable"
      : reply.state === "loading"
        ? "Recherche du message cité…"
        : (reply.excerpt ?? "Message");
  const content = (
    <>
      {reply.senderName ? (
        <>
          <span className="sr-only">En réponse à </span>
          <span className="msg-reply-who">{isolated(reply.senderName)}</span>
          <span className="sr-only">{"\u00a0: "}</span>
        </>
      ) : (
        <span className="sr-only">{"En réponse à un message\u00a0: "}</span>
      )}
      {/* « Recherche… » et « introuvable » : un état, pas un extrait du message cité. */}
      <span className={`msg-reply-text${reply.state === "ready" ? "" : " msg-reply-state"}`}>{isolated(text)}</span>
    </>
  );
  // Un clic mène au message cité (#614), dans le canal ou dans le fil.
  return (
    <blockquote className="msg-reply">
      {reply.state === "missing" ? (
        content
      ) : (
        <button
          type="button"
          className="msg-reply-link"
          title="Aller au message cité"
          onClick={() => void goToMessage(roomId, reply.eventId, threadRoot)}
        >
          {/* L'action dans le nom du bouton, pas seulement dans l'infobulle. */}
          <span className="sr-only">Aller au message cité : </span>
          {content}
        </button>
      )}
    </blockquote>
  );
}

/** Pastilles « Lu par » montrées. Sur téléphone, une seule et « +N » : la place gardée à droite du texte reste petite. */
const SHOWN_READERS = IS_MOBILE ? 1 : 3;

/**
 * Personnes arrêtées sur ce message : trois pastilles, les autres comptées. Un clic ouvre la liste
 * entière (#2010). Pas d’arrêt de Tab ici, il y en aurait un par message : au clavier, la liste
 * s’ouvre par les actions du message.
 */
function Readers({ m, roomId, threadRoot }: { m: Message; roomId: string; threadRoot: string | null }) {
  const shown = m.readers.slice(0, SHOWN_READERS);
  const more = m.readersCount - shown.length;
  const unnamed = m.readersCount - m.readers.length;
  // Une infobulle ne peut pas isoler un nom : on y retire ce qui force le sens d’écriture (#333).
  const names = m.readers.map((r) => stripBidiControls(r.name));
  if (unnamed > 0) names.push(plural(unnamed, "autre personne", "autres personnes"));
  const label = `Lu par ${frenchList(names)}`;
  return (
    <button
      type="button"
      tabIndex={-1}
      className="readers"
      aria-label={label}
      aria-haspopup="dialog"
      title={label}
      onClick={() => askReaders(roomId, threadRoot, m)}
    >
      {more > 0 && <span className="readers-more">+{more}</span>}
      {shown.map((r) => (
        <Avatar key={r.userId} id={r.userId} name={r.name} size={18} avatar={r.avatar} />
      ))}
    </button>
  );
}

/** Largeur du menu d’un message (`.msg-menu`). */
const MSG_MENU_WIDTH = 220;

/** Bouton « ⋯ » de la barre d’actions et son menu : modifier, copier le texte ou le lien, supprimer. */
/**
 * « (modifié) » ouvre l’historique des modifications (#965), comme dans Element. Tant que la
 * modification n’est pas partie, il n’y a rien à relire : un simple texte.
 */
function EditedMark({ roomId, m }: { roomId: string; m: Message }) {
  if (!canSeeVersions(m)) return <span className="msg-time">(modifié)</span>;
  return (
    <button
      type="button"
      className="msg-time msg-edited"
      title="Voir l’historique des modifications"
      onClick={() => askVersions(roomId, m)}
    >
      (modifié)
    </button>
  );
}

/** Là où le menu du système sert mieux que le nôtre (#2009) : copier un lien ou une image, corriger un mot. */
const SYSTEM_MENU = 'a[href], img:not(.avatar-img), video, audio, input, textarea, select, [contenteditable="true"], [role="dialog"]';

/** Ce point est sur du texte sélectionné. */
function onSelection(x: number, y: number): boolean {
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed || !selection.rangeCount) return false;
  const boxes = [...selection.getRangeAt(0).getClientRects()];
  return boxes.some((box) => x >= box.left && x <= box.right && y >= box.top && y <= box.bottom);
}

/** Menu ouvert par un clic droit ou au clavier sur le message (#2009) : à cet endroit. Null : par son bouton. */
type MenuSpot = { x: number; y: number } | null;

function MessageMenu({
  m,
  roomId,
  threadRoot,
  menu,
  spot,
  onSpot,
  row,
}: {
  m: Message;
  roomId: string;
  threadRoot: string | null;
  menu: ReturnType<typeof useMenu>;
  spot: MenuSpot;
  onSpot: (spot: MenuSpot) => void;
  /** Le message : ouvert sur lui, le menu lui rend le focus. */
  row: RefObject<HTMLElement | null>;
}) {
  const { open, setOpen, ref } = menu;
  const deletable = useStore((s) => canDelete(s, roomId, m));
  const editable = canEdit(m);
  // Menu fixe, sous le bouton, bord droit aligné ; au-dessus s’il n’a pas la place dessous.
  const [pos, setPos] = useState({ left: 0, top: 0 });
  const button = useRef<HTMLButtonElement>(null);
  /** Ouvert au clavier : le focus va sur la première entrée. */
  const byKeyboard = useRef(false);
  const forwardable = canForward(m);
  const reportable = canReport(m);
  // « Marquer comme non lu » à partir de ce message (#741) : dans le canal, pas dans un fil.
  const unreadable = !threadRoot && !!m.eventId && !m.sendState;
  // Suivre le fil ou non (#1773) : sur le message qui l’a lancé, dans le canal ou en tête du fil.
  const startsThread = !!m.eventId && (!!m.thread || m.eventId === threadRoot);
  const followed = useStore((s) => startsThread && followsThread(s, roomId, m.eventId!));
  const items =
    (editable ? 1 : 0) +
    (m.body ? 1 : 0) +
    (m.eventId ? 2 : 0) +
    (canSeeVersions(m) ? 1 : 0) +
    (canSeeReaders(m) ? 1 : 0) +
    (unreadable ? 1 : 0) +
    (startsThread ? 1 : 0) +
    (forwardable ? 1 : 0) +
    (reportable ? 1 : 0) +
    (deletable ? 1 : 0);
  const height = items * 36 + (deletable ? 9 : 0) + 14;
  const box = useRef<HTMLDivElement>(null);

  // À l’endroit du clic, sans sortir de la fenêtre.
  useLayoutEffect(() => {
    if (!open || !spot || !box.current) return;
    const { width, height } = box.current.getBoundingClientRect();
    setPos({
      left: Math.max(8, Math.min(spot.x, window.innerWidth - width - 8)),
      top: Math.max(8, Math.min(spot.y, window.innerHeight - height - 8)),
    });
  }, [open, spot]);

  useEffect(() => {
    if (!open) return;
    if (spot || byKeyboard.current) ref.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
    // Échap ferme le menu, et seulement lui : ni le fil (raccourci global de App) ni une modification.
    const esc = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      if (ref.current?.contains(document.activeElement)) (spot ? row : button).current?.focus({ preventScroll: true });
      setOpen(false);
    };
    window.addEventListener("keydown", esc, true);
    return () => window.removeEventListener("keydown", esc, true);
  }, [open, ref, setOpen, spot, row]);

  const pick = (action: () => void) => () => {
    setOpen(false);
    // Avant le choix : la fenêtre qu’il ouvre rendra le focus au message en se fermant.
    if (spot) row.current?.focus({ preventScroll: true });
    action();
  };
  const eventId = m.eventId;
  return (
    <div ref={ref}>
      <button
        ref={button}
        type="button"
        className="icon-btn"
        aria-label="Plus d’actions"
        title="Plus d’actions"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          const below = box.bottom + 4 + height < window.innerHeight - 8;
          setPos({
            left: Math.max(8, box.right - MSG_MENU_WIDTH),
            top: below ? box.bottom + 4 : Math.max(8, box.top - 4 - height),
          });
          byKeyboard.current = e.detail === 0;
          onSpot(null);
          setOpen(!open);
        }}
      >
        <IconMore />
      </button>
      {open && (
        <div ref={box} className="menu menu-pop msg-menu" role="menu" aria-label="Actions du message" style={pos}>
          {editable && (
            <button type="button" role="menuitem" className="menu-item" onClick={pick(() => startEdit(roomId, threadRoot, m))}>
              <IconPen />
              Modifier
            </button>
          )}
          {m.body && (
            <button type="button" role="menuitem" className="menu-item" onClick={pick(() => void copyMessageText(m))}>
              <IconCopy />
              Copier le texte
            </button>
          )}
          {eventId && (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={pick(() => void copyMessageLink(roomId, eventId))}
            >
              <IconLink />
              Copier le lien
            </button>
          )}
          {eventId && (
            <button type="button" role="menuitem" className="menu-item" onClick={pick(() => askReminder(roomId, threadRoot, m))}>
              <IconClock />
              Me le rappeler…
            </button>
          )}
          {eventId && startsThread && (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              onClick={pick(() => void followThread(roomId, eventId, !followed))}
            >
              {followed ? <IconBellOff /> : <IconBell />}
              {followed ? "Ne plus suivre ce fil" : "Suivre ce fil"}
            </button>
          )}
          {canSeeVersions(m) && (
            <button type="button" role="menuitem" className="menu-item" onClick={pick(() => askVersions(roomId, m))}>
              <IconHistory />
              Historique des modifications
            </button>
          )}
          {canSeeReaders(m) && (
            <button type="button" role="menuitem" className="menu-item" onClick={pick(() => askReaders(roomId, threadRoot, m))}>
              <IconUsers />
              Lu par {plural(m.readersCount, "personne", "personnes")}
            </button>
          )}
          {unreadable && (
            <button
              type="button"
              role="menuitem"
              className="menu-item"
              title="Aussi ⌥ clic sur le message (Alt clic sous Windows et Linux)"
              onClick={pick(() => void markUnreadFrom(roomId, m))}
            >
              <IconUnread />
              Marquer comme non lu
            </button>
          )}
          {forwardable && (
            <button type="button" role="menuitem" className="menu-item" onClick={pick(() => askForward(roomId, threadRoot, m))}>
              <IconForward />
              Transférer…
            </button>
          )}
          {reportable && (
            <button type="button" role="menuitem" className="menu-item" onClick={pick(() => askReport(roomId, m))}>
              <IconAlert />
              Signaler…
            </button>
          )}
          {deletable && (
            <>
              <div className="menu-sep" />
              <button
                type="button"
                role="menuitem"
                className="menu-item menu-danger"
                onClick={pick(() => askDelete(roomId, threadRoot, m))}
              >
                <IconTrash />
                Supprimer
              </button>
            </>
          )}
        </div>
      )}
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
  /** Depuis quand date la dernière réponse du fil : « il y a 5 min ». */
  threadSince?: string;
}

/** Refusé par le serveur, un message reste sur l’appareil (#1940) : on le renvoie, ou on le supprime. */
function Unsent({ roomId, threadRoot, id, text }: { roomId: string; threadRoot: string | null; id: string; text: string }) {
  const [busy, setBusy] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const act = async (action: typeof resendMessage) => {
    if (busy) return;
    setBusy(true);
    // Les boutons partent avec l’échec : le focus doit aller ailleurs. Au téléphone, la zone de
    // saisie ouvrirait le clavier : il va à « Plus d’actions », du message renvoyé ou, supprimé,
    // du précédent. Choisi avant : la ligne peut partir la première.
    const mores = [...(box.current?.closest(".day-group")?.parentElement?.querySelectorAll<HTMLElement>(".m-msg-more") ?? [])];
    const here = mores.findIndex((more) => more.closest(".msg")?.contains(box.current));
    const more = action === discardMessage ? (mores[here - 1] ?? mores[here + 1]) : mores[here];
    const done = await action(roomId, threadRoot, id);
    setBusy(false);
    if (!done) return;
    if (!IS_MOBILE) backToComposer(tlKey(roomId, threadRoot));
    else if (focusIsLost() || box.current?.contains(document.activeElement)) more?.focus({ preventScroll: true });
  };
  return (
    <div ref={box} className="msg-state failed">
      Échec de l’envoi
      <button type="button" className="btn-link" aria-describedby={text} onClick={() => void act(resendMessage)}>
        Renvoyer
      </button>
      <button type="button" className="btn-link" aria-describedby={text} onClick={() => void act(discardMessage)}>
        Supprimer
      </button>
    </div>
  );
}

/** L’appareil qui a chiffré le message (#1730), avec les mots d’Element. */
const DEVICE_WARNINGS: Record<DeviceWarning, string> = {
  unsignedDevice: "Chiffré par un appareil non vérifié par son propriétaire.",
  unknownDevice: "Chiffré par un appareil inconnu ou supprimé.",
  mismatchedSender: "L’auteur affiché n’est pas le propriétaire de l’appareil qui a chiffré ce message.",
};

/**
 * Une ligne de la conversation. Refaite seulement si ses entrées changent (#1489) : `m` garde son
 * objet tant que le message est le même (`keepUnchanged`). Ce qui dépend d’autre chose, de l’heure
 * qu’il est par exemple, se lit donc par `useStore` ou arrive en entrée, comme `threadSince`.
 */
export const MessageItem = memo(function MessageItem({
  m,
  grouped,
  roomId,
  threadRoot,
  avatarSize,
  onOpenThread,
  threadSince,
}: ItemProps) {
  // Réponses non lues dans le fil de ce message (accusés de lecture du fil).
  const threadUnread = useStore(
    (s) => !threadRoot && !!m.eventId && !!channelById(s, roomId)?.unreadThreads.includes(m.eventId),
  );
  const saved = useStore((s) => s.saved.some((x) => x.key === savedKey(m)));
  const pinned = useStore((s) => !!m.eventId && !!s.pins[roomId]?.items.some((p) => p.eventId === m.eventId));
  const canPin = useStore((s) => !!s.pins[roomId]?.canPin) && !!m.eventId && PINNABLE.has(m.kind);
  const redacted = m.kind === "redacted";
  const canAct = !!m.eventId && !redacted;
  const editingThis = useStore((s) => !!m.eventId && s.editing[tlKey(roomId, threadRoot)]?.eventId === m.eventId);
  const menu = useMenu();
  const [spot, setSpot] = useState<MenuSpot>(null);
  /** Le bouton droit s’est abaissé sur du texte déjà sélectionné. */
  const onSelected = useRef(false);
  // Fiche de l’auteur (#503, #531) : son nom et son avatar l’ouvrent.
  const author = usePersonCard({ userId: m.sender, name: m.senderName, avatar: m.senderAvatar });
  /** Sélecteur d’emoji ouvert pour réagir (#299) : la barre reste visible, comme pour le menu. */
  const [picking, setPicking] = useState(false);
  // Densité compacte (#793) : l’heure dans la marge à la place de l’avatar, le nom sur la
  // ligne du texte.
  const compact = useStore((s) => s.compact);
  const nameColors = useStore((s) => s.nameColors);
  // Supprimé, le message perd « Plus d’actions » (#995, et #1917 au bureau). Si ce bouton avait le
  // focus, il passe au message : on garde sa place, et le lecteur d’écran lit « Message supprimé ».
  // La fenêtre « Supprimer le message ? » encore ouverte l’y rendra en se fermant.
  const row = useRef<HTMLDivElement>(null);
  const wasRedacted = useRef(redacted);
  // Lu avant que le bouton parte : un focus qui n’était déjà nulle part, ou ailleurs, ne vient pas
  // au message, et la liste ne défile pas jusqu’à lui.
  const hadFocus = redacted && !wasRedacted.current && !!row.current?.contains(document.activeElement);
  useLayoutEffect(() => {
    if (redacted && !wasRedacted.current && row.current) {
      const { deleting } = getState();
      if (hadFocus && focusIsLost()) {
        if (IS_MOBILE) row.current.tabIndex = -1;
        row.current.focus({ preventScroll: true });
      } else if (!IS_MOBILE && deleting?.eventId === m.eventId && deleting?.threadRoot === threadRoot) {
        returnFocusTo(row.current);
      }
    }
    wasRedacted.current = redacted;
  }, [redacted, hadFocus, m.eventId, threadRoot]);
  const classes = [
    "msg",
    compact && "compact",
    grouped && "grouped",
    m.highlighted && "highlight",
    m.sendState === "sending" && "pending",
    editingThis && "editing",
    (menu.open || picking) && "menu-open",
  ]
    .filter(Boolean)
    .join(" ");
  const reactions =
    m.reactions.length > 0 ? (
      <div className="reactions">
        {m.reactions.map((r) => (
          <ReactionChip key={r.key} roomId={roomId} threadRoot={threadRoot} m={m} r={r} />
        ))}
        {canAct && !IS_MOBILE && (
          <ReactButton
            roomId={roomId}
            threadRoot={threadRoot}
            m={m}
            label="Ajouter une réaction"
            className="reaction reaction-add"
            onOpen={setPicking}
          >
            <IconSmile size={14} />
            <span aria-hidden="true">+</span>
          </ReactButton>
        )}
      </div>
    ) : null;
  const threadLink =
    m.thread && onOpenThread ? (
      <button type="button" className={`thread-link${threadUnread ? " unread" : ""}`} onClick={() => onOpenThread(m)}>
        <IconReply size={14} />
        <span className="thread-count">{plural(m.thread.count, "réponse", "réponses")}</span>
        {threadUnread && <span className="card-new">Nouvelles réponses</span>}
        <span className="thread-last">
          {threadSince ? `Dernière réponse ${threadSince}` : ""}
          {m.thread.latestSender ? sentence` · ${m.thread.latestSender}` : ""}
        </span>
      </button>
    ) : null;
  // Les lecteurs se placent à droite de la dernière ligne (fil ou réactions).
  const readers = m.readersCount > 0 ? <Readers m={m} roomId={roomId} threadRoot={threadRoot} /> : null;
  // Sur le bureau, le message est un arrêt du clavier (#133, messagelist.ts) : un lecteur
  // d'écran y annonce l'auteur, l'heure et le texte.
  const id = useId();
  const keyboard = !IS_MOBILE;
  // Message regroupé : ni nom ni heure au-dessus de lui, « (modifié) » suit alors son texte (#975).
  const editedBelow = grouped && m.edited;
  const head = grouped
    ? `${id}-who ${id}-when ${editedBelow ? `${id}-edited ` : ""}${id}-text`
    : compact
      ? `${id}-meta ${id}-when ${id}-text`
      : `${id}-meta ${id}-text`;
  const label = m.deviceWarning ? `${head} ${id}-device` : head;
  // Le menu du message, par un clic droit ou au clavier (#2009). Au téléphone, l’appui long.
  const hasMenu = keyboard && canAct && !editingThis;
  const openMenuAt = (x: number, y: number) => {
    setSpot({ x, y });
    menu.setOpen(true);
  };
  return (
    <div
      ref={row}
      className={classes}
      data-id={m.id}
      data-event-id={m.eventId ?? undefined}
      role={keyboard ? "article" : undefined}
      aria-roledescription={keyboard ? "message" : undefined}
      aria-labelledby={keyboard ? label : undefined}
      tabIndex={keyboard ? -1 : undefined}
      onClick={(e) => {
        // ⌥ clic (Alt clic ailleurs) : « Marquer comme non lu » à partir de ce message (#741).
        if (!e.altKey || e.metaKey || e.ctrlKey || e.shiftKey || threadRoot || !m.eventId || m.sendState) return;
        e.preventDefault();
        void markUnreadFrom(roomId, m);
      }}
      onMouseDownCapture={(e) => {
        // Lu dès l’appui : sur Mac, le clic droit sélectionne ensuite de lui-même le mot visé.
        onSelected.current = (e.button === 2 || e.ctrlKey) && onSelection(e.clientX, e.clientY);
      }}
      onContextMenu={(e) => {
        const selected = onSelected.current;
        onSelected.current = false;
        const target = e.target as Element;
        // La fiche d’une personne est dans le message pour React, pas dans la page.
        if (!hasMenu || !e.currentTarget.contains(target)) return;
        // Sur notre menu, ou juste après la touche Menu, qui l’a déjà ouvert : rien de plus.
        if (target.closest('[role="menu"]')) return e.preventDefault();
        const own = target.closest(SYSTEM_MENU);
        if (selected || (own && e.currentTarget.contains(own))) return;
        e.preventDefault();
        if (onSelection(e.clientX, e.clientY)) window.getSelection()?.removeAllRanges();
        openMenuAt(e.clientX, e.clientY);
      }}
      onKeyDown={(e) => {
        // Touche Menu et Maj F10, sur le message choisi au clavier. Sur Mac, rien d’autre n’y répond.
        const asked = e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey);
        if (!asked || !hasMenu || e.target !== e.currentTarget) return;
        e.preventDefault();
        const line = e.currentTarget.getBoundingClientRect();
        openMenuAt(line.left + 24, line.bottom);
      }}
    >
      <div className="msg-gutter" style={compact ? undefined : { width: avatarSize }}>
        {grouped || compact ? (
          <MessageTime id={`${id}-when`} ts={m.ts} />
        ) : (
          // Doublon du nom pour la souris : hors du clavier et des lecteurs d’écran.
          <button type="button" className="person-avatar" tabIndex={-1} aria-hidden="true" {...author.trigger}>
            <Avatar id={m.sender} name={m.senderName} size={avatarSize} avatar={m.senderAvatar} />
          </button>
        )}
      </div>
      <div className="msg-body">
        {/* Message regroupé avec le précédent : son auteur, pour le lecteur d'écran seulement. */}
        {grouped && keyboard && (
          <span id={`${id}-who`} hidden>
            {m.senderName}
          </span>
        )}
        {!grouped && (
          <div className="msg-meta" id={`${id}-meta`}>
            <button
              type="button"
              ref={author.nameRef}
              className="msg-name person-name"
              style={nameColors ? { color: nameColor(m.sender) } : undefined}
              {...author.trigger}
            >
              {m.senderName}
            </button>
            {!compact && <MessageTime className="msg-time" ts={m.ts} />}
            {m.edited && <EditedMark roomId={roomId} m={m} />}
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
        {/* Sur téléphone, la modification se fait dans la zone de saisie du bas. */}
        {editingThis && !IS_MOBILE ? (
          <div className="msg-edit">
            <Composer
              draftKey={tlKey(roomId, threadRoot)}
              label="Modifier le message"
              placeholder=""
              inPlace
              roomId={roomId}
              threadRoot={threadRoot}
            />
          </div>
        ) : (
          <>
            <div id={`${id}-text`}>
              {m.replyTo && <ReplyQuote reply={m.replyTo} roomId={roomId} threadRoot={threadRoot} />}
              {FOLDABLE.has(m.kind) ? (
                <Foldable id={id}>
                  <MessageContent m={m} roomId={roomId} threadRoot={threadRoot} />
                </Foldable>
              ) : (
                <MessageContent m={m} roomId={roomId} threadRoot={threadRoot} />
              )}
            </div>
            {editedBelow && (
              <div id={`${id}-edited`}>
                <EditedMark roomId={roomId} m={m} />
              </div>
            )}
          </>
        )}
        {/* Pendant l’envoi, la couleur atténuée (.pending) suffit : une ligne qui
            apparaît puis disparaît fait bouger le message (#765). Les lecteurs
            d’écran gardent l’état, sans place prise à l’écran. */}
        {m.sendState === "sending" && <span className="sr-only">Envoi…</span>}
        {m.deviceWarning && (
          <div id={`${id}-device`} className={`msg-state device${m.deviceWarning === "mismatchedSender" ? " mismatched" : ""}`}>
            <IconAlert size={12} />
            {DEVICE_WARNINGS[m.deviceWarning]}
          </div>
        )}
        {m.sendState === "failed" && <Unsent roomId={roomId} threadRoot={threadRoot} id={m.id} text={`${id}-text`} />}
        {threadLink && reactions}
        {(threadLink || reactions || readers) && (
          <div className="msg-foot">
            {threadLink ?? reactions}
            {readers}
          </div>
        )}
      </div>
      {author.card}
      {IS_MOBILE && !redacted && (
        // Les actions du message sans appui long (#197) : pour le clavier, et pour
        // VoiceOver et TalkBack, qui l'annoncent après le texte. Invisible au doigt.
        <button
          type="button"
          className="m-msg-more"
          aria-label="Plus d’actions"
          aria-haspopup="dialog"
          onClick={(e) => {
            e.currentTarget.closest(".msg")?.classList.add("pressed");
            openSheet({ kind: "message", roomId, threadRoot, messageId: m.id });
          }}
        >
          <IconMore />
        </button>
      )}
      {canAct && (
        <div className="acts">
          <QuickReactions roomId={roomId} threadRoot={threadRoot} m={m} />
          <ReactButton roomId={roomId} threadRoot={threadRoot} m={m} label="Réagir" className="icon-btn" onOpen={setPicking}>
            <IconSmile />
          </ReactButton>
          <span className="acts-sep" aria-hidden="true" />
          {canReply(m) && (
            <button
              type="button"
              className="icon-btn"
              aria-label="Répondre en citant"
              title="Répondre en citant, comme dans Tchap"
              onClick={() => startReply(roomId, threadRoot, m)}
            >
              <IconQuoteReply />
            </button>
          )}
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
              // Le nom dit l’état : pas d’aria-pressed, qui ferait lire « Retirer…, activé » (#1462).
              aria-label={pinned ? "Retirer des épinglés" : "Épingler au canal"}
              title={pinned ? "Retirer des épinglés" : "Épingler au canal (ses liens deviennent des signets)"}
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
            onClick={() => toggleSaved(roomId, threadRoot, m)}
          >
            <IconBookmark />
          </button>
          <MessageMenu m={m} roomId={roomId} threadRoot={threadRoot} menu={menu} spot={spot} onSpot={setSpot} row={row} />
        </div>
      )}
    </div>
  );
});

interface ListProps {
  roomId: string;
  threadRoot: string | null;
  items: Message[];
  avatarSize?: number;
  after?: number;
  onOpenThread?: (m: Message) => void;
  /** Premier message nouveau : le repère « Nouveaux messages » se pose avant lui (#358). */
  newFrom?: string | null;
}

/** Ligne rouge avant le premier message arrivé depuis la dernière lecture (#358). */
function NewMessagesLine() {
  return (
    <div className="new-line" role="separator" aria-label="Nouveaux messages">
      <span aria-hidden="true">Nouveaux messages</span>
    </div>
  );
}

export function MessageRows({ roomId, threadRoot, items, avatarSize = 36, after, onOpenThread, newFrom }: ListProps) {
  const jumps = !threadRoot && !IS_MOBILE;
  // La même fonction d’un rendu à l’autre : une nouvelle referait toutes les lignes.
  const latestOpen = useRef(onOpenThread);
  latestOpen.current = onOpenThread;
  const openStable = useCallback((m: Message) => latestOpen.current?.(m), []);
  const firstDay = useRef<HTMLDivElement>(null);
  useReaderFall(firstDay, `${roomId} ${threadRoot ?? ""}`, items, SHOWN_READERS);
  // Une liste par jour, après son séparateur (RGAA 9.3) : un lecteur d'écran annonce
  // le nombre de messages du jour, et passe de l'un à l'autre.
  return (
    <>
      {byDay(buildRows(items, after)).map(({ key, day, rows }, i) => (
        // Un bloc par jour : son séparateur reste collé en haut de la liste le temps de ses
        // messages, puis le jour suivant le pousse (#954).
        <div key={key} ref={i === 0 ? firstDay : undefined} className="day-group">
          {day && (
            // Dans un canal, au bureau, un clic sur le jour mène au choix d’une date (#968), comme
            // dans Element. Il reste un séparateur (RGAA 9.3, #954) : à la souris seulement, comme
            // les contrôles des messages non choisis (#133) ; au clavier, /date fait de même.
            <div
              className={`day${jumps ? " day-jump" : ""}`}
              role="separator"
              title={jumps ? "Aller à une date" : undefined}
              onClick={jumps ? () => openModal("go-to-date", roomId) : undefined}
            >
              <span>{formatDay(day.ts)}</span>
            </div>
          )}
          {rows.length > 0 && (
            <div role="list">
              {rows.map((row) => {
                // Dans l'élément de la liste, avant le message : la liste reste une liste.
                const first =
                  !!newFrom && (row.type === "system" ? row.items.some((m) => m.id === newFrom) : row.m.id === newFrom);
                return (
                  <div key={row.key} role="listitem">
                    {first && <NewMessagesLine />}
                    {row.type === "system" ? (
                      <SystemLine items={row.items} />
                    ) : (
                      <MessageItem
                        m={row.m}
                        grouped={row.grouped && !first}
                        roomId={roomId}
                        threadRoot={threadRoot}
                        avatarSize={avatarSize}
                        onOpenThread={onOpenThread && openStable}
                        threadSince={row.m.thread?.latestTs ? formatRelative(row.m.thread.latestTs) : undefined}
                      />
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      ))}
    </>
  );
}

/** En deçà, on est en bas de la conversation : les messages qui arrivent se voient. */
const NEAR_BOTTOM = 40;

/**
 * Zone défilante ancrée en bas (comme une messagerie) : charger l'historique
 * ne fait pas sauter l'affichage. `onBottom` dit, à chaque défilement et après
 * chaque rendu, si l'on est en bas (#358).
 */
export function BottomScroller({
  children,
  resetKey,
  onNearTop,
  onBottom,
  scrollerRef,
}: {
  children: ReactNode;
  resetKey: string;
  onNearTop: () => void;
  onBottom?: (atBottom: boolean) => void;
  scrollerRef?: RefObject<HTMLDivElement | null>;
}) {
  const own = useRef<HTMLDivElement>(null);
  const ref = scrollerRef ?? own;

  const check = () => {
    const el = ref.current;
    if (!el) return;
    const fromTop = el.scrollHeight - el.clientHeight - Math.abs(el.scrollTop);
    if (fromTop < 400) onNearTop();
    // Liste en colonne inversée : 0 en bas, négatif en remontant.
    onBottom?.(Math.abs(el.scrollTop) < NEAR_BOTTOM);
  };

  useLayoutEffect(() => {
    if (ref.current) ref.current.scrollTop = 0;
  }, [resetKey]);

  // Tant que l'écran n'est pas rempli, on charge l'historique.
  useEffect(check);
  useMessageList(ref);

  return (
    <div className="scroller" ref={ref} onScroll={check} onKeyDown={onMessageListKey}>
      <div className="scroller-inner">{children}</div>
    </div>
  );
}

/**
 * Zone défilante qui suit les nouveaux messages si l'on est déjà en bas (panneau du fil).
 * `onBottom` dit, à chaque défilement et à chaque nouveau message, si l'on est en bas (#358).
 */
export function FollowScroller({
  children,
  dep,
  onBottom,
  scrollerRef,
}: {
  children: ReactNode;
  dep: unknown;
  onBottom?: (atBottom: boolean) => void;
  scrollerRef?: RefObject<HTMLDivElement | null>;
}) {
  const own = useRef<HTMLDivElement>(null);
  const ref = scrollerRef ?? own;
  const stick = useRef(true);
  useLayoutEffect(() => {
    const el = ref.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
    onBottom?.(stick.current);
    // `onBottom` change à chaque rendu du panneau : seuls les nouveaux messages comptent ici.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dep]);
  useMessageList(ref);
  return (
    <div
      className="rhs-list"
      ref={ref}
      style={{ padding: "12px 0" }}
      onKeyDown={onMessageListKey}
      onScroll={() => {
        const el = ref.current;
        if (!el) return;
        stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 60;
        onBottom?.(stick.current);
      }}
    >
      {children}
    </div>
  );
}

/**
 * Messages des autres arrivés plus bas pendant qu'on lit plus haut (#358) : leur
 * nombre, et de quoi suivre la zone défilante (`onBottom`) ou repartir de zéro.
 * Le repère est le dernier message vu en étant vraiment en bas : un message qui
 * arrive juste avant que le défilement ne soit pris en compte compte quand même.
 */
export function useArrivedBelow(items: Message[]) {
  const [since, setSince] = useState<Seen | null>(null);
  const latest = useRef(items);
  latest.current = items;
  const seen = useRef(lastSeen(items));
  return {
    count: arrivedBelow(items, since),
    onBottom: (atBottom: boolean) => {
      if (atBottom) {
        seen.current = lastSeen(latest.current);
        setSince(null);
      } else setSince((current) => current ?? seen.current);
    },
    reset: () => setSince(null),
  };
}

/** Bonne vitesse pour ramener la conversation en bas : sans glissement si le système le demande. */
export const scrollBehavior = (): ScrollBehavior =>
  reducedMotion() ? "auto" : "smooth";

/**
 * Canal ouvert sur un ancien message (#614) : les nouveaux messages n’y arrivent pas. Ce bouton,
 * à la place de « ↓ N nouveaux messages », ramène au direct.
 */
export function BackToLive({ onJump }: { onJump: () => void }) {
  return (
    <div className="new-below">
      <button type="button" className="new-below-btn" onClick={onJump}>
        <IconArrowDown size={14} />
        Aller aux messages récents
      </button>
    </div>
  );
}

/**
 * « ↓ 2 nouveaux messages », sur le bas de la conversation, au-dessus de la zone de
 * saisie (#358, bureau). Rien quand on est en bas : les messages se voient arriver.
 * La Synthèse le reprend pour ses synthèses (`one`, `many`). `onJump` reçoit le bouton,
 * qui disparaît avec le saut.
 */
export function NewBelow({
  count,
  onJump,
  one = "nouveau message",
  many = "nouveaux messages",
}: {
  count: number;
  onJump: (button: HTMLButtonElement) => void;
  one?: string;
  many?: string;
}) {
  if (IS_MOBILE || count === 0) return null;
  return (
    <div className="new-below">
      <button type="button" className="new-below-btn" onClick={(e) => onJump(e.currentTarget)}>
        <IconArrowDown size={14} />
        {plural(count, one, many)}
      </button>
    </div>
  );
}
