// Mentions de la zone de saisie montrées comme des étiquettes (#552), à la manière de
// Mattermost. Un textarea ne met pas en forme une partie de son texte : un calque, sous
// lui, reprend ses mesures et son défilement, et dessine le fond de chaque mention. Le
// texte reste celui du textarea : un léger décalage du calque ne le rendrait pas illisible.

import { useLayoutEffect, useRef, type RefObject } from "react";
import { mentionRanges, type MentionRef } from "../lib/mentions";

/** Propriétés du textarea qui placent son texte : le calque les reprend telles quelles. */
const COPIED = [
  "boxSizing",
  "paddingTop",
  "paddingRight",
  "paddingBottom",
  "paddingLeft",
  "borderTopWidth",
  "borderRightWidth",
  "borderBottomWidth",
  "borderLeftWidth",
  "fontFamily",
  "fontSize",
  "fontWeight",
  "fontStyle",
  "letterSpacing",
  "lineHeight",
  "tabSize",
  "textIndent",
  "textTransform",
  "wordSpacing",
] as const;

export function MentionMirror({
  input,
  text,
  refs,
}: {
  input: RefObject<HTMLTextAreaElement | null>;
  text: string;
  refs: MentionRef[];
}) {
  const ref = useRef<HTMLDivElement>(null);
  const ranges = mentionRanges(text, refs);
  const shown = ranges.length > 0;

  useLayoutEffect(() => {
    const el = input.current;
    const mirror = ref.current;
    if (!shown || !el || !mirror) return;
    const place = () => {
      const style = getComputedStyle(el);
      for (const key of COPIED) mirror.style[key] = style[key];
      mirror.style.top = `${el.offsetTop}px`;
      mirror.style.left = `${el.offsetLeft}px`;
      mirror.style.width = `${el.offsetWidth}px`;
      mirror.style.height = `${el.offsetHeight}px`;
      // La barre de défilement du textarea prend de la largeur au texte : le calque aussi.
      mirror.style.paddingRight = `${parseFloat(style.paddingRight) + el.offsetWidth - el.clientWidth - parseFloat(style.borderLeftWidth) - parseFloat(style.borderRightWidth)}px`;
      mirror.scrollTop = el.scrollTop;
    };
    place();
    const scroll = () => (mirror.scrollTop = el.scrollTop);
    const resize = new ResizeObserver(place);
    resize.observe(el);
    // Ce qui s’ajoute au-dessus (fichiers joints, avis d’une personne absente) pousse la zone sans en
    // changer la taille : le cadre, lui, grandit.
    const frame = el.closest(".composer");
    if (frame) resize.observe(frame);
    el.addEventListener("scroll", scroll);
    return () => {
      resize.disconnect();
      el.removeEventListener("scroll", scroll);
    };
  });

  if (!shown) return null;
  const parts: Array<string | { mention: string }> = [];
  let done = 0;
  for (const [start, end] of ranges) {
    parts.push(text.slice(done, start), { mention: text.slice(start, end) });
    done = end;
  }
  // Une ligne vide en fin de texte compte dans la hauteur du textarea : l’espace la garde.
  parts.push(`${text.slice(done)} `);
  return (
    <div ref={ref} className="mention-mirror" aria-hidden="true">
      {parts.map((part, i) => (typeof part === "string" ? part : <mark key={i}>{part.mention}</mark>))}
    </div>
  );
}
