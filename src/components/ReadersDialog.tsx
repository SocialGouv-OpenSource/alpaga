// « Lu par » (#2010) : toutes les personnes dont la lecture s’arrête à un message, au bureau comme
// au téléphone. Les pastilles du message n’en montrent que trois, et leur infobulle douze.
import { useEffect, useId, useRef, useState } from "react";
import { errorText, formatFullDate } from "../lib/format";
import { closeModal, loadMessageReaders, useStore } from "../lib/store";
import type { MessageReader } from "../lib/types";
import { DialogHead, Overlay } from "./Dialogs";
import { IconArrowLeft } from "./icons";
import { PersonDetails, usePersonEmail } from "./PersonCard";
import { useSharedChannels } from "./SharedChannels";
import { Avatar, isolated, MessageTime } from "./ui";

/**
 * La fiche d’une personne de la liste, dans la même fenêtre : par-dessus, la fiche flottante
 * perdrait le clavier, que la fenêtre garde.
 */
function ReaderPerson({ person, onBack }: { person: MessageReader; onBack: () => void }) {
  const email = usePersonEmail(person.userId);
  const shared = useSharedChannels(person.userId);
  const titleId = useId();
  const back = useRef<HTMLButtonElement>(null);
  useEffect(() => back.current?.focus(), []);
  return (
    <div className="reader-person" role="group" aria-labelledby={titleId}>
      <div>
        <button ref={back} type="button" className="btn btn-secondary btn-sm" onClick={onBack}>
          <IconArrowLeft size={14} />
          Retour à la liste
        </button>
      </div>
      <PersonDetails person={person} email={email} shared={shared} titleId={titleId} onWrite={closeModal} />
    </div>
  );
}

export function ReadersDialog() {
  const target = useStore((s) => s.readersOf);
  const [readers, setReaders] = useState<MessageReader[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [person, setPerson] = useState<MessageReader | null>(null);
  /** La ligne d’où l’on vient : elle reprend le focus au retour. */
  const from = useRef<string | null>(null);
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => {
    if (!target) return;
    let live = true;
    loadMessageReaders(target).then(
      (found) => live && setReaders(found),
      (e) => live && setError(errorText(e)),
    );
    return () => {
      live = false;
    };
  }, [target]);
  useEffect(() => {
    if (person || !from.current) return;
    const rows = [...(list.current?.querySelectorAll<HTMLElement>("[data-user]") ?? [])];
    rows.find((row) => row.dataset.user === from.current)?.focus();
    from.current = null;
  }, [person]);
  if (!target) return null;

  const back = () => setPerson(null);
  return (
    <Overlay label="Lu par" top={72} onClose={person ? back : undefined}>
      <div className="dialog">
        <DialogHead
          title="Lu par"
          sub="Les personnes dont la lecture s’arrête à ce message. Celles qui ont lu plus loin sont sur un message suivant."
        />
        <div className="dialog-body">
          {person ? (
            <ReaderPerson person={person} onBack={back} />
          ) : error ? (
            <div className="row-error" role="alert">
              Liste illisible{"\u00a0"}: {error}
            </div>
          ) : readers === null ? (
            <p role="status">Lecture de la liste…</p>
          ) : readers.length === 0 ? (
            <p role="status">Plus personne ne s’arrête à ce message{"\u00a0"}: la lecture a continué plus loin.</p>
          ) : (
            <ul ref={list} className="reader-list">
              {readers.map((reader) => (
                <li key={reader.userId}>
                  <button
                    type="button"
                    className="reader-row"
                    data-user={reader.userId}
                    onClick={() => {
                      from.current = reader.userId;
                      setPerson(reader);
                    }}
                  >
                    <Avatar id={reader.userId} name={reader.name} size={32} avatar={reader.avatar} />
                    <span className="reader-text">
                      <span className="reader-name">{isolated(reader.name)}</span>
                      {reader.ts !== null && (
                        <span className="reader-time">
                          <MessageTime ts={reader.ts}>{formatFullDate(reader.ts)}</MessageTime>
                        </span>
                      )}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </Overlay>
  );
}
