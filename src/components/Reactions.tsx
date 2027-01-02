// Réagir à un message sur le bureau (#299), comme dans Mattermost : trois réactions rapides
// et « Réagir » dans la barre d’actions, « Ajouter une réaction » au bout des réactions du
// message. « Réagir » ouvre le sélecteur d’emoji de la zone de saisie (#264). Au survol ou
// au focus d’une réaction, une infobulle dit qui a réagi (#300).

import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import {
  addReaction,
  myUserId,
  reactedWith,
  reactionLabel,
  reactors,
  reactorsText,
  toggleReaction,
  useQuickReactions,
} from "../lib/reactions";
import { neighbours, useFocusHandoff } from "../lib/focus";
import { useStore } from "../lib/store";
import type { Message, Reaction } from "../lib/types";
import { IS_MOBILE } from "../mobile/platform";
import { EmojiPicker } from "./EmojiPickerLazy";
import { Avatar } from "./ui";

/** Taille du sélecteur (`.react-picker`) : 352 × min(400 px, 60 % de la fenêtre). */
const PICKER_WIDTH = 352;
const PICKER_HEIGHT = 400;
/** Écart avec le bouton, et marge minimale avec les bords de la fenêtre. */
const GAP = 4;
const MARGIN = 8;

interface Target {
  roomId: string;
  threadRoot: string | null;
  m: Message;
}

/** Les trois réactions rapides de la barre d’actions : les récentes d’abord. */
export function QuickReactions({ roomId, threadRoot, m }: Target) {
  const keys = useQuickReactions(3);
  return (
    <>
      {keys.map((key) => {
        const mine = reactedWith(m, key);
        return (
          <button
            key={key}
            type="button"
            className="icon-btn quick-reaction"
            aria-label={`Réagir ${key}`}
            title={mine ? `Retirer votre réaction ${key}` : `Réagir ${key}`}
            aria-pressed={mine}
            onClick={() => toggleReaction(roomId, threadRoot, m, key)}
          >
            <span aria-hidden="true">{key}</span>
          </button>
        );
      })}
    </>
  );
}

/**
 * Bouton qui ouvre le sélecteur d’emoji pour réagir. Le sélecteur est fixe, sous le bouton,
 * son bord droit aligné sur celui du bouton, ou au-dessus s’il n’a pas la place dessous.
 * `onOpen` garde la barre d’actions visible tant qu’il est ouvert.
 */
export function ReactButton({
  roomId,
  threadRoot,
  m,
  label,
  className,
  onOpen,
  children,
}: Target & { label: string; className: string; onOpen: (open: boolean) => void; children: ReactNode }) {
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const close = (back: boolean) => {
    setPos(null);
    onOpen(false);
    if (back) button.current?.focus();
  };
  return (
    <>
      <button
        ref={button}
        type="button"
        // emoji-toggle : le sélecteur ne se ferme pas tout seul quand on appuie sur son bouton.
        className={`${className} emoji-toggle`}
        aria-label={label}
        title={label}
        aria-haspopup="dialog"
        aria-expanded={!!pos}
        onClick={(e) => {
          if (pos) return close(false);
          const box = e.currentTarget.getBoundingClientRect();
          const height = Math.min(PICKER_HEIGHT, window.innerHeight * 0.6);
          const below = box.bottom + GAP + height <= window.innerHeight - MARGIN;
          const above = box.top - GAP - height >= MARGIN;
          setPos({
            left: Math.max(MARGIN, Math.min(box.right - PICKER_WIDTH, window.innerWidth - MARGIN - PICKER_WIDTH)),
            top: below
              ? box.bottom + GAP
              : above
                ? box.top - GAP - height
                : Math.max(MARGIN, window.innerHeight - MARGIN - height),
          });
          onOpen(true);
        }}
      >
        {children}
      </button>
      {pos && (
        <div className="react-picker" style={pos}>
          <EmojiPicker
            label="Réagir avec un emoji"
            onPick={(unicode) => {
              close(true);
              addReaction(roomId, threadRoot, m, unicode);
            }}
            onClose={close}
          />
        </div>
      )}
    </>
  );
}

/** Délai avant l’infobulle au survol, comme celles du système ; au focus du clavier, elle vient tout de suite. */
const TIP_DELAY = 400;
/**
 * Délai avant de la fermer quand le pointeur quitte la réaction : le temps de passer sur
 * l’infobulle, écart compris, pour la lire de près, avec une loupe par exemple (RGAA 10.13).
 */
const TIP_LEAVE_DELAY = 150;

/** Une réaction ôtée laisse le focus à sa voisine, sinon au message ; au téléphone, à ses actions. */
const afterChip = (chip: HTMLElement) => [
  ...neighbours(chip, "[data-reaction]"),
  chip.closest(".msg")?.querySelector(".m-msg-more") ?? chip.closest(".msg"),
];

/**
 * Une réaction du message : touchée, elle s’ajoute ou se retire. Qui a réagi (#300) : au
 * bureau, une infobulle au survol ou au focus du clavier ; au téléphone, l’appui long sur la
 * réaction ouvre la liste (`data-reaction`, voir `MobileApp.tsx`). Le lecteur d’écran lit la
 * liste dans la description du bouton. Comme le veut le critère 10.13 du RGAA, l’infobulle
 * se survole, et Échap la ferme où que soit le focus.
 */
