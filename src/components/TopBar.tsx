// Barre du haut, sur Mac : elle remplace la barre de titre du système, rendue
// transparente (tauri.conf.json). Elle a la couleur du contenu, comme la colonne
// des espaces. À gauche, la place des boutons de la fenêtre, puis Précédent et
// Suivant entre les canaux ouverts ; au centre, « Aller à… » (⌘K), qui propose
// aussi de chercher le texte tapé dans les messages.
// Ses parties vides déplacent la fenêtre (data-tauri-drag-region ; un double
// clic l'agrandit).

import { useEffect, useReducer } from "react";
import { getState, openChannel, openModal, useStore } from "../lib/store";
import { IconArrowLeft, IconArrowRight, IconSearch } from "./icons";

/** Canaux ouverts, dans l'ordre, et la position actuelle dans cette liste. */
const visited: string[] = [];
let at = -1;

function useHistory(ready: boolean) {
  const channelId = useStore((s) => (s.view === "channel" ? s.channelId : null));
  const [, refresh] = useReducer((n: number) => n + 1, 0);

  useEffect(() => {
    if (ready) return;
    visited.length = 0;
    at = -1;
  }, [ready]);

  useEffect(() => {
    // Précédent et Suivant ont déjà placé `at` sur le canal qu'ils ouvrent.
    if (!ready || !channelId || visited[at] === channelId) return;
    visited.splice(at + 1, visited.length, channelId);
    at = visited.length - 1;
    refresh();
  }, [ready, channelId]);

  const go = (step: 1 | -1) => {
    // Un canal quitté entre-temps est sauté.
    const known = new Set(getState().channels.map((c) => c.id));
    let i = at + step;
    while (i >= 0 && i < visited.length && !known.has(visited[i])) i += step;
    if (i < 0 || i >= visited.length) return;
    at = i;
    void openChannel(visited[i], true);
    refresh();
  };

  return { canBack: at > 0, canForward: at < visited.length - 1, go };
}

/** `simulated` : dans le navigateur (`?mac`), les boutons de la fenêtre sont dessinés, pour les maquettes. */
export function TopBar({ simulated }: { simulated: boolean }) {
  const ready = useStore((s) => s.session.kind === "ready");
  const jumping = useStore((s) => s.modal === "switcher");
  const { canBack, canForward, go } = useHistory(ready);

  return (
    <header className="topbar" aria-label="Barre du haut" data-tauri-drag-region="">
      <div className="topbar-start" data-tauri-drag-region="">
        <div className="topbar-lights" data-tauri-drag-region="" aria-hidden="true">
          {simulated && (
            <>
              <i />
              <i />
              <i />
            </>
          )}
        </div>
        {ready && (
          <>
            <button
              type="button"
              className="topbar-btn"
              aria-label="Canal précédent"
              title="Précédent"
              disabled={!canBack}
              onClick={() => go(-1)}
            >
              <IconArrowLeft size={17} />
            </button>
            <button
              type="button"
              className="topbar-btn"
              aria-label="Canal suivant"
              title="Suivant"
              disabled={!canForward}
              onClick={() => go(1)}
            >
              <IconArrowRight size={17} />
            </button>
          </>
        )}
      </div>
      {ready && (
        <button
          type="button"
          className={`topbar-search${jumping ? " on" : ""}`}
          aria-label="Aller à un canal, une personne ou une équipe"
          aria-keyshortcuts="Meta+K"
          onClick={() => openModal("switcher")}
        >
          <IconSearch size={14} />
          <span>Aller à…</span>
          <kbd>⌘ K</kbd>
        </button>
      )}
    </header>
  );
}
