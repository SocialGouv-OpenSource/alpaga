// Réagir à un message sur le bureau (#299), comme dans Mattermost : trois réactions rapides
// et « Réagir » dans la barre d’actions, « Ajouter une réaction » au bout des réactions du
// message. « Réagir » ouvre le sélecteur d’emoji de la zone de saisie (#264).

import { lazy, Suspense, useRef, useState, type ReactNode } from "react";
import { addReaction, reactedWith, toggleReaction, useQuickReactions } from "../lib/reactions";
import type { Message } from "../lib/types";

const EmojiPicker = lazy(() => import("./EmojiPicker"));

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
          <Suspense fallback={null}>
            <EmojiPicker
              label="Réagir avec un emoji"
              onPick={(unicode) => {
                close(true);
                addReaction(roomId, threadRoot, m, unicode);
              }}
              onClose={close}
            />
          </Suspense>
        </div>
      )}
    </>
  );
}
