// Feuilles d’actions (bas de l’écran) : message (appui long), qui a réagi (appui long sur
// une réaction), canal, équipe, lien.

import { lazy, Suspense, useEffect, useId, useRef, useState, type ReactNode } from "react";
import {
  IconBell,
  IconBellOff,
  IconBookmark,
  IconCheck,
  IconCopy,
  IconDownload,
  IconFolder,
  IconGrid,
  IconPen,
  IconPlus,
  IconReply,
  IconSettings,
  IconSmile,
  IconTrash,
  IconUserPlus,
  IconUsers,
} from "../components/icons";
import { Avatar, channelName } from "../components/ui";
import { knownVerdict } from "../lib/attachments";
import { copyText } from "../lib/clipboard";
import { returnFocusQuietly, useDialogFocus } from "../lib/focus";
import { errorText, plural, quotePreview } from "../lib/format";
import {
  askDelete,
  canCreateChannels,
  canDelete,
  canEdit,
  channelTitle,
  getState,
  isDirect,
  notify,
  NOTIFY_CHOICES,
  openMembers,
  openModal,
  openChannel,
  openThread,
  placeChannel,
  savedKey,
  sectionOrderOf,
  setNotifyMode,
  startEdit,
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
import type { Channel, Message, Section } from "../lib/types";
import { closeSheet, useNav, type Sheet } from "./nav";
import { canSaveToDownloads, canShare, IconShare, saveToDownloads, shareAttachment } from "./keep";
import { LinkSheet } from "./LinkSheet";
import { SYSTEM_COPY_FEEDBACK } from "./platform";

const EmojiPicker = lazy(() => import("../components/EmojiPicker"));

function Action({ icon, label, onClick, danger }: { icon: ReactNode; label: string; onClick: () => void; danger?: boolean }) {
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
function findMessage(roomId: string, threadRoot: string | null, id: string): { m: Message; threadRoot: string | null } | null {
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
      <span className="ellipsis">{quotePreview(m.body)}</span>
    </div>
  );
  if (picking && canAct)
    return (
      <>
        {preview}
        <div ref={picker} className="m-sheet-picker" tabIndex={-1}>
          <Suspense fallback={null}>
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
          </Suspense>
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
                  toggleReaction(sheet.roomId, threadRoot, m, key);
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
      {m.body && (
        <Action
          icon={<IconCopy size={20} />}
          label="Copier le texte"
          onClick={() =>
            copyText(m.body).then(
              () => SYSTEM_COPY_FEEDBACK || notify("Texte copié."),
              (e) => notify(errorText(e)),
            )
          }
        />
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
            <Avatar id={p.userId} name={p.name} size={32} />
            <span className="ellipsis">{p.name}</span>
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

function ChannelSheet({ roomId, fromList }: { roomId: string; fromList?: boolean }) {
  const c = useStore((s) => s.channels.find((x) => x.id === roomId));
  const sections = useStore((s) => s.sections);
  const order = useStore(sectionOrderOf);
  const [placing, setPlacing] = useState(false);
  const [notifying, setNotifying] = useState(false);
  // Les choix d’une feuille sont des boutons radio, dans un groupe nommé par son titre
  // (#387) : une feuille est une fenêtre, pas un menu, et VoiceOver et TalkBack pouvaient
  // taire l’état coché d’un menuitemradio hors de son menu.
  const titleId = useId();
  if (!c) return null;
  const { current, choices } = placeChoices(c, sections, order);
  const label = choices.find((x) => x.id === current)?.label ?? "";
  if (notifying)
    return (
      <>
        <div className="m-sheet-title" id={titleId}>
          Notifications de {channelTitle(c)}
        </div>
        <div role="radiogroup" aria-labelledby={titleId}>
          {NOTIFY_CHOICES.map((choice) => (
            <button
              key={choice.label}
              type="button"
              className="m-sheet-item"
              role="radio"
              aria-checked={choice.mode === c.notify}
              onClick={() => {
                closeSheet();
                if (choice.mode !== c.notify) void setNotifyMode(c.id, choice.mode);
              }}
            >
              <span className="m-sheet-check">{choice.mode === c.notify && <IconCheck size={18} />}</span>
              {choice.label}
            </button>
          ))}
        </div>
      </>
    );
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
  return (
    <>
      <div className="m-sheet-title">{channelTitle(c)}</div>
      {c.topic && <p className="m-sheet-topic">{c.topic}</p>}
      {!c.invited && (
        <button type="button" className="m-sheet-item" onClick={() => setPlacing(true)}>
          <IconFolder size={20} />
          <span className="m-sheet-grow">Ranger dans…</span>
          <span className="m-sheet-value">{label}</span>
        </button>
      )}
      {!c.invited && (
        <button type="button" className="m-sheet-item" onClick={() => setNotifying(true)}>
          {c.notify === "mute" ? <IconBellOff size={20} /> : <IconBell size={20} />}
          <span className="m-sheet-grow">Notifications</span>
          <span className="m-sheet-value">{NOTIFY_CHOICES.find((x) => x.mode === c.notify)?.label}</span>
        </button>
      )}
      {!c.invited && (
        <Action icon={<IconUsers size={20} />} label={isDirect(c) ? "Participants" : "Membres du canal"} onClick={members} />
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
    </>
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
  team: "Options de l’équipe",
  link: "Adresse du lien",
};

/** Feuille ouverte : fenêtre modale, comme sur le bureau (focus gardé, Échap la ferme). */
function SheetFrame({ sheet }: { sheet: Sheet }) {
  const frame = useRef<HTMLDivElement>(null);
  useDialogFocus(frame, closeSheet);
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
        aria-label={SHEET_LABEL[sheet.kind]}
      >
        <div className="m-sheet-grip" aria-hidden="true" />
        {sheet.kind === "message" && <MessageSheet sheet={sheet} />}
        {sheet.kind === "reactions" && <ReactionsSheet sheet={sheet} />}
        {sheet.kind === "channel" && <ChannelSheet roomId={sheet.roomId} fromList={sheet.fromList} />}
        {sheet.kind === "team" && <TeamSheet teamId={sheet.teamId} />}
        {sheet.kind === "link" && <LinkSheet href={sheet.href} text={sheet.text} />}
        <button type="button" className="m-sheet-cancel" onClick={closeSheet}>
          {sheet.kind === "reactions" ? "Fermer" : "Annuler"}
        </button>
      </div>
    </div>
  );
}