export function ReactionChip({ roomId, threadRoot, m, r }: Target & { r: Reaction }) {
  const me = useStore(myUserId);
  const myName = useStore((s) => (s.session.kind === "ready" ? s.session.displayName : "Vous"));
  const myAvatar = useStore((s) => (s.session.kind === "ready" ? s.session.avatar : null));
  const tipId = useId();
  const button = useRef<HTMLButtonElement>(null);
  useFocusHandoff(button, afterChip);
  /** Ouverture ou fermeture en attente. */
  const timer = useRef<number | undefined>(undefined);
  const [open, setOpen] = useState(false);
  const wait = (ms: number, next: boolean) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setOpen(next), ms);
  };
  /** Le pointeur revient sur la réaction ou entre dans l’infobulle : elle reste. */
  const keep = () => window.clearTimeout(timer.current);
  const hide = useCallback(() => {
    window.clearTimeout(timer.current);
    setOpen(false);
  }, []);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  // Échap la ferme même si le focus est ailleurs, dans la zone de saisie par exemple : à
  // l’écoute sur la page, avant tout le reste, tant qu’elle est ouverte. Il ne fait alors
  // rien d’autre.
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      hide();
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [open, hide]);
  return (
    <>
      <button
        ref={button}
        type="button"
        className={`reaction${r.mine ? " mine" : ""}`}
        data-reaction={r.key}
        aria-label={reactionLabel(r.key, r.count, r.mine)}
        aria-describedby={tipId}
        aria-pressed={r.mine}
        onClick={() => {
          hide();
          toggleReaction(roomId, threadRoot, m, r.key);
        }}
        // Des événements de pointeur, comme sur l’infobulle : l’ordre entre la sortie de
        // la réaction et l’entrée dans l’infobulle reste celui du pointeur. Pas au doigt.
        onPointerEnter={(e) => {
          if (IS_MOBILE || e.pointerType === "touch") return;
          if (open) keep();
          else wait(TIP_DELAY, true);
        }}
        onPointerLeave={(e) => {
          if (e.pointerType === "touch") return;
          if (open) wait(TIP_LEAVE_DELAY, false);
          else keep();
        }}
        onFocus={(e) => {
          if (!e.currentTarget.matches(":focus-visible")) return;
          keep();
          setOpen(true);
        }}
        onBlur={hide}
      >
        <span aria-hidden="true">{r.key}</span>
        <span aria-hidden="true">{r.count}</span>
      </button>
      <ReactionTip
        id={tipId}
        anchor={button}
        open={open}
        text={reactorsText(r, me)}
        faces={faces(r, me, myName, myAvatar)}
        hint={r.mine ? "Retirer votre réaction" : "Ajouter cette réaction"}
        onScroll={hide}
        onPointerEnter={keep}
        onPointerLeave={() => wait(TIP_LEAVE_DELAY, false)}
      />
    </>
  );
}

/** Visages de l’infobulle (#377), dans l’ordre de la phrase : les autres, puis vous. */
const FACES = 10;

type Face = { id: string; name: string; avatar?: string | null };

function faces(r: Reaction, me: string | null, myName: string, myAvatar: string | null): Face[] {
  const { others, mine } = reactors(r, me);
  const list: Face[] = others.slice(0, FACES).map((p) => ({ id: p.userId, name: p.name, avatar: p.avatar }));
  if (mine && me) list.push({ id: me, name: myName, avatar: myAvatar });
  return list;
}

/**
 * L’infobulle d’une réaction, au-dessus d’elle, ou dessous sans la place, dans la fenêtre.
 * Elle reste dans la page, cachée : sa phrase (`id`) est la description du bouton. L’aide
 * (« Ajouter cette réaction ») n’est que pour les yeux : le lecteur d’écran dit déjà si le
 * bouton est enfoncé. Elle se ferme quand la liste des messages défile.
 */
function ReactionTip({
  id,
  anchor,
  open,
  text,
  faces,
  hint,
  onScroll,
  onPointerEnter,
  onPointerLeave,
}: {
  id: string;
  anchor: RefObject<HTMLElement | null>;
  open: boolean;
  text: string;
  /** Les avatars de ceux qui ont réagi, pour les yeux : la phrase dit déjà les noms. */
  faces: Face[];
  hint: string;
  onScroll: () => void;
  /** Le pointeur entre dans l’infobulle, ou la quitte : elle se survole (RGAA 10.13). */
  onPointerEnter: () => void;
  onPointerLeave: () => void;
}) {
  const tip = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  useLayoutEffect(() => {
    if (!open || !anchor.current || !tip.current) return setPos(null);
    const a = anchor.current.getBoundingClientRect();
    const t = tip.current.getBoundingClientRect();
    const above = a.top - GAP - t.height >= MARGIN;
    setPos({
      left: Math.max(MARGIN, Math.min(a.left + a.width / 2 - t.width / 2, window.innerWidth - MARGIN - t.width)),
      top: above ? a.top - GAP - t.height : a.bottom + GAP,
    });
  }, [open, anchor, text, hint]);
  useEffect(() => {
    if (!open) return;
    window.addEventListener("scroll", onScroll, true);
    return () => window.removeEventListener("scroll", onScroll, true);
  }, [open, onScroll]);
  return (
    <div
      ref={tip}
      role="tooltip"
      className="reaction-tip"
      hidden={!open}
      // Mesurée avant d’être placée : invisible le temps d’un rendu.
      style={pos ?? { visibility: "hidden" }}
      onPointerEnter={onPointerEnter}
      onPointerLeave={onPointerLeave}
    >
      {faces.length > 0 && (
        <span className="reaction-tip-avatars" aria-hidden="true">
          {faces.map((f) => (
            <Avatar key={f.id} id={f.id} name={f.name} size={20} avatar={f.avatar} />
          ))}
        </span>
      )}
      <span id={id}>{text}</span>
      <span className="reaction-tip-hint" aria-hidden="true">
        {hint}
      </span>
    </div>
  );
}
