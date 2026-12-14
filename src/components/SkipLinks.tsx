// Liens d'évitement (RGAA 12.7) : les premiers arrêts de Tab, cachés jusqu'à ce
// qu'ils aient le focus. Ils mènent tout droit à la zone de saisie ou aux canaux.

import type { MouseEvent } from "react";
import { focusChannelList, focusComposer } from "../lib/focus";
import { useStore } from "../lib/store";

const go = (to: () => void) => (e: MouseEvent) => {
  e.preventDefault();
  to();
};

export function SkipLinks() {
  const ready = useStore((s) => s.session.kind === "ready");
  if (!ready) return null;
  return (
    <div className="skip-links">
      <a href="#saisie" onClick={go(focusComposer)}>
        Aller à la zone de saisie
      </a>
      <a href="#canaux" onClick={go(focusChannelList)}>
        Aller à la liste des canaux
      </a>
    </div>
  );
}
