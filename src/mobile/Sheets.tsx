// Feuilles d’actions (bas de l’écran) : message (appui long), qui a réagi (appui long sur
// une réaction), canal, équipe, lien.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { EmojiPicker } from "../components/EmojiPickerLazy";
import {
  IconAlert,
  IconHistory,
  IconAt,
  IconBell,
  IconBellOff,
  IconBookmark,
  IconCheck,
  IconClose,
  IconClock,
  IconCopy,
  IconForward,
  IconDownload,
  IconFile,
  IconFolder,
  IconGrid,
  IconLink,
  IconLogout,
  IconMessage,
  IconPen,
  IconPin,
  IconPlus,
  IconQuoteReply,
  IconReply,
  IconSettings,
  IconSmile,
  IconTrash,
  IconUnread,
  IconUserPlus,
  IconUsers,
  IconVideo,
} from "../components/icons";
import { PersonDetails, usePersonEmail, type PersonRef } from "../components/PersonCard";
import { useSharedChannels } from "../components/SharedChannels";
import { ServiceMark, useChannelLinks } from "../components/Suite";
import { Avatar, channelName } from "../components/ui";
import { captionOf, knownVerdict } from "../lib/attachments";
import { copyText } from "../lib/clipboard";
import { neighbours, returnFocusQuietly, useDialogFocus, useFocusHandoff } from "../lib/focus";
import { errorText, plural, quotePreview, stripReplyFallback } from "../lib/format";
import { linkDestination, openExternal } from "../lib/links";
import { LinkedText } from "../lib/markdown";
import { PINS_WAIT_MS, pinnedLinks, type PinnedLink } from "../lib/pinned";
import { messagePermalink, roomPermalink } from "../lib/permalinks";
import {
  channelById,
  askDelete,
  askForward,
  askReminder,
  askReport,
  askVersions,
  canForward,
  canHide,
  canReport,
  canSeeVersions,
  canCreateChannels,
  canDelete,
  canEdit,
  canReply,
  channelTitle,
  followsThread,
  followThread,
  getState,
  hasOtherReplies,
  isDirect,
  launchVisio,
  linkServers,
  loadNotificationPrefs,
  markUnreadFrom,
  notify,
  NOTIFY_CHOICES,
  NOTIFY_SCOPE,
  notifyLevels,
  notifyRefusal,
  notifySaved,
  notifyTitle,
  openFiles,
  openMembers,
  openModal,
  openPins,
  openChannel,
  openThread,
  placeChannel,
  ROOM_MENTION,
  roomMentionSaved,
  savedKey,
  sectionOrderOf,
  setChannelUnread,
  setConversationHidden,
  setNotifyMode,
  setPinned,
  setRoomMentionIgnored,
  startEdit,
  startReply,
  toggleSaved,
  tlKey,
  useStore,
} from "../lib/store";
import {
  addReaction,
  myUserId,
  reactedWith,
  reactors,
  reactorsText,
  sameReaction,
  toggleReaction,
  useQuickReactions,
} from "../lib/reactions";
import { PINNABLE, type Channel, type Message, type NotificationPrefs, type NotifyMode, type Section } from "../lib/types";
import { IconCamera, IconPhone, IconPhotos } from "./icons";
import { closeSheet, openSheet, useNav, type Sheet } from "./nav";
import { canSaveToDownloads, canShare, IconShare, saveToDownloads, shareAttachment } from "./keep";
import { LinkSheet } from "./LinkSheet";
import { SYSTEM_COPY_FEEDBACK } from "./platform";

function Action({ icon, label, onClick, danger }: { icon: ReactNode; label: ReactNode; onClick: () => void; danger?: boolean }) {
  return (
    <button
      type="button"
      className={`m-sheet-item${danger ? " danger" : ""}`}
      onClick={() => {
        closeSheet();
        onClick();
      }}
    >
      {icon}
      {label}
    </button>
  );
}

/** Le message visé, dans la timeline de la couche (fil) ou, à défaut, du canal. */
export function findMessage(roomId: string, threadRoot: string | null, id: string): { m: Message; threadRoot: string | null } | null {
  const s = getState();
  const inLayer = s.timelines[tlKey(roomId, threadRoot)]?.items.find((m) => m.id === id);
  if (inLayer) return { m: inLayer, threadRoot };
  const inChannel = s.timelines[tlKey(roomId, null)]?.items.find((m) => m.id === id);
  return inChannel ? { m: inChannel, threadRoot: null } : null;
}

