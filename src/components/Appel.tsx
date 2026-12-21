// Essai d'appel (jamais fusionné) : rejoindre l'appel Tchap du canal avec Element
// Call, ouvert par le moteur dans une fenêtre à part (src-tauri/src/appel.rs).

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { useStore } from "../lib/store";
import type { Channel } from "../lib/types";
import { IconVideo } from "./icons";
import "./Appel.css";

type CallState = { enCours: boolean; participants: number };

/** L'état de l'appel du canal, relu toutes les 4 secondes tant qu'il est affiché. */
function useCallState(roomId: string, enabled: boolean): CallState | null {
  const [state, setState] = useState<CallState | null>(null);
  useEffect(() => {
    setState(null);
    if (!enabled) return;
    let gone = false;
    const read = () =>
      invoke<CallState>("appel_etat", { roomId })
        .then((next) => !gone && setState(next))
        .catch(() => !gone && setState(null));
    void read();
    const timer = window.setInterval(() => void read(), 4000);
    return () => {
      gone = true;
      window.clearInterval(timer);
    };
  }, [roomId, enabled]);
  return state;
}

/**
 * En-tête du canal. Un appel est en cours : « Rejoindre l'appel ». Sinon, un
 * bouton discret ouvre quand même Element Call, pour le cas où l'essai ne
 * verrait pas un appel pourtant lancé depuis Tchap.
 */
export function CallButton({ c }: { c: Channel }) {
  const real = useStore((s) => s.mode === "tauri");
  const state = useCallState(c.id, real);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);
  useEffect(() => setError(null), [c.id]);
  if (!real) return null;
  const join = () => {
    setError(null);
    setOpening(true);
    const dark = document.documentElement.dataset.theme === "dark";
    invoke("appel_rejoindre", { roomId: c.id, dark })
      .catch((e) => setError(String(e)))
      .finally(() => setOpening(false));
  };
  const active = state?.enCours ?? false;
  return (
    <div className="head-call">
      {active ? (
        <button type="button" className="btn btn-primary head-call-join" disabled={opening} onClick={join}>
          <IconVideo size={16} />
          Rejoindre l’appel
          {state && state.participants > 0 && <span className="head-call-count">{state.participants}</span>}
        </button>
      ) : (
        <button
          type="button"
          className="btn-link head-call-open"
          disabled={opening}
          title="Essai : ouvrir Element Call même si aucun appel n’est détecté dans ce canal"
          onClick={join}
        >
          Appel (essai)
        </button>
      )}
      {/* Toujours en place, pour que le lecteur d’écran annonce l’erreur. */}
      <span role="alert" className="head-call-error">
        {error}
      </span>
    </div>
  );
}
