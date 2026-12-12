// Zone de saisie unique : la même pour le canal et pour le fil de discussion.

import { useEffect, useId, useLayoutEffect, useRef, type KeyboardEvent } from "react";
import { setDraft, useStore } from "../lib/store";
import { IconAt, IconClip, IconCode } from "./icons";

interface Props {
  draftKey: string;
  label: string;
  placeholder: string;
  onSend: (body: string) => void;
  /** Donne le focus quand cette valeur change (changement de canal, ouverture d'un fil). */
  focusKey?: string;
}

export function Composer({ draftKey, label, placeholder, onSend, focusKey }: Props) {
  const value = useStore((s) => s.drafts[draftKey] ?? "");
  const ref = useRef<HTMLTextAreaElement>(null);
  const id = useId();

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight + 2, 240)}px`;
  }, [value]);

  useEffect(() => {
    if (focusKey !== undefined) ref.current?.focus();
  }, [focusKey]);

  const replace = (next: string, start: number, end = start) => {
    setDraft(draftKey, next);
    requestAnimationFrame(() => {
      ref.current?.focus();
      ref.current?.setSelectionRange(start, end);
    });
  };

  const wrap = (before: string, after = before) => {
    const el = ref.current;
    const a = el?.selectionStart ?? value.length;
    const b = el?.selectionEnd ?? value.length;
    replace(value.slice(0, a) + before + value.slice(a, b) + after + value.slice(b), a + before.length, b + before.length);
  };

  const code = () => {
    const el = ref.current;
    const selected = el ? value.slice(el.selectionStart, el.selectionEnd) : "";
    if (selected.includes("\n")) wrap("```\n", "\n```");
    else wrap("`");
  };

  const insert = (text: string) => {
    const el = ref.current;
    const a = el?.selectionStart ?? value.length;
    const b = el?.selectionEnd ?? value.length;
    replace(value.slice(0, a) + text + value.slice(b), a + text.length);
  };

  const send = () => {
    if (value.trim()) onSend(value);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      send();
    } else if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === "b") {
      e.preventDefault();
      wrap("**");
    }
  };

  return (
    <div className="composer-wrap">
      <div className="composer">
        <label htmlFor={id} className="sr-only">
          {label}
        </label>
        <textarea
          id={id}
          ref={ref}
          rows={2}
          value={value}
          placeholder={placeholder}
          onChange={(e) => setDraft(draftKey, e.target.value)}
          onKeyDown={onKeyDown}
        />
        <div className="composer-bar">
          <button type="button" className="icon-btn bold" aria-label="Gras" title="Gras" onClick={() => wrap("**")}>
            B
          </button>
          <button type="button" className="icon-btn" aria-label="Code" title="Code" onClick={code}>
            <IconCode />
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label="Joindre un fichier (bientôt disponible)"
            title="Pièces jointes : bientôt disponible"
            disabled
          >
            <IconClip />
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label="Mentionner quelqu’un"
            title="Mentionner quelqu’un"
            onClick={() => insert("@")}
          >
            <IconAt />
          </button>
          <span style={{ flex: 1 }} />
          <span className="hint">Maj + Entrée : nouvelle ligne</span>
          <button type="button" className="btn btn-primary btn-sm" onClick={send} disabled={!value.trim()}>
            Envoyer
          </button>
        </div>
      </div>
    </div>
  );
}
