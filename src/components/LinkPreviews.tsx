// Aperçus de liens préparés par l’expéditeur (#16, MSC4095) : titre et description joints au
// message par son application. Alpaga les affiche sans contacter le site. Le moteur ne garde
// que ceux d’un lien web écrit dans le message, aux textes bornés (`matrix/previews.rs`).
// Un lien de la Suite numérique a déjà sa carte (`LinkCards`) : pas d’aperçu en double.

import { useState } from "react";
import { firstLink, linkDestination, openExternal } from "../lib/links";
import { previewSrc, removeComposerPreview, restoreComposerPreview, useStore } from "../lib/store";
import { suiteLink } from "../lib/suite";
import type { LinkPreview } from "../lib/types";
import { IconClose, IconExternal } from "./icons";

export function LinkPreviews({ eventId, previews }: { eventId: string | null; previews?: LinkPreview[] }) {
  // Le rang de chaque aperçu dans le message : celui que le moteur connaît.
  const shown = (previews ?? []).map((p, index) => ({ p, index })).filter(({ p }) => !suiteLink(p.url));
  if (!shown.length) return null;
  return (
    <div className="link-cards">
      {shown.map(({ p, index }) => {
        const site = linkDestination(p.url) ?? p.url;
        const title = p.title ?? site;
        return (
          <div key={p.url} className="link-card">
            {p.image && eventId && <PreviewImage src={previewSrc(eventId, index)} />}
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

/**
 * Vignette d’un aperçu, servie par le moteur après le feu vert de l’antivirus de Tchap. Refusée
 * ou illisible, elle s’efface : l’aperçu garde son texte. Décorative : le titre dit le lien.
 */
function PreviewImage({ src }: { src?: string }) {
  const [broken, setBroken] = useState(false);
  if (!src || broken) return null;
  return (
    <img
      src={src}
      alt=""
      width={36}
      height={36}
      className="link-card-image"
      onError={() => setBroken(true)}
    />
  );
}

/**
 * L’aperçu que la zone de saisie joindra au message (#16, lot 4) : la page du premier lien
 * écrit, lue par le moteur. « Retirer l’aperçu » l’enlève, et ce lien n’en aura plus dans
 * cette zone de saisie. Le réglage « Aperçus de liens » (Apparence) coupe tout.
 */
export function ComposerPreview({ draftKey, onRemoved }: { draftKey: string; onRemoved: () => void }) {
  const preview = useStore((s) => s.composerPreviews[draftKey]);
  // Aperçu retiré, dont le lien est encore dans le texte : on peut se raviser (#628).
  const removed = useStore((s) => {
    const gone = s.removedPreviews[draftKey];
    return gone && firstLink(s.drafts[draftKey] ?? "") === gone.url ? gone : undefined;
  });
  if (!preview && removed)
    return (
      <div className="link-removed">
        <button
          type="button"
          className="btn-link"
          onClick={() => {
            restoreComposerPreview(draftKey);
            onRemoved();
          }}
        >
          Remettre l’aperçu de {linkDestination(removed.url) ?? removed.url}
        </button>
      </div>
    );
  if (!preview) return null;
  const site = linkDestination(preview.url) ?? preview.url;
  const title = preview.title ?? site;
  return (
    <div className="link-cards" aria-label="Aperçu joint au message">
      <div className="link-card">
        <div className="link-card-text">
          <div className="link-card-title ellipsis">
            <bdi>{title}</bdi>
          </div>
          {preview.description && (
            <div className="link-card-sub ellipsis">
              <bdi>{preview.description}</bdi>
            </div>
          )}
          <div className="link-card-sub ellipsis">{site}</div>
        </div>
        <button
          type="button"
          className="icon-btn"
          aria-label={`Retirer l’aperçu de ${site}`}
          title="Retirer l’aperçu : il ne partira pas avec le message"
          onClick={() => {
            removeComposerPreview(draftKey);
            onRemoved();
          }}
        >
          <IconClose size={16} />
        </button>
      </div>
    </div>
  );
}
