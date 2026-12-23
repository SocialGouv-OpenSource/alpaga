// Les appels, à l'essai : rejoindre l'appel Tchap du canal avec Element
// Call, que le moteur ouvre dans un onglet de la fenêtre (src-tauri/src/appel.rs).
// Le bouton n'existe que si les appels sont allumés dans les réglages, et la case
// n'y est que sur Mac.

import { useEffect, useRef, useState } from "react";
import { useStore } from "../lib/store";
import type { Channel } from "../lib/types";
import { IconVideo } from "../components/icons";
import { SIMULEE } from "../coque/moteur";
import { useIntegrationActive } from "../coque/reglage";
import { type EtatAppel, visio } from "./moteur";
import "./bouton-appel.css";

/** L'état de l'appel du canal, relu toutes les 4 secondes tant qu'il est affiché. */
function useCallState(roomId: string, enabled: boolean): EtatAppel | null {
  const [state, setState] = useState<EtatAppel | null>(null);
  useEffect(() => {
    setState(null);
    if (!enabled) return;
    let gone = false;
    const read = () =>
      visio
        .etat(roomId)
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

/** Ce que la personne doit savoir avant d'entrer, quand des participants passent par un autre service d'appel. */
export function avertissement(participants: number): string {
  return participants === 1
    ? "1 participant passe par un autre service d’appel\u00a0: vous ne le verrez pas et ne l’entendrez pas."
    : `${participants} participants passent par un autre service d’appel\u00a0: vous ne les verrez pas et ne les entendrez pas.`;
}

/** Un seul appel à la fois : ce qui se dit près du bouton quand un autre est déjà ouvert. */
export const DEJA_OUVERT = "Un appel est déjà ouvert. Raccrochez d’abord.";

/** Ce qui retient d'entrer : des participants qu'on ne verra pas, ou un appel déjà ouvert. */
type Retenue = { quoi: "autreService"; participants: number } | { quoi: "dejaOuvert" } | null;

/**
 * En-tête du canal. Un appel est en cours : « Rejoindre l'appel ». Sinon rien :
 * ouvrir Element Call sans appel en cours en lancerait un, et préviendrait les
 * membres du salon. Le moteur le refuse aussi. Rien non plus tant que les appels
 * sont éteints dans les réglages.
 */
export function CallButton({ c }: { c: Channel }) {
  const real = useStore((s) => s.mode === "tauri");
  const actifs = useIntegrationActive("visio");
  const enabled = SIMULEE || (actifs && real);
  const state = useCallState(c.id, enabled);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);
  const [retenue, setRetenue] = useState<Retenue>(null);
  useEffect(() => {
    setError(null);
    setRetenue(null);
  }, [c.id]);
  // L'encart prend le focus quand il apparaît, une fois.
  const note = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (retenue) note.current?.focus();
  }, [retenue]);
  if (!enabled) return null;
  const join = (malgreTout: boolean) => {
    setError(null);
    setRetenue(null);
    setOpening(true);
    const dark = document.documentElement.dataset.theme === "dark";
    visio
      .rejoindre(c.id, dark, malgreTout)
      .then((suite) => {
        if (suite.suite === "autreService") setRetenue({ quoi: "autreService", participants: suite.participants });
        else if (suite.suite === "dejaOuvert") setRetenue({ quoi: "dejaOuvert" });
      })
      .catch((e) => setError(String(e)))
      .finally(() => setOpening(false));
  };
  const active = state?.enCours ?? false;
  // Ce qui retient d'entrer se dit sous le bouton, dans un encart qui prend le focus : le
  // lecteur d'écran le lit, et Échap le referme.
  const encart = (titre: string, texte: string, oui: string, faire: () => void, non: string) => (
    <div
      className="head-call-note"
      role="group"
      aria-label={titre}
      tabIndex={-1}
      ref={note}
      onKeyDown={(e) => e.key === "Escape" && setRetenue(null)}
    >
      <p role="alert">{texte}</p>
      <span className="head-call-choices">
        <button type="button" className="btn btn-primary" disabled={opening} onClick={faire}>
          {oui}
        </button>
        <button type="button" className="btn" onClick={() => setRetenue(null)}>
          {non}
        </button>
      </span>
    </div>
  );
  return (
    <div className="head-call">
      {active && (
        <button
          type="button"
          className="btn btn-primary head-call-join"
          disabled={opening || retenue !== null}
          onClick={() => join(false)}
        >
          <IconVideo size={16} />
          Rejoindre l’appel
          {state && state.participants > 0 && <span className="head-call-count">{state.participants}</span>}
        </button>
      )}
      {active &&
        retenue?.quoi === "autreService" &&
        encart(
          "Avant de rejoindre l’appel",
          avertissement(retenue.participants),
          "Rejoindre quand même",
          () => join(true),
          "Ne pas rejoindre",
        )}
      {active &&
        retenue?.quoi === "dejaOuvert" &&
        encart("Un appel est déjà ouvert", DEJA_OUVERT, "Aller à l’onglet Appel", () => visio.versLAppel(), "Rester ici")}
      {/* Toujours en place, pour que le lecteur d’écran annonce l’erreur. */}
      <span role="alert" className="head-call-error">
        {error}
      </span>
    </div>
  );
}