function MessageSheet({ sheet }: { sheet: Extract<Sheet, { kind: "message" }> }) {
  // Suit les mises à jour (réactions) tant que la feuille est ouverte.
  useStore((s) => s.timelines);
  const found = findMessage(sheet.roomId, sheet.threadRoot, sheet.messageId);
  const saved = useStore((s) => (found ? s.saved.some((x) => x.key === savedKey(found.m)) : false));
  const deletable = useStore((s) => (found ? canDelete(s, sheet.roomId, found.m) : false));
  const pinned = useStore((s) => (found ? !!found.m.eventId && !!s.pins[sheet.roomId]?.items.some((p) => p.eventId === found.m.eventId) : false));
  const canPin = useStore((s) => (found ? !!s.pins[sheet.roomId]?.canPin && !!found.m.eventId && PINNABLE.has(found.m.kind) : false));
  const startsThread = !!found?.m.eventId && (!!found.m.thread || found.m.eventId === found.threadRoot);
  const followed = useStore((s) => startsThread && !!found?.m.eventId && followsThread(s, sheet.roomId, found.m.eventId));
  const quick = useQuickReactions(6);
  /** Réagir avec n’importe quel emoji (#299) : le sélecteur prend la place des actions. */
  const [picking, setPicking] = useState(false);
  const picker = useRef<HTMLDivElement>(null);
  // Le bouton touché disparaît : le focus va au sélecteur, pour VoiceOver et TalkBack.
  useEffect(() => {
    if (picking) picker.current?.focus();
  }, [picking]);
  if (!found) return null;
  const { m, threadRoot } = found;
  const canAct = !!m.eventId && m.kind !== "redacted";
  // Pièce jointe saine : la garder, par le système (#336).
  const keep = canAct && !!m.attachment && knownVerdict(m.eventId as string) === "clean" && canShare();
  const preview = (
    <div className="m-sheet-preview">
      <strong>{m.senderName}</strong>
      {/* Une pièce jointe : son nom entier (#1485). Un texte, lui, se lit dans la conversation. */}
      <span className={m.attachment ? "full-text" : "ellipsis"}>{quotePreview(m.body)}</span>
    </div>
  );
  // Supprimé pendant que la feuille est ouverte : plus rien à en faire (#995).
  if (m.kind === "redacted") return preview;
  if (picking && canAct)
    return (
      <>
        {preview}
        <div ref={picker} className="m-sheet-picker" tabIndex={-1}>
          <EmojiPicker
            label="Réagir avec un emoji"
            // La feuille donne elle-même le focus au cadre du sélecteur.
            focusOnOpen={false}
            onPick={(unicode, byKeyboard) => {
              // Au doigt après une recherche : le focus rendu (titre du canal) sans l’anneau du clavier.
              if (!byKeyboard) returnFocusQuietly();
              closeSheet();
              addReaction(sheet.roomId, threadRoot, m, unicode);
            }}
            onClose={() => setPicking(false)}
          />
        </div>
      </>
    );
  return (
    <>
      {preview}
      {canAct && (
        <div className="m-sheet-reactions" role="group" aria-label="Réagir">
          {quick.map((key) => {
            const mine = reactedWith(m, key);
            return (
              <button
                key={key}
                type="button"
                className={`m-sheet-emoji${mine ? " mine" : ""}`}
                aria-label={`Réagir ${key}`}
                aria-pressed={mine}
                onClick={() => {
                  closeSheet();
                  toggleReaction(sheet.roomId, threadRoot, m, key, true);
                }}
              >
                {key}
              </button>
            );
          })}
          <button
            type="button"
            className="m-sheet-emoji m-sheet-more-emoji"
            aria-label="Plus de réactions"
            aria-haspopup="dialog"
            onClick={() => setPicking(true)}
          >
            <IconSmile size={22} />
          </button>
        </div>
      )}
      {canReply(m) && (
        <Action
          icon={<IconQuoteReply size={20} />}
          label="Répondre en citant"
          onClick={() => startReply(sheet.roomId, threadRoot, m)}
        />
      )}
      {canAct && !sheet.threadRoot && m.eventId && (
        <Action icon={<IconReply size={20} />} label="Répondre dans le fil" onClick={() => void openThread(sheet.roomId, m.eventId as string)} />
      )}
      {keep && canSaveToDownloads() && (
        <Action
          icon={<IconDownload size={20} />}
          label="Enregistrer dans Téléchargements"
          onClick={() => void saveToDownloads(m.eventId as string)}
        />
      )}
      {keep && (
        <Action
          icon={<IconShare size={20} />}
          label={m.kind === "image" ? "Partager l’image" : "Partager le fichier"}
          onClick={() => void shareAttachment(m.eventId as string)}
        />
      )}
      {/* Une pièce jointe sans légende n’a que son nom de fichier : rien à copier (#336). */}
      {(m.attachment ? captionOf(m) : m.body) && (
        <Action
          icon={<IconCopy size={20} />}
          label="Copier le texte"
          onClick={() =>
            copyText(stripReplyFallback(m.body)).then(
              () => SYSTEM_COPY_FEEDBACK || notify("Texte copié."),
              (e) => notify(errorText(e)),
            )
          }
        />
      )}
      {/* Le lien du message (#958), comme au bureau (#938) : collé dans un document, il ouvre le message dans Tchap. */}
      {canAct && (
        <Action
          icon={<IconLink size={20} />}
          label="Copier le lien"
          onClick={() =>
            copyText(messagePermalink(sheet.roomId, m.eventId as string, linkServers(sheet.roomId))).then(
              () => SYSTEM_COPY_FEEDBACK || notify("Lien du message copié : collé dans un document, il ouvre le message dans Tchap."),
              (e) => notify(errorText(e)),
            )
          }
        />
      )}
      {canForward(m) && (
        <Action icon={<IconForward size={20} />} label="Transférer…" onClick={() => askForward(sheet.roomId, threadRoot, m)} />
      )}
      {canEdit(m) && (
        <Action icon={<IconPen size={20} />} label="Modifier" onClick={() => startEdit(sheet.roomId, threadRoot, m)} />
      )}
      {canAct && (
        <Action
          icon={<IconBookmark size={20} />}
          label={saved ? "Retirer des enregistrés" : "Enregistrer"}
          onClick={() => toggleSaved(sheet.roomId, threadRoot, m)}
        />
      )}
      {/* La même fenêtre des heures qu’au bureau (#699) ; le rappel vaut pour ce téléphone. */}
      {canAct && (
        <Action icon={<IconClock size={20} />} label="Me le rappeler…" onClick={() => askReminder(sheet.roomId, threadRoot, m)} />
      )}
      {/* Suivre le fil ou non (#1789), sur le message qui l’a lancé, comme au bureau (#1773). */}
      {canAct && startsThread && (
        <Action
          icon={followed ? <IconBellOff size={20} /> : <IconBell size={20} />}
          label={followed ? "Ne plus suivre ce fil" : "Suivre ce fil"}
          onClick={() => void followThread(sheet.roomId, m.eventId as string, !followed)}
        />
      )}
      {/* Les versions d’un message modifié (#965), comme « (modifié) » sur le message. */}
      {canSeeVersions(m) && (
        <Action
          icon={<IconHistory size={20} />}
          label="Historique des modifications"
          onClick={() => askVersions(sheet.roomId, m)}
        />
      )}
      {/* « Marquer comme non lu » à partir de ce message (#741, #958), comme au bureau : dans le canal, pas dans un fil. */}
      {canAct && !sheet.threadRoot && !m.sendState && (
        <Action
          icon={<IconUnread size={20} />}
          label="Marquer comme non lu"
          onClick={() => void markUnreadFrom(sheet.roomId, m)}
        />
      )}
      {/* Épingler au canal (#957), comme au bureau (#780) : pour qui peut épingler ; le nom dit l’état. */}
      {canPin && (
        <Action
          icon={<IconPin size={20} />}
          label={pinned ? "Retirer des épinglés" : "Épingler au canal"}
          onClick={() => void setPinned(sheet.roomId, m.eventId as string, !pinned)}
        />
      )}
      {/* Signaler à la modération de Tchap (#825), comme sur ordinateur (#784). */}
      {canReport(m) && (
        <Action icon={<IconAlert size={20} />} label="Signaler…" onClick={() => askReport(sheet.roomId, m)} />
      )}
      {deletable && (
        <Action
          icon={<IconTrash size={20} />}
          label="Supprimer"
          danger
          onClick={() => askDelete(sheet.roomId, threadRoot, m)}
        />
      )}
    </>
  );
}

