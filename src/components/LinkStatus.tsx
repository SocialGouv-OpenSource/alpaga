// Adresse du lien d’un message, ou de la description du canal (#2006), qui prend le focus au
// clavier (#245), en bas de la fenêtre, comme la barre d’état d’un navigateur. Au survol de la
// souris, l’info-bulle des liens (`title`) la montre déjà.

import { useEffect, useState } from "react";

const LINKS = ".md a[href]:not(.pill), .head a[href]:not(.pill)";

export function LinkStatus() {
  const [shown, setShown] = useState<{ href: string; right: boolean } | null>(null);
  useEffect(() => {
    const show = (e: FocusEvent) => {
      const link = e.target instanceof Element ? e.target.closest<HTMLAnchorElement>(LINKS) : null;
      if (!link?.matches(":focus-visible")) return setShown(null);
      // Un lien tout en bas à gauche : la bulle passe à droite pour ne pas le couvrir.
      const box = link.getBoundingClientRect();
      setShown({ href: link.getAttribute("href") ?? "", right: box.left < 500 && box.bottom > window.innerHeight - 40 });
    };
    const hide = () => setShown(null);
    // Échap la masque sans déplacer le focus (RGAA 10.13).
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape") setShown(null);
    };
    document.addEventListener("focusin", show);
    document.addEventListener("focusout", hide);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("focusin", show);
      document.removeEventListener("focusout", hide);
      document.removeEventListener("keydown", escape);
    };
  }, []);
  if (!shown) return null;
  // Visible seulement : un lecteur d’écran lit déjà l’adresse, description du lien (`title`).
  return (
    <div className={shown.right ? "link-status right" : "link-status"} aria-hidden="true">
      {shown.href}
    </div>
  );
}
