// Barre du haut, sur Mac : elle remplace la barre de titre du système, rendue
// transparente (tauri.conf.json). Elle a la couleur du contenu, comme la colonne
// des espaces. À gauche, la place des boutons de la fenêtre, puis Précédent et
// Suivant entre les canaux ouverts ; au centre, « Aller à… » (⌘K), qui propose
// aussi de chercher le texte tapé dans les messages.
// Ses parties vides déplacent la fenêtre (data-tauri-drag-region ; un double
// clic l'agrandit).

import { stepHistory, useHistoryState } from "../lib/history";
import { openModal, useStore } from "../lib/store";
import { IconArrowLeft, IconArrowRight, IconSearch } from "./icons";

/** `simulated` : dans le navigateur (`?mac`), les boutons de la fenêtre sont dessinés, pour les maquettes. */
export function TopBar({ simulated }: { simulated: boolean }) {
  const ready = useStore((s) => s.session.kind === "ready");
  const jumping = useStore((s) => s.modal === "switcher");
  const { canBack, canForward } = useHistoryState();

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
              title="Précédent (⌘[)"
              disabled={!canBack}
              onClick={() => stepHistory(-1)}
            >
              <IconArrowLeft size={17} />
            </button>
            <button
              type="button"
              className="topbar-btn"
              aria-label="Canal suivant"
              title="Suivant (⌘])"
              disabled={!canForward}
              onClick={() => stepHistory(1)}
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
          aria-label="Aller à ou rechercher"
          aria-keyshortcuts="Meta+K"
          onClick={() => openModal("switcher")}
        >
          <IconSearch size={14} />
          <span>Aller à ou rechercher…</span>
          <kbd>⌘ K</kbd>
        </button>
      )}
    </header>
  );
}