/**
 * Qui a réagi avec un emoji (#300), à l’appui long sur la réaction : les autres dans
 * l’ordre de leurs réactions, puis vous, puis ceux que le moteur ne nomme pas.
 */
function ReactionsSheet({ sheet }: { sheet: Extract<Sheet, { kind: "reactions" }> }) {
  // Suit les mises à jour tant que la feuille est ouverte.
  useStore((s) => s.timelines);
  const me = useStore(myUserId);
  const myAvatar = useStore((s) => (s.session.kind === "ready" ? s.session.avatar : null));
  // Les initiales de votre avatar : votre nom, pas « Vous ».
  const myName = useStore((s) => (s.session.kind === "ready" ? s.session.displayName : "Vous"));
  const found = findMessage(sheet.roomId, sheet.threadRoot, sheet.messageId);
  const r = found?.m.reactions.find((x) => sameReaction(x.key, sheet.key));
  if (!found || !r) return <p className="m-sheet-preview">Plus personne n’a réagi avec {sheet.key}.</p>;
  const { others, mine, unnamed } = reactors(r, me);
  return (
    <>
      <div className="m-sheet-preview">
        <strong>
          {r.key} {plural(r.count, "personne", "personnes")}
        </strong>
        <span className="ellipsis">{quotePreview(found.m.body)}</span>
      </div>
      <ul className="m-sheet-people" aria-label={reactorsText(r, me)}>
        {others.map((p) => (
          <li key={p.userId} className="m-sheet-person">
            <Avatar id={p.userId} name={p.name} size={32} avatar={p.avatar} />
            <span className="full-text">{p.name}</span>
          </li>
        ))}
        {mine && me && (
          <li className="m-sheet-person">
            <Avatar id={me} name={myName} size={32} avatar={myAvatar} />
            <span>Vous</span>
          </li>
        )}
        {unnamed > 0 && (
          <li className="m-sheet-person m-sheet-person-more">
            {others.length || mine ? `et ${plural(unnamed, "autre", "autres")}` : plural(unnamed, "personne", "personnes")}
          </li>
        )}
      </ul>
    </>
  );
}

