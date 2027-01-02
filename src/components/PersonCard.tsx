// Fiche d’une personne (#503), comme dans Mattermost : un clic sur le nom ou l’avatar
// de l’auteur d’un message ouvre une petite fenêtre avec sa photo, son nom et son
// adresse e-mail, facile à copier, et un bouton pour lui écrire.

import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { createPortal } from "react-dom";
import { copyText } from "../lib/clipboard";
import { focusIsLost } from "../lib/focus";
import { isExternalUser } from "../lib/permalinks";
import { openSheet } from "../mobile/nav";
import { IS_MOBILE } from "../mobile/platform";
import {
  askIgnore,
  getState,
  loadIgnoredUsers,
  messagePerson,
  notify,
  onOtherServer,
  personEmail,
  setUserIgnored,
  useStore,
} from "../lib/store";
import { IconCheck, IconCopy, IconMessage } from "./icons";
import { SharedChannels, useSharedChannels, type SharedChannelsState } from "./SharedChannels";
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
    // Au téléphone, la fiche est une feuille du bas, modale (#531).
    "aria-expanded": IS_MOBILE ? undefined : !!anchor,
    onClick: (e: ReactMouseEvent<HTMLElement>) => {
      if (IS_MOBILE) {
        openSheet({ kind: "person", ...person });
        return;
      }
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
  const email = usePersonEmail(person.userId);
  const shared = useSharedChannels(person.userId);
  const ref = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null);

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
  }, [anchor, email, shared.found]);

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
      <PersonDetails person={person} email={email} shared={shared} titleId={titleId} onWrite={onClose} />
    </div>,
    document.body,
  );
}

/** Adresse e-mail d’une personne : `undefined` pendant la recherche, null si inconnue. */
export function usePersonEmail(userId: string): string | null | undefined {
  const [found, setFound] = useState<{ userId: string; email: string | null } | null>(null);
  useEffect(() => {
    let live = true;
    const done = (email: string | null) => live && setFound({ userId, email });
    personEmail(userId).then(done, () => done(null));
    return () => {
      live = false;
    };
  }, [userId]);
  return found?.userId === userId ? found.email : undefined;
}

/**
 * Contenu de la fiche, au bureau comme au téléphone (#531) : photo, nom (titre `titleId`),
 * adresse e-mail à copier, « Envoyer un message » et canaux en commun (#1815). `onWrite` ferme
 * la fiche avant.
 */
export function PersonDetails({
  person,
  email,
  shared,
  titleId,
  onWrite,
}: {
  person: PersonRef;
  email: string | null | undefined;
  shared: SharedChannelsState;
  titleId: string;
  onWrite: () => void;
}) {
  const me = useStore((s) => (s.session.kind === "ready" ? s.session.userId : ""));
  const [copied, setCopied] = useState(false);
  // Personne ignorée (#783) : la liste du compte, relue à l’ouverture de la fiche.
  const ignored = useStore((s) => s.ignoredUsers.includes(person.userId));
  useEffect(() => void loadIgnoredUsers(), []);

  const ignore = () => {
    onWrite();
    askIgnore(person);
  };
  // « Ne plus ignorer » laisse sa place à « Ignorer cette personne… », un autre bouton : le
  // focus passe à celui-ci dès qu'il est rendu, au lieu de se perdre (RGAA 12.8).
  const ignoreButton = useRef<HTMLButtonElement>(null);
  const refocus = useRef(false);
  useLayoutEffect(() => {
    if (ignored || !refocus.current) return;
    refocus.current = false;
    if (focusIsLost()) ignoreButton.current?.focus();
  }, [ignored]);
  const stopIgnoring = async () => {
    refocus.current = true;
    const refusal = await setUserIgnored(person.userId, person.name, false);
    if (!refusal) return;
    refocus.current = false;
    notify(refusal);
  };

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
    onWrite();
    void messagePerson({ ...person, email: email ?? null, external: !onOtherServer(getState()) && isExternalUser(person.userId) });
  };

  return (
    <>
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
      {person.userId !== me &&
        (ignored ? (
          <div className="person-card-field" style={{ marginTop: 12 }}>
            <span className="person-card-muted">Vous ignorez cette personne.</span>
            <button type="button" className="btn btn-secondary person-card-write" onClick={() => void stopIgnoring()}>
              Ne plus ignorer
            </button>
          </div>
        ) : (
          <button
            ref={ignoreButton}
            type="button"
            className="btn btn-secondary person-card-write"
            style={{ marginTop: 8 }}
            onClick={ignore}
          >
            Ignorer cette personne…
          </button>
        ))}
      {person.userId !== me && <SharedChannels shared={shared} onOpen={onWrite} />}
    </>
  );
}
