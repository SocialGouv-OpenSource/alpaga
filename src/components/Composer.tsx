// Zone de saisie unique : la même pour le canal et pour le fil de discussion.
// Barre de mise en forme à la Mattermost : le texte reste du Markdown, que le
// moteur envoie aussi en HTML pour les autres clients (Tchap, Element).

import { useEffect, useId, useLayoutEffect, useRef, type KeyboardEvent } from "react";
import { quotePreview } from "../lib/format";
import { cancelEdit, editLast, saveEdit, setDraft, setEditText, useStore } from "../lib/store";
import { IS_MOBILE } from "../mobile/platform";
import {
  IconAt,
  IconCheck,
  IconClip,
  IconClose,
  IconCode,
  IconLink,
  IconList,
  IconListOrdered,
  IconPen,
  IconQuote,
  IconSend,
} from "./icons";
import { IS_MAC } from "./Navigation";

interface Props {
  draftKey: string;
  label: string;
  placeholder: string;
  onSend?: (body: string) => void;
  /** Donne le focus quand cette valeur change (changement de canal, ouverture d'un fil). */
  focusKey?: string;
  /** Timeline de la zone de saisie : permet de modifier ses messages (flèche du haut). */
  roomId?: string;
  threadRoot?: string | null;
  /** Modification sur place d'un message, au bureau : la zone de saisie remplace son texte. */
  inPlace?: boolean;
}

/** Écran tactile : Entrée va à la ligne (bouton Envoyer) et le clavier ne s’ouvre pas d’office. */
const TOUCH = typeof matchMedia !== "undefined" && matchMedia("(pointer: coarse)").matches;

/** Raccourci affiché dans les infobulles, selon le système. */
const keys = (mac: string, other: string) => (IS_MAC ? mac : other);

/** Fin d'une modification sur place : le focus revient à la zone de saisie du bas. */
const backToComposer = (key: string) =>
  requestAnimationFrame(() =>
    document.querySelector<HTMLTextAreaElement>(`.composer[data-draft="${CSS.escape(key)}"] textarea`)?.focus(),
  );