/** Où ranger un canal, dans l’ordre de la liste : Favoris, sections et Canaux, Basse priorité. */
function placeChoices(c: Channel, sections: Section[], order: string[]) {
  const current = c.favourite
    ? "fav"
    : c.section && sections.some((x) => x.id === c.section)
      ? c.section
      : c.lowPriority
        ? "low"
        : "none";
  const home = isDirect(c) ? "Messages directs" : "Canaux";
  const names = new Map(sections.map((x) => [x.id, x.name]));
  const middle = order.flatMap((id) => {
    if (id === "channels") return isDirect(c) ? [] : [{ id: "none", label: home }];
    if (id === "dms") return isDirect(c) ? [{ id: "none", label: home }] : [];
    const name = names.get(id);
    return name ? [{ id, label: name }] : [];
  });
  return { current, choices: [{ id: "fav", label: "Favoris" }, ...middle, { id: "low", label: "Basse priorité" }] };
}

/**
 * Notifications d’un canal (#500) : les quatre niveaux, « Ignorer les mentions @room » dans
 * un canal, puis l’état des notifications du téléphone. La feuille reste ouverte après un
 * choix, et « Fermer » la ferme : elle porte plusieurs réglages, et chacun est enregistré
 * aussitôt. Libellés et annonces sont ceux du magasin, communs avec le bureau.
 */
function NotifySheet({ roomId, titleId }: { roomId: string; titleId: string }) {
  const c = useStore((s) => channelById(s, roomId));
  const group = useRef<HTMLDivElement>(null);
  const [prefs, setPrefs] = useState<NotificationPrefs | null>(null);
  /** Le réglage enregistré, pour VoiceOver et TalkBack : à l’écran, la coche et l’interrupteur suffisent. */
  const [said, setSaid] = useState("");
  /** Le refus de chaque réglage : l’un ne fait pas taire l’autre, parti avant sa réponse. */
  const [errors, setErrors] = useState<{ level?: string; room?: string }>({});
  const open = useRef(true);
  const lastChoice = useRef<{ level?: object; room?: object }>({});
  // Le bouton « Notifications » touché a disparu : le focus va au niveau coché.
  useLayoutEffect(() => {
    group.current?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
  }, []);
  useEffect(() => {
    open.current = true;
    // Sans réponse du moteur, la rangée du téléphone ne dit pas d’état : elle ouvre quand même sa fenêtre.
    loadNotificationPrefs().then(
      (loaded) => open.current && setPrefs(loaded),
      () => {},
    );
    return () => {
      open.current = false;
    };
  }, []);
  if (!c) return null;
  /**
   * Envoie un réglage, puis dit ce qu’il est devenu. Le magasin se tait (`quiet`) : son
   * message bref passerait sous la feuille, et le refus serait lu deux fois. Au refus, il
   * a déjà remis l’état d’avant.
   */
  const save = async (setting: "level" | "room", send: () => Promise<string | null>, saved: string) => {
    const choice = {};
    lastChoice.current[setting] = choice;
    setSaid("");
    // Les refus affichés ont été lus ; celui d’un réglage encore en route s’affichera à sa réponse.
    setErrors({});
    const refusal = await send();
    // La feuille est fermée, ou ce même réglage est reparti depuis : c’est lui qui répondra.
    if (!open.current || lastChoice.current[setting] !== choice) return;
    if (refusal) setErrors((shown) => ({ ...shown, [setting]: notifyRefusal(refusal) }));
    else setSaid(saved);
  };
  const choose = (mode: NotifyMode | null) => {
    if (mode !== c.notify) void save("level", () => setNotifyMode(c.id, mode, true), notifySaved(c, mode));
  };
  // En sourdine, @room est sans objet : l’interrupteur reste atteignable et dit pourquoi.
  const muted = c.notify === "mute";
  const ignored = !muted && !!c.ignoreRoomMention;
  const toggleRoom = () => {
    if (!muted) void save("room", () => setRoomMentionIgnored(c.id, !ignored), roomMentionSaved(c, !ignored));
  };
  const off = prefs !== null && !prefs.enabled;
  return (
    <>
      <div className="m-sheet-title" id={titleId}>
        {notifyTitle(c)}
      </div>
      <p className="m-sheet-topic">{NOTIFY_SCOPE}</p>
      <div ref={group} role="radiogroup" aria-labelledby={titleId}>
        {notifyLevels(c).map((level) => {
          const key = `${titleId}-${level.mode ?? "default"}`;
          return (
            <button
              key={key}
              type="button"
              className="m-sheet-item"
              role="radio"
              aria-checked={level.mode === c.notify}
              // Le nom, puis sa ligne d’explication : un seul énoncé, le même partout.
              aria-labelledby={level.shortDesc ? `${key} ${key}-hint` : key}
              onClick={() => choose(level.mode)}
            >
              <span className="m-sheet-check">{level.mode === c.notify && <IconCheck size={18} />}</span>
              <span className="m-sheet-grow">
                <span id={key}>{level.shortTitle}</span>
                {level.shortDesc && (
                  <span className="m-sheet-sub" id={`${key}-hint`}>
                    {level.shortDesc}
                  </span>
                )}
              </span>
            </button>
          );
        })}
      </div>
      {!isDirect(c) && (
        <>
          <div className="m-sheet-sep" role="separator" />
          <button
            type="button"
            className="m-sheet-item"
            role="switch"
            aria-checked={ignored}
            // Inactif mais atteignable (#172) : VoiceOver et TalkBack lisent pourquoi.
            aria-disabled={muted || undefined}
            aria-labelledby={`${titleId}-room ${titleId}-room-hint`}
            onClick={toggleRoom}
          >
            <IconAt size={20} />
            <span className="m-sheet-grow">
              <span className="m-sheet-label" id={`${titleId}-room`}>
                {ROOM_MENTION.shortTitle}
              </span>
              <span className="m-sheet-sub" id={`${titleId}-room-hint`}>
                {muted ? ROOM_MENTION.shortMuted : ROOM_MENTION.shortDesc}
              </span>
            </span>
            <span className="m-switch" aria-hidden="true" />
          </button>
        </>
      )}
      {[errors.level, errors.room].map(
        (error) =>
          error && (
            <p key={error} className="m-sheet-error" role="alert">
              {error}
            </p>
          ),
      )}
      <div className="sr-only" role="status">
        {said}
      </div>
      <div className="m-sheet-sep" role="separator" />
      <button
        type="button"
        className="m-sheet-item"
        aria-haspopup="dialog"
        onClick={() => {
          closeSheet();
          openModal("notifications");
        }}
      >
        {off ? <IconBellOff size={20} /> : <IconPhone size={20} />}
        <span className="m-sheet-grow">Notifications de ce téléphone</span>{" "}
        {prefs && <span className={`m-sheet-value${off ? " warn" : ""}`}>{off ? "Coupées" : "Activées"}</span>}
      </button>
    </>
  );
}

