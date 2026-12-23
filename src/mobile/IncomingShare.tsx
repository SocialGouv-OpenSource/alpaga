// Où mettre ce qu’une autre app partage (#962) : la fenêtre du choix, et le bandeau qui
// attend la connexion.

import { useId, useState } from "react";
import { ChannelPicker, Overlay } from "../components/Dialogs";
import { IconClose } from "../components/icons";
import { isolated } from "../components/ui";
import { formatSize } from "../lib/attachments";
import { closeModal, useStore } from "../lib/store";
import { abandonIncoming, placeIncoming, shareTitle, usable, useIncoming, type IncomingShare } from "./incoming";

export function IncomingShareDialog() {
  const share = useIncoming();
  const open = useStore((s) => s.modal === "incoming-share");
  // Un partage qui en remplace un autre repart de zéro.
  return open && share ? <ShareTo key={share.id} share={share} /> : null;
}

function ShareTo({ share }: { share: IncomingShare }) {
  const loading = useStore((s) => s.channels.length === 0);
  const [busy, setBusy] = useState(false);
  const id = useId();
  const place = async (roomId: string) => {
    setBusy(true);
    const failure = await placeIncoming(share, roomId);
    setBusy(false);
    return failure;
  };
  return (
    <Overlay label="Partager dans un canal" top={96}>
      <div className="dialog">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>Partager dans un canal</h2>
          </div>
          <button type="button" className="icon-btn icon-btn-lg" onClick={closeModal} aria-label="Fermer" title="Fermer">
            <IconClose />
          </button>
        </div>
        <div className="dialog-body forward-body">
          {share.files.length > 0 && (
            <ul className="m-incoming" aria-label="Fichiers partagés">
              {share.files.map((f) => (
                <li key={f.index}>
                  <span className="m-incoming-name">{isolated(f.name)}</span>
                  {f.refused ? <span className="row-error" role="alert">{f.refused}</span> : <small>{formatSize(f.size)}</small>}
                </li>
              ))}
            </ul>
          )}
          {share.text && (
            <blockquote className="confirm-quote">
              <div className="confirm-quote-text">{share.text}</div>
            </blockquote>
          )}
          {share.notes.map((note) => (
            <p key={note} className="field-hint m-incoming-note">
              {note}
            </p>
          ))}
          <p className="field-hint m-incoming-note">
            {usable(share)
              ? "Rien ne part tout de suite : vous relisez dans le canal, puis vous envoyez."
              : share.files.length
                ? "Il n’y a rien à placer dans un canal."
                : "L’autre app n’a rien transmis qu’Alpaga sache lire."}
          </p>
        </div>
        {!usable(share) ? (
          <div className="dialog-foot">
            <button type="button" className="btn btn-primary" onClick={closeModal}>
              Fermer
            </button>
          </div>
        ) : loading ? (
          <p className="forward-empty" role="status">
            Chargement de vos salons…
          </p>
        ) : (
          <ChannelPicker
            label="Partager dans"
            placeholder="Chercher un canal ou une personne…"
            busy={busy ? "Préparation…" : null}
            onPick={(c) => place(c.id)}
          />
        )}
      </div>
    </Overlay>
  );
}

/** Partage reçu avant la connexion : il attend, et l’agent le voit. */
export function IncomingShareWaiting() {
  const share = useIncoming();
  const waiting = useStore((s) => ["loggedOut", "loggingIn", "needsRecovery"].includes(s.session.kind));
  return (
    <div role="status">
      {share && waiting && (
        <div className="m-incoming-wait">
          <p>
            <strong>{isolated(shareTitle(share))}</strong>{" "}
            {share.files.length > 1 ? "attendent" : "attend"} votre connexion.
          </p>
          <button type="button" className="btn btn-sm btn-secondary" onClick={() => abandonIncoming(share)}>
            Abandonner
          </button>
        </div>
      )}
    </div>
  );
}
