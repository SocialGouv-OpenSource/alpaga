// Aperçus de liens préparés par l’expéditeur (#16, MSC4095) : titre et description joints au
// message par son application. Alpaga les affiche sans contacter le site. Le moteur ne garde
// que ceux d’un lien web écrit dans le message, aux textes bornés (`matrix/previews.rs`).
// Un lien de la Suite numérique a déjà sa carte (`LinkCards`) : pas d’aperçu en double.

import { linkDestination, openExternal } from "../lib/links";
import { suiteLink } from "../lib/suite";
import type { LinkPreview } from "../lib/types";
import { IconExternal } from "./icons";

export function LinkPreviews({ previews }: { previews?: LinkPreview[] }) {
  const shown = (previews ?? []).filter((p) => !suiteLink(p.url));
  if (!shown.length) return null;
  return (
    <div className="link-cards">
      {shown.map((p) => {
        const site = linkDestination(p.url) ?? p.url;
        const title = p.title ?? site;
        return (
          <div key={p.url} className="link-card">
            <div className="link-card-text">
              <div className="link-card-title ellipsis">
                <bdi>{title}</bdi>
              </div>
              {p.description && (
                <div className="link-card-sub ellipsis">
                  <bdi>{p.description}</bdi>
                </div>
              )}
              <div className="link-card-sub ellipsis">{site}</div>
            </div>
            <button
              type="button"
              className="btn btn-sm btn-icon btn-secondary"
              aria-label={`Ouvrir ${title} (${site})`}
              title={`${p.url} (navigateur)`}
              onClick={() => openExternal(p.url)}
            >
              <IconExternal size={16} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