function ChannelSheet({ roomId, fromList, onNotify }: { roomId: string; fromList?: boolean; onNotify: () => void }) {
  const c = useStore((s) => channelById(s, roomId));
  const sections = useStore((s) => s.sections);
  const order = useStore(sectionOrderOf);
  const [placing, setPlacing] = useState(false);
  // La réunion Visio du canal (#961), comme le bouton de l’en-tête au bureau (#843) : sa salle si
  // elle est associée, sinon en lancer une ; l’une ou l’autre s’ouvre dans le navigateur. Épinglés
  // pas encore tous lus (#1382), et aucune salle connue : une salle est peut-être associée, on
  // attend pour le savoir, cinq secondes au plus.
  const pins = useStore((s) => s.pins[roomId]);
  const { visio, bookmarks } = useMemo(() => pinnedLinks(pins?.items ?? []), [pins]);
  const salle = visio?.href ?? null;
  const [waitedEnough, setWaitedEnough] = useState(false);
  useEffect(() => {
    if (salle || pins?.complete) return;
    const timer = window.setTimeout(() => setWaitedEnough(true), PINS_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [salle, pins?.complete]);
  // Les choix d’une feuille sont des boutons radio, dans un groupe nommé par son titre
  // (#387) : une feuille est une fenêtre, pas un menu, et VoiceOver et TalkBack pouvaient
  // taire l’état coché d’un menuitemradio hors de son menu.
  const titleId = useId();
  // Un non-lu, une mention, ou le point des réponses de fil (#1786) : il y a de quoi marquer lu.
  const toRead = useStore((s) => !!c && (c.unread || c.mentions > 0 || hasOtherReplies(s, c)));
  if (!c) return null;
  const { current, choices } = placeChoices(c, sections, order);
  const label = choices.find((x) => x.id === current)?.label ?? "";
  if (placing)
    return (
      <>
        <div className="m-sheet-title" id={titleId}>
          Ranger {channelName(c)} dans
        </div>
        <div role="radiogroup" aria-labelledby={titleId}>
          {choices.map((choice) => (
            <button
              key={choice.id}
              type="button"
              className="m-sheet-item"
              role="radio"
              aria-checked={choice.id === current}
              onClick={() => {
                closeSheet();
                if (choice.id !== current) void placeChannel(c.id, choice.id);
              }}
            >
              <span className="m-sheet-check">{choice.id === current && <IconCheck size={18} />}</span>
              {choice.label}
            </button>
          ))}
        </div>
        <Action icon={<IconPlus size={20} />} label="Nouvelle section…" onClick={() => openModal("new-section", c.id)} />
      </>
    );
  // Depuis la liste, le canal n’est pas ouvert : les membres s’affichent une fois dedans.
  const members = () => (fromList ? void openChannel(c.id, true).then(() => openMembers("channel", false)) : openMembers("channel", false));
  // Fichiers du canal (#698) : le même panneau qu'au bureau, en couche.
  const files = () => (fromList ? void openChannel(c.id, true).then(() => openFiles(c.id)) : openFiles(c.id));
  // Les messages épinglés du canal (#957) : le même panneau qu'au bureau, en couche.
  const epingles = () => (fromList ? void openChannel(c.id, true).then(() => openPins(c.id)) : openPins(c.id));
  // Ses signets (#2044) : depuis la liste aussi, le canal s’ouvre d’abord, et ses épinglés se lisent.
  const signets = () => {
    const ouvrir = () => openSheet({ kind: "bookmarks", roomId: c.id });
    if (!fromList) return ouvrir();
    closeSheet();
    void openChannel(c.id, true).then(ouvrir);
  };
  // « Lancer » : la salle est tirée, son lien posé dans le canal, puis le navigateur l’ouvre (#961).
  const lancer = async () => {
    const issue = await launchVisio(c.id);
    if ("error" in issue) notify(issue.error);
    else openExternal(issue.url);
  };
  // Depuis la liste, le canal n’est pas ouvert et ses épinglés ne sont pas lus : il s’ouvre, et sa
  // feuille se rouvre, qui sait alors quoi proposer.
  const depuisLaListe = () => void openChannel(c.id, true).then(() => openSheet({ kind: "channel", roomId: c.id }));
  // Les épinglés sont lus, ou ont tardé assez : sans salle, on peut en lancer une. Depuis la liste,
  // rien ne se lit : le délai seul n'y suffit pas, le canal en a peut-être une.
  const pret = !!pins?.complete || (waitedEnough && !fromList);
  return (
    <>
      <div className="m-sheet-title">{channelTitle(c)}</div>
      {/* Ses adresses sont des liens (#2044), comme au bureau ; pas avant d’avoir accepté l’invitation. */}
      {c.topic && (
        <p
          className="m-sheet-topic"
          // Une personne ou un canal cité s’ouvre : la feuille ne reste pas par-dessus.
          onClick={(e) => {
            if ((e.target as Element).closest("a.pill")) closeSheet();
          }}
        >
          {c.invited ? c.topic : <LinkedText text={c.topic} />}
        </p>
      )}
      {/* Les signets (#2044) : une ligne présente dès l’ouverture, où seul le nombre arrive après coup. */}
      {!c.invited && (
        <button type="button" className="m-sheet-item" onClick={signets}>
          <IconBookmark size={20} />
          <span className="m-sheet-grow">{isDirect(c) ? "Signets" : "Signets du canal"}</span>
          <span className="m-sheet-value">{bookmarks.length || (pins?.complete ? "Aucun" : "")}</span>
        </button>
      )}
      {!c.invited && (
        <button type="button" className="m-sheet-item" onClick={() => setPlacing(true)}>
          <IconFolder size={20} />
          <span className="m-sheet-grow">Ranger dans…</span>
          <span className="m-sheet-value">{label}</span>
        </button>
      )}
      {!c.invited && (
        <button type="button" className="m-sheet-item" onClick={onNotify}>
          {c.notify === "mute" ? <IconBellOff size={20} /> : <IconBell size={20} />}
          <span className="m-sheet-grow">Notifications</span>
          <span className="m-sheet-value">{NOTIFY_CHOICES.find((x) => x.mode === c.notify)?.label}</span>
        </button>
      )}
      {/* Comme au bureau (#498, #537) : le canal entier, comme dans Element et Tchap web. */}
      {!c.invited &&
        (toRead ? (
          <Action icon={<IconCheck size={20} />} label="Marquer comme lu" onClick={() => void setChannelUnread(c.id, false)} />
        ) : (
          <Action icon={<IconMessage size={20} />} label="Marquer comme non lu" onClick={() => void setChannelUnread(c.id, true)} />
        ))}
      {!c.invited && (
        <Action icon={<IconUsers size={20} />} label={isDirect(c) ? "Participants" : "Membres du canal"} onClick={members} />
      )}
      {!c.invited && (
        <Action icon={<IconFile size={20} />} label={isDirect(c) ? "Fichiers partagés" : "Fichiers du canal"} onClick={files} />
      )}
      {!c.invited && (
        <Action icon={<IconPin size={20} />} label="Messages épinglés" onClick={epingles} />
      )}
      {/* Comme au bureau ; une conversation privée n’en propose pas. */}
      {!isDirect(c) && !c.invited && (
        <Action
          icon={<IconLink size={20} />}
          label="Copier le lien du canal"
          onClick={() =>
            copyText(roomPermalink(c.id, linkServers(c.id))).then(
              () => SYSTEM_COPY_FEEDBACK || notify("Lien du canal copié : collé dans un document, il ouvre le canal dans Tchap."),
              (e) => notify(errorText(e)),
            )
          }
        />
      )}
      {/* La réunion Visio du canal (#961), une ligne à sa place dès l'ouverture : une ligne qui
          paraît après coup décale les autres sous le doigt. Sans salle connue, elle attend, inactive,
          que les épinglés soient tous lus — en lancer une autre serait en créer une de trop — puis
          dit « Lancer ». Inactive mais atteignable (#172) : VoiceOver et TalkBack disent qu'elle
          cherche. Depuis la liste, rien ne se cherche tant que le canal n'est pas ouvert :
          « Réunion Visio » l'ouvre. */}
      {!c.invited && (
        <>
          {salle ? (
            <Action icon={<IconVideo size={20} />} label="Rejoindre la réunion Visio" onClick={() => openExternal(salle)} />
          ) : pret ? (
            <Action icon={<IconVideo size={20} />} label="Lancer une réunion Visio" onClick={() => void lancer()} />
          ) : fromList ? (
            <Action icon={<IconVideo size={20} />} label="Réunion Visio" onClick={depuisLaListe} />
          ) : (
            <button type="button" className="m-sheet-item" aria-disabled="true">
              <IconVideo size={20} />
              <span className="m-sheet-label">Recherche d'une réunion Visio…</span>
            </button>
          )}
        </>
      )}
      {!isDirect(c) && !c.invited && (
        <Action icon={<IconUserPlus size={20} />} label="Inviter des personnes" onClick={() => openModal("invite", c.id)} />
      )}
      {!c.invited && (
        <Action
          icon={<IconSettings size={20} />}
          label={isDirect(c) ? "Paramètres" : "Paramètres du canal"}
          onClick={() => openModal("settings", c.id)}
        />
      )}
      {/* On n’en sort pas : elle revient au message suivant (#1825). */}
      {canHide(c) && (
        <Action
          icon={<IconClose size={20} />}
          label="Masquer de la liste"
          onClick={() => void setConversationHidden(c.id, true)}
        />
      )}
      {!c.invited && (
        <Action
          icon={<IconLogout size={20} />}
          label={isDirect(c) ? "Quitter la conversation" : "Quitter le canal"}
          danger
          onClick={() => openModal("leave-channel", c.id)}
        />
      )}
    </>
  );
}

/** Un signet retiré laisse le focus à son voisin ; le dernier, au titre de la feuille. */
const afterBookmark = (row: HTMLElement) => [
  ...neighbours(row, ".m-sheet-bookmark").map((x) => x?.querySelector(".m-sheet-bookmark-remove")),
  row.closest(".m-sheet")?.querySelector(".m-sheet-title"),
];

function BookmarkRow({ roomId, link, canPin }: { roomId: string; link: PinnedLink; canPin: boolean }) {
  const row = useRef<HTMLLIElement>(null);
  useFocusHandoff(row, afterBookmark);
  const service = link.suite?.service ?? null;
  // Le nom vient de qui a épinglé : le site où mène le signet se lit dessous, avant de l’ouvrir (#245).
  const site = linkDestination(link.href) ?? link.href;
  const label = link.label ?? service?.item ?? site;
  return (
    <li ref={row} className="m-sheet-bookmark">
      <Action
        icon={<ServiceMark service={service} size={28} />}
        label={
          <span className="m-sheet-bookmark-text">
            <span>{label}</span>
            {label !== site && <small>{site}</small>}
          </span>
        }
        onClick={() => openExternal(link.href)}
      />
      {canPin && (
        <button
          type="button"
          className="m-sheet-bookmark-remove"
          aria-label={`Retirer « ${label} » des signets`}
          onClick={() => void setPinned(roomId, link.eventId, false)}
        >
          <IconClose size={18} />
        </button>
      )}
    </li>
  );
}

/** Signets du canal (#2044) : ses liens épinglés, sous l’en-tête au bureau. Un toucher ouvre le navigateur. */
function BookmarksSheet({ roomId }: { roomId: string }) {
  const c = useStore((s) => channelById(s, roomId));
  const { bookmarks, canPin, complete } = useChannelLinks(roomId);
  const title = useRef<HTMLDivElement>(null);
  // La ligne touchée, dans la feuille du canal, a disparu : le focus va au titre.
  useEffect(() => {
    title.current?.focus({ preventScroll: true });
    title.current?.closest(".m-sheet")?.scrollTo({ top: 0 });
  }, []);
  if (!c) return null;
  return (
    <>
      <div ref={title} className="m-sheet-title" tabIndex={-1}>
        Signets de {channelTitle(c)}
      </div>
      {bookmarks.length > 0 && (
        <ul className="m-sheet-bookmarks" role="list">
          {bookmarks.map((link) => (
            <BookmarkRow key={link.href} roomId={roomId} link={link} canPin={canPin} />
          ))}
        </ul>
      )}
      <p className="m-sheet-topic" role="status">
        {!complete ? "Recherche des signets…" : !bookmarks.length && "Aucun signet. Les liens des messages épinglés s’affichent ici."}
      </p>
      {canPin && <Action icon={<IconPlus size={20} />} label="Ajouter un signet…" onClick={() => openModal("bookmark", roomId)} />}
    </>
  );
}

/** Fiche d’une personne (#531) : le contenu de celle du bureau, dans la feuille. */
function PersonSheet({ person }: { person: PersonRef }) {
  const email = usePersonEmail(person.userId);
  const shared = useSharedChannels(person.userId);
  const titleId = useId();
  return (
    <div className="person-card m-person">
      <PersonDetails person={person} email={email} shared={shared} titleId={titleId} onWrite={closeSheet} />
    </div>
  );
}

function TeamSheet({ teamId }: { teamId: string }) {
  const team = useStore((s) => s.teams.find((t) => t.id === teamId));
  if (!team) return null;
  return (
    <>
      <div className="m-sheet-title">{team.name}</div>
      <Action icon={<IconGrid size={20} />} label="Parcourir les canaux" onClick={() => openModal("browse")} />
      {canCreateChannels() && <Action icon={<IconPlus size={20} />} label="Créer un canal" onClick={() => openModal("create")} />}
      <Action icon={<IconUserPlus size={20} />} label="Inviter des personnes" onClick={() => openModal("invite", teamId)} />
      <Action icon={<IconUsers size={20} />} label="Membres de l’équipe" onClick={() => openMembers("team", false)} />
      <Action icon={<IconSettings size={20} />} label="Paramètres de l’équipe" onClick={() => openModal("settings", teamId)} />
      <Action icon={<IconCheck size={20} />} label="Tout marquer comme lu" onClick={() => openModal("mark-all-read", teamId)} />
    </>
  );
}

/** Android : photos, appareil photo ou fichiers, au trombone (#336). iPhone a le menu d’iOS. */
function AttachSheet({ pick }: { pick: Extract<Sheet, { kind: "attach" }>["pick"] }) {
  return (
    <>
      <Action icon={<IconPhotos size={20} />} label="Choisir des photos" onClick={() => pick("photos")} />
      <Action icon={<IconCamera size={20} />} label="Prendre une photo" onClick={() => pick("camera")} />
      <Action icon={<IconFile size={20} />} label="Choisir des fichiers" onClick={() => pick("files")} />
    </>
  );
}

export function ActionSheet() {
  const sheet = useNav((n) => n.sheet);
  return sheet ? <SheetFrame sheet={sheet} /> : null;
}

const SHEET_LABEL: Record<Sheet["kind"], string> = {
  message: "Actions du message",
  reactions: "Qui a réagi",
  channel: "Options du canal",
  bookmarks: "Signets du canal",
  team: "Options de l’équipe",
  link: "Adresse du lien",
  person: "Fiche de la personne",
  attach: "Joindre un fichier",
};

/** Feuille ouverte : fenêtre modale, comme sur le bureau (focus gardé, Échap la ferme). */
function SheetFrame({ sheet }: { sheet: Sheet }) {
  const frame = useRef<HTMLDivElement>(null);
  useDialogFocus(frame, closeSheet);
  // « Notifications » d’un canal (#500) : la sous-feuille donne son titre pour nom à la
  // fenêtre, et son bouton du bas dit « Fermer », car rien n’y est annulé.
  const [notifying, setNotifying] = useState(false);
  const titleId = useId();
  const notifications = sheet.kind === "channel" && notifying;
  return (
    <div
      className="m-sheet-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) closeSheet();
      }}
    >
      <div
        ref={frame}
        tabIndex={-1}
        className="m-sheet"
        role="dialog"
        aria-modal="true"
        aria-label={notifications ? undefined : SHEET_LABEL[sheet.kind]}
        aria-labelledby={notifications ? titleId : undefined}
      >
        <div className="m-sheet-grip" aria-hidden="true" />
        {sheet.kind === "message" && <MessageSheet sheet={sheet} />}
        {sheet.kind === "reactions" && <ReactionsSheet sheet={sheet} />}
        {sheet.kind === "channel" &&
          (notifying ? (
            <NotifySheet roomId={sheet.roomId} titleId={titleId} />
          ) : (
            <ChannelSheet roomId={sheet.roomId} fromList={sheet.fromList} onNotify={() => setNotifying(true)} />
          ))}
        {sheet.kind === "bookmarks" && <BookmarksSheet roomId={sheet.roomId} />}
        {sheet.kind === "team" && <TeamSheet teamId={sheet.teamId} />}
        {sheet.kind === "link" && <LinkSheet href={sheet.href} text={sheet.text} />}
        {sheet.kind === "person" && <PersonSheet person={sheet} />}
        {sheet.kind === "attach" && <AttachSheet pick={sheet.pick} />}
        <button type="button" className="m-sheet-cancel" onClick={closeSheet}>
          {sheet.kind === "reactions" || sheet.kind === "bookmarks" || sheet.kind === "person" || notifications ? "Fermer" : "Annuler"}
        </button>
      </div>
    </div>
  );
}
