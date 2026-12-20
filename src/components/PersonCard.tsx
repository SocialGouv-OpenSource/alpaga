// Fiche d’une personne (#503), comme dans Mattermost : un clic sur le nom ou l’avatar
// de l’auteur d’un message ouvre une petite fenêtre avec sa photo, son nom et son
// adresse e-mail, facile à copier, et un bouton pour lui écrire.

import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { createPortal } from "react-dom";
import { copyText } from "../lib/clipboard";
import { isExternalUser } from "../lib/permalinks";
import { messagePerson, notify, personEmail, useStore } from "../lib/store";
import { IconCheck, IconCopy, IconMessage } from "./icons";
import { Avatar } from "./ui";

export interface PersonRef {
  userId: string;
  name: string;
  avatar: string | null;
}

/** Largeur de la fiche, en pixels, et marge gardée au bord de la fenêtre. */
const WIDTH = 300;
const EDGE = 8;

/**
 * Fiche d’un auteur : `trigger` se pose sur ses déclencheurs (le nom, bouton du clavier,
 * et l’avatar, doublon pour la souris) ; `card` est la fiche ouverte, ou rien.
 */
export function usePersonCard(person: PersonRef) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const nameRef = useRef<HTMLButtonElement>(null);
  const group = useId();
  const close = useCallback(() => {
    setAnchor(null);
    nameRef.current?.focus({ preventScroll: true });
  }, []);
  const trigger = {
    "data-person-card": group,
    "aria-haspopup": "dialog" as const,
    "aria-expanded": !!anchor,
    onClick: (e: ReactMouseEvent<HTMLElement>) => {
      const el = e.currentTarget;
      setAnchor((current) => (current ? null : el));
    },
  };
  const card = anchor ? <PersonCard person={person} anchor={anchor} group={group} onClose={close} /> : null;
  return { trigger, nameRef, card };
}

function PersonCard({
  person,
  anchor,
  group,
  onClose,
}: {
  person: PersonRef;
  anchor: HTMLElement;
  /** Marque de ses déclencheurs : un clic sur l’un d’eux la ferme par lui-même. */
  group: string;
  onClose: () => void;
}) {
  const me = useStore((s) => (s.session.kind === "ready" ? s.session.userId : ""));
  const [email, setEmail] = useState<string | null | undefined>(undefined);
  const [copied, setCopied] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null);

  useEffect(() => {
    let live = true;
    personEmail(person.userId).then(
      (found) => live && setEmail(found),
      () => live && setEmail(null),
    );
    return () => {
      live = false;
    };
  }, [person.userId]);

  // Sous le nom, ou au-dessus s’il n’y a pas la place ; toujours dans la fenêtre.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const at = anchor.getBoundingClientRect();
    const height = el.offsetHeight;
    const below = at.bottom + 6;
    const top = below + height + EDGE <= window.innerHeight ? below : Math.max(EDGE, at.top - 6 - height);
    const left = Math.min(Math.max(EDGE, at.left), window.innerWidth - WIDTH - EDGE);
    setPlace({ left, top });
  }, [anchor, email]);

  // Le focus entre dans la fiche une fois placée (cachée, elle ne le prendrait pas).
  const placed = place !== null;
  useEffect(() => {
    if (placed) ref.current?.focus({ preventScroll: true });
  }, [placed]);

  // Échap ou un clic à côté la ferment.
  useEffect(() => {
    const away = (e: MouseEvent) => {
      const target = e.target as Element;
      if (ref.current?.contains(target) || target.closest?.(`[data-person-card="${group}"]`)) return;
      onClose();
    };
    const keys = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      e.preventDefault();
      e.stopPropagation();
      onClose();
    };
    window.addEventListener("mousedown", away);
    window.addEventListener("keydown", keys, true);
    return () => {
      window.removeEventListener("mousedown", away);
      window.removeEventListener("keydown", keys, true);
    };
  }, [group, onClose]);

  const copy = async () => {
    if (!email) return;
    try {
      await copyText(email);
      setCopied(true);
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e));
    }
  };

  const write = () => {
    onClose();
    void messagePerson({ ...person, email: email ?? null, external: isExternalUser(person.userId) });
  };

  // Hors de la liste des messages : rien ne la rogne, et un clic n’y atteint pas le message.
  return createPortal(
    <div
      ref={ref}
      className="person-card"
      role="dialog"
      aria-labelledby={titleId}
      tabIndex={-1}
      style={place ?? { visibility: "hidden", left: 0, top: 0 }}
      // Dans l’arbre de React, la fiche reste dans le message : ses touches et ses clics
      // n’iraient pas à la liste des messages (flèches, Entrée).
      onKeyDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
    >
      <div className="person-card-head">
        <Avatar id={person.userId} name={person.name} size={64} avatar={person.avatar} />
        <h2 id={titleId} className="person-card-name">
          {person.name}
        </h2>
      </div>
      <div className="person-card-field">
        <span className="person-card-label">Adresse e-mail</span>
        {email === undefined ? (
          <span className="person-card-muted">Recherche…</span>
        ) : email ? (
          <div className="person-card-email">
            <span className="person-card-value">{email}</span>
            <button
              type="button"
              className="icon-btn"
              aria-label={copied ? "Adresse e-mail copiée" : "Copier l’adresse e-mail"}
              title={copied ? "Copiée" : "Copier"}
              onClick={() => void copy()}
            >
              {copied ? <IconCheck size={16} /> : <IconCopy size={16} />}
            </button>
          </div>
        ) : (
          <span className="person-card-muted">Inconnue</span>
        )}
        <span className="sr-only" role="status">
          {copied ? "Adresse e-mail copiée" : ""}
        </span>
      </div>
      {person.userId !== me && (
        <button type="button" className="btn btn-primary person-card-write" onClick={write}>
          <IconMessage size={16} />
          Envoyer un message
        </button>
      )}
    </div>,
    document.body,
  );
}
