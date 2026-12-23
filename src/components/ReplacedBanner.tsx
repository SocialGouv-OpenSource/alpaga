// Canal remplacé par une nouvelle version (#1139) : de quoi y aller, sur le bureau et au téléphone.

import { goToReplacement, isDirect } from "../lib/store";
import type { Channel } from "../lib/types";
import { IconAlert } from "./icons";

/**
 * Rien pour un canal ordinaire. L’ancien n’est jamais quitté à la place de l’agent : il reste
 * dans la liste tant que la nouvelle version n’est pas rejointe.
 */
export function ReplacedBanner({ c, mobile = false }: { c: Channel; mobile?: boolean }) {
  if (!c.replacedBy) return null;
  const direct = isDirect(c);
  const text = direct
    ? "Cette conversation a été remplacée par une nouvelle version."
    : "Ce canal a été remplacé par une nouvelle version.";
  const go = () => void goToReplacement(c);
  if (mobile)
    return (
      <button type="button" className="m-banner" onClick={go}>
        <IconAlert />
        <span>{text} Toucher pour y aller.</span>
      </button>
    );
  return (
    <div className="banner">
      <IconAlert />
      <span className="grow">{text}</span>
      <button type="button" className="btn-link" onClick={go}>
        {direct ? "Aller à la nouvelle conversation" : "Aller au nouveau canal"}
      </button>
    </div>
  );
}
