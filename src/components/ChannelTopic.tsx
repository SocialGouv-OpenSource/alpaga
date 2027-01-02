// Description d'un canal, sous son nom (#2006) : ses adresses sont des liens. Trop longue pour la
// ligne, ou sur plusieurs lignes, elle devient un bouton qui l'ouvre en entier sous l'en-tête.
// Elle vient d'un autre membre : mêmes règles que les messages pour les adresses.

import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { LinkedText } from "../lib/markdown";
import { IconChevron } from "./icons";

/** La ligne sous le nom. `empty` : ce qu'elle dit sans description. */
export function TopicLine({ topic, empty, open, onToggle }: { topic: string; empty: string; open: boolean; onToggle: () => void }) {
  const line = useRef<HTMLDivElement>(null);
  const text = useRef<HTMLSpanElement>(null);
  const [long, setLong] = useState(false);
  useLayoutEffect(() => {
    const el = line.current;
    if (!el) return;
    // La largeur de la ligne, pas celle du texte : le chevron du bouton ne change rien à la mesure.
    const measure = () => setLong(topic.includes("\n") || (text.current?.scrollWidth ?? 0) > el.clientWidth);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const resized = new ResizeObserver(measure);
    resized.observe(el);
    return () => resized.disconnect();
  }, [topic]);
  return (
    <div ref={line} className="head-topic">
      {long ? (
        <button
          type="button"
          className="head-topic-more"
          aria-expanded={open}
          title="Lire la description en entier"
          onClick={onToggle}
          onKeyDown={(e) => {
            // Revenu ici par Maj+Tab, Échap referme la description, et elle seule.
            if (e.key !== "Escape" || !open) return;
            e.preventDefault();
            onToggle();
          }}
        >
          <span ref={text} className="ellipsis">
            {topic}
          </span>
          <IconChevron />
        </button>
      ) : (
        <span ref={text} className="ellipsis">
          {topic ? <LinkedText text={topic} /> : empty}
        </span>
      )}
    </div>
  );
}

/** La description entière, sous l'en-tête `head`. Échap, un clic ou un Tab ailleurs la referment. */
export function TopicPanel({ topic, head, onClose }: { topic: string; head: RefObject<HTMLElement | null>; onClose: () => void }) {
  const panel = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    panel.current?.focus();
    const away = (e: MouseEvent) => {
      const at = e.target as Element;
      // Le bouton de la ligne la referme lui-même.
      if (!panel.current?.contains(at) && !at.closest(".head-topic-more")) close.current();
    };
    document.addEventListener("mousedown", away);
    return () => document.removeEventListener("mousedown", away);
  }, []);
  return (
    <div
      ref={panel}
      className="head-topic-full"
      role="group"
      aria-label="Description du canal"
      tabIndex={-1}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        // Elle seule : ni le fil ni le panneau de droite (raccourci de App).
        e.preventDefault();
        onClose();
        // Fenêtre étroite : la ligne est cachée, le nom du canal reprend le focus.
        const back = [...(head.current?.querySelectorAll<HTMLElement>(".head-topic-more, .head-name") ?? [])];
        (back.find((el) => el.matches(".head-topic-more") && el.offsetParent) ?? back[0])?.focus();
      }}
      onBlur={(e) => {
        const to = e.relatedTarget as Element | null;
        if (to && !e.currentTarget.contains(to) && !to.closest(".head-topic-more")) onClose();
      }}
    >
      <LinkedText text={topic} />
    </div>
  );
}