export function Composer({
  draftKey,
  label,
  placeholder,
  onSend,
  focusKey,
  roomId,
  threadRoot = null,
  inPlace = false,
}: Props) {
  const draft = useStore((s) => s.drafts[draftKey] ?? "");
  // Modification d'un de ses messages : sur place au bureau ; sur téléphone, dans la zone
  // du bas, où son texte prend la place du brouillon, qui attend.
  const editing = useStore((s) => (inPlace || IS_MOBILE ? s.editing[draftKey] : undefined));
  const value = editing ? editing.text : draft;
  const setValue = (next: string) => (editing ? setEditText(draftKey, next) : setDraft(draftKey, next));
  const ref = useRef<HTMLTextAreaElement>(null);
  const id = useId();

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight + 2, 240)}px`;
  }, [value]);

  useEffect(() => {
    if (focusKey !== undefined && !TOUCH) ref.current?.focus();
  }, [focusKey]);

  // Modification qui commence : focus et curseur à la fin, au doigt aussi (on vient de la
  // demander). Sur place, le message vient à l'écran (flèche du haut).
  const editedId = editing?.eventId;
  useEffect(() => {
    const el = ref.current;
    if (!editedId || !el) return;
    if (inPlace) el.closest(".msg")?.scrollIntoView({ block: "nearest" });
    el.focus({ preventScroll: inPlace });
    el.setSelectionRange(el.value.length, el.value.length);
  }, [editedId, inPlace]);

  const selection = () => {
    const el = ref.current;
    return { a: el?.selectionStart ?? value.length, b: el?.selectionEnd ?? value.length };
  };

  const replace = (next: string, start: number, end = start) => {
    setValue(next);
    requestAnimationFrame(() => {
      ref.current?.focus();
      ref.current?.setSelectionRange(start, end);
    });
  };

  /** Entoure la sélection (gras, italique, barré, code) ; un second appel l'enlève. */
  const wrap = (marker: string) => {
    const { a, b } = selection();
    const n = marker.length;
    const around = value.slice(a - n, a) === marker && value.slice(b, b + n) === marker;
    // « *texte* » dans « **texte** » : c'est du gras, pas de l'italique à retirer.
    const longer = value[a - n - 1] === marker[0] || value[b + n] === marker[0];
    if (around && !longer) {
      replace(value.slice(0, a - n) + value.slice(a, b) + value.slice(b + n), a - n, b - n);
      return;
    }
    replace(value.slice(0, a) + marker + value.slice(a, b) + marker + value.slice(b), a + n, b + n);
  };

  const code = () => {
    const { a, b } = selection();
    if (!value.slice(a, b).includes("\n")) return wrap("`");
    const block = `\`\`\`\n${value.slice(a, b)}\n\`\`\``;
    replace(value.slice(0, a) + block + value.slice(b), a + 4, a + block.length - 4);
  };

  /** Lien : le texte choisi devient l'intitulé et l'adresse est à saisir (ou l'inverse). */
  const link = () => {
    const { a, b } = selection();
    const selected = value.slice(a, b);
    if (/^https?:\/\/\S+$/.test(selected)) {
      replace(`${value.slice(0, a)}[](${selected})${value.slice(b)}`, a + 1);
    } else if (selected) {
      const at = a + selected.length + 3;
      replace(`${value.slice(0, a)}[${selected}](url)${value.slice(b)}`, at, at + 3);
    } else {
      replace(`${value.slice(0, a)}[](url)${value.slice(b)}`, a + 1);
    }
  };

  /**
   * Préfixe les lignes choisies (titre, citation, listes) ; si elles l'ont
   * toutes déjà, il est retiré.
   */
  const prefixLines = (make: (index: number) => string, existing: RegExp) => {
    const { a, b } = selection();
    const start = value.lastIndexOf("\n", a - 1) + 1;
    const stop = value.indexOf("\n", b);
    const end = stop < 0 ? value.length : stop;
    const lines = value.slice(start, end).split("\n");
    const remove = lines.every((line) => existing.test(line));
    const block = lines.map((line, i) => (remove ? "" : make(i)) + line.replace(existing, "")).join("\n");
    replace(value.slice(0, start) + block + value.slice(end), a === b ? start + block.length : start, start + block.length);
  };

  const heading = () => prefixLines(() => "### ", /^#{1,6} /);
  const quote = () => prefixLines(() => "> ", /^> ?/);
  const bullets = () => prefixLines(() => "- ", /^[-*+] /);
  const numbers = () => prefixLines((i) => `${i + 1}. `, /^\d+[.)] /);

  const insert = (text: string) => {
    const { a, b } = selection();
    replace(value.slice(0, a) + text + value.slice(b), a + text.length);
  };

  const cancel = () => {
    cancelEdit(draftKey);
    if (inPlace) backToComposer(draftKey);
  };

  const send = () => {
    if (!value.trim()) return;
    if (editing) {
      void saveEdit(draftKey);
      if (inPlace) backToComposer(draftKey);
    } else {
      onSend?.(value);
    }
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Escape" && editing) {
      // Échap annule la modification, sans fermer le fil (raccourci global de App).
      e.preventDefault();
      e.stopPropagation();
      cancel();
      return;
    }
    // Flèche du haut dans une zone vide : modifier son dernier message, comme dans Mattermost.
    const plain = !e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey;
    if (e.key === "ArrowUp" && plain && !value && !editing && !inPlace && roomId) {
      if (editLast(roomId, threadRoot)) e.preventDefault();
      return;
    }
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing && !TOUCH) {
      e.preventDefault();
      send();
      return;
    }
    if (!(e.metaKey || e.ctrlKey)) return;
    // Raccourcis de Mattermost. La lettre tapée compte ; la touche physique
    // seulement quand ⌥ (Alt) change le caractère produit, comme ⌥⌘K sur Mac.
    const letter = /^[a-z]$/i.test(e.key) ? e.key.toLowerCase() : e.code.startsWith("Key") ? e.code.slice(3).toLowerCase() : "";
    const shortcut =
      !e.altKey && !e.shiftKey && letter === "b"
        ? () => wrap("**")
        : !e.altKey && !e.shiftKey && letter === "i"
          ? () => wrap("*")
          : !e.altKey && e.shiftKey && letter === "x"
            ? () => wrap("~~")
            : e.altKey && !e.shiftKey && letter === "k"
              ? link
              : null;
    if (shortcut) {
      e.preventDefault();
      shortcut();
    }
  };

  return (
    <div className="composer-wrap">
      <div className="composer" data-draft={inPlace ? undefined : draftKey}>
        {editing && !inPlace && (
          <div className="composer-context">
            <IconPen size={16} />
            <strong>Modifier le message</strong>
            <span className="ellipsis">{quotePreview(editing.original)}</span>
            <button
              type="button"
              className="icon-btn"
              aria-label="Annuler la modification"
              title="Annuler la modification"
              onMouseDown={(e) => e.preventDefault()}
              onClick={cancel}
            >
              <IconClose size={16} />
            </button>
          </div>
        )}
        <label htmlFor={id} className="sr-only">
          {editing ? "Modifier le message" : label}
        </label>
        <textarea
          id={id}
          ref={ref}
          rows={2}
          value={value}
          placeholder={editing ? undefined : placeholder}
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={onKeyDown}
        />
        {/* Les boutons ne prennent pas le focus : la saisie le garde, et sur
            téléphone le clavier reste ouvert au lieu de se fermer sous le doigt. */}
        <div
          className="composer-bar"
          role="toolbar"
          aria-label="Mise en forme"
          onMouseDown={(e) => e.preventDefault()}
        >
          <button
            type="button"
            className="icon-btn fmt bold"
            aria-label="Gras"
            title={`Gras (${keys("⌘B", "Ctrl+B")})`}
            onClick={() => wrap("**")}
          >
            B
          </button>
          <button
            type="button"
            className="icon-btn fmt italic"
            aria-label="Italique"
            title={`Italique (${keys("⌘I", "Ctrl+I")})`}
            onClick={() => wrap("*")}
          >
            I
          </button>
          <button
            type="button"
            className="icon-btn fmt strike"
            aria-label="Barré"
            title={`Barré (${keys("⇧⌘X", "Ctrl+Maj+X")})`}
            onClick={() => wrap("~~")}
          >
            S
          </button>
          {!inPlace && (
            <button type="button" className="icon-btn fmt wide-only" aria-label="Titre" title="Titre" onClick={heading}>
              H
            </button>
          )}
          <span className="bar-sep" aria-hidden="true" />
          <button
            type="button"
            className="icon-btn"
            aria-label="Lien"
            title={`Lien (${keys("⌥⌘K", "Ctrl+Alt+K")})`}
            onClick={link}
          >
            <IconLink />
          </button>
          <button type="button" className="icon-btn" aria-label="Code" title="Code" onClick={code}>
            <IconCode />
          </button>
          {!inPlace && (
            <button type="button" className="icon-btn wide-only" aria-label="Citation" title="Citation" onClick={quote}>
              <IconQuote />
            </button>
          )}
          <button type="button" className="icon-btn" aria-label="Liste à puces" title="Liste à puces" onClick={bullets}>
            <IconList />
          </button>
          {!inPlace && (
            <>
              <button
                type="button"
                className="icon-btn"
                aria-label="Liste numérotée"
                title="Liste numérotée"
                onClick={numbers}
              >
                <IconListOrdered />
              </button>
              <span className="bar-sep" aria-hidden="true" />
              <button
                type="button"
                className="icon-btn wide-only"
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
            </>
          )}
          {inPlace ? (
            <>
              <span className="hint">Échap pour annuler · Entrée pour enregistrer</span>
              {/* Ensemble, pour passer à la ligne d'un bloc quand la place manque. */}
              <span className="msg-edit-actions">
                <button type="button" className="btn btn-secondary btn-sm" onClick={cancel}>
                  Annuler
                </button>
                <button type="button" className="btn btn-primary btn-sm" onClick={send} disabled={!value.trim()}>
                  Enregistrer
                </button>
              </span>
            </>
          ) : (
            <>
              <span style={{ flex: 1 }} />
              <span className="hint">Maj + Entrée : nouvelle ligne</span>
              <button
                type="button"
                className="btn btn-primary btn-sm btn-icon"
                aria-label={editing ? "Enregistrer" : "Envoyer"}
                title={editing ? "Enregistrer" : "Envoyer"}
                onClick={send}
                disabled={!value.trim()}
              >
                {editing ? <IconCheck size={16} /> : <IconSend size={16} />}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
