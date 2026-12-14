// Feuille d’un lien (#245) : au doigt, pas de survol pour lire l’adresse d’un lien avant
// de l’ouvrir. Elle montre le site où il mène, puis son adresse complète : au toucher,
// quand le texte du lien ne montre pas déjà ce site ; à l’appui long, toujours.

import { useId } from "react";
import { IconCopy, IconExternal } from "../components/icons";
import { copyText } from "../lib/clipboard";
import { errorText } from "../lib/format";
import { linkDestination, openExternal, textShowsDestination } from "../lib/links";
import { notify } from "../lib/store";
import { closeSheet } from "./nav";
import { SYSTEM_COPY_FEEDBACK } from "./platform";

export function LinkSheet({ href, text }: { href: string; text: string }) {
  const about = useId();
  const mail = /^mailto:/i.test(href);
  const destination = linkDestination(href) ?? href;
  // Le texte du lien, quand il dit autre chose que l’adresse.
  const shown = text.trim();
  const label = shown && shown !== href && !textShowsDestination(shown, href) ? shown : null;
  const copy = () =>
    copyText(mail ? destination : href).then(
      () => SYSTEM_COPY_FEEDBACK || notify("Adresse copiée."),
      (e) => notify(errorText(e)),
    );
  return (
    <>
      <div id={about} className="m-sheet-preview m-sheet-link">
        {label && <span className="m-sheet-link-text">« {label} »</span>}
        <span>{mail ? "Ce lien prépare un e-mail à" : "Ce lien mène vers"}</span>
        <strong className="m-sheet-link-site">{destination}</strong>
        {!mail && <span className="m-sheet-link-href">{href}</span>}
      </div>
      <button
        type="button"
        className="m-sheet-item"
        aria-describedby={about}
        onClick={() => {
          closeSheet();
          openExternal(href);
        }}
      >
        <IconExternal size={20} />
        {mail ? "Écrire l’e-mail" : "Ouvrir dans le navigateur"}
      </button>
      <button
        type="button"
        className="m-sheet-item"
        onClick={() => {
          closeSheet();
          void copy();
        }}
      >
        <IconCopy size={20} />
        {mail ? "Copier l’adresse e-mail" : "Copier l’adresse"}
      </button>
    </>
  );
}
