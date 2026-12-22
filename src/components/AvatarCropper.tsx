// Recadrage d’une photo de profil : cadre carré, image déplaçable et zoomable,
// exportée en JPEG. Seule l’image recadrée part vers Tchap, jamais l’originale.

import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";

/** Côté du cadre à l’écran, en pixels. */
const VIEW = 240;
/** Côté maximal de l’image envoyée : net sur tous les écrans, léger à charger. */
const OUTPUT = 512;
const MAX_ZOOM = 4;
/** Au-delà, la photo pèserait trop lourd en mémoire une fois décodée. */
const MAX_FILE = 30 * 1024 * 1024;

/**
 * Photo (taille d’origine), zoom, et décalage de son centre par rapport au
 * centre du cadre, en pixels d’écran.
 */
type Crop = { w: number; h: number; zoom: number; x: number; y: number };

/** Échelle à zoom 1 : la photo couvre tout le cadre. */
const baseOf = (c: Crop) => VIEW / Math.min(c.w, c.h);

/** La photo ne laisse jamais de vide dans le cadre. */
function clamped(c: Crop): Crop {
  const scale = baseOf(c) * c.zoom;
  const maxX = Math.max(0, (c.w * scale - VIEW) / 2);
  const maxY = Math.max(0, (c.h * scale - VIEW) / 2);
  return { ...c, x: Math.min(maxX, Math.max(-maxX, c.x)), y: Math.min(maxY, Math.max(-maxY, c.y)) };
}

/** Nouveau zoom ; le point au centre du cadre y reste. */
function zoomed(c: Crop, next: number): Crop {
  const zoom = Math.min(MAX_ZOOM, Math.max(1, next));
  return clamped({ ...c, zoom, x: (c.x * zoom) / c.zoom, y: (c.y * zoom) / c.zoom });
}

interface Props {
  file: File;
  busy: boolean;
  onCancel(): void;
  onDone(data: Uint8Array, mime: string): void;
  onError(message: string): void;
}

export function AvatarCropper({ file, busy, onCancel, onDone, onError }: Props) {
  const [src, setSrc] = useState<string | null>(null);
  const [crop, setCrop] = useState<Crop | null>(null);
  const image = useRef<HTMLImageElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const drag = useRef<{ pointer: number; startX: number; startY: number; fromX: number; fromY: number } | null>(
    null,
  );
  const report = useRef(onError);
  useEffect(() => {
    report.current = onError;
  });

  useEffect(() => {
    setCrop(null);
    if (file.size > MAX_FILE) {
      report.current("Photo trop lourde : 30 Mo au plus.");
      return;
    }
    const url = URL.createObjectURL(file);
    setSrc(url);
    return () => URL.revokeObjectURL(url);
  }, [file]);

  // Molette : écouteur non passif, pour que la fenêtre ne défile pas en même temps.
  useEffect(() => {
    const el = frame.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      setCrop((c) => c && zoomed(c, c.zoom * Math.exp(-e.deltaY / 300)));
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (!crop || busy) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { pointer: e.pointerId, startX: e.clientX, startY: e.clientY, fromX: crop.x, fromY: crop.y };
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d || d.pointer !== e.pointerId) return;
    const [x, y] = [d.fromX + e.clientX - d.startX, d.fromY + e.clientY - d.startY];
    setCrop((c) => c && clamped({ ...c, x, y }));
  };
  const onPointerUp = (e: PointerEvent<HTMLDivElement>) => {
    if (drag.current?.pointer === e.pointerId) drag.current = null;
  };
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 40 : 10;
    // Comme au glisser : la photo suit la flèche.
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    };
    const move = moves[e.key];
    if (move) setCrop((c) => c && clamped({ ...c, x: c.x + move[0], y: c.y + move[1] }));
    else if (e.key === "+" || e.key === "=") setCrop((c) => c && zoomed(c, c.zoom * 1.1));
    else if (e.key === "-") setCrop((c) => c && zoomed(c, c.zoom / 1.1));
    else return;
    e.preventDefault();
  };

  const save = () => {
    const img = image.current;
    if (!img || !crop) return;
    const scale = baseOf(crop) * crop.zoom;
    // Partie de la photo visible dans le cadre, en pixels de la photo.
    const side = VIEW / scale;
    const sx = crop.w / 2 - crop.x / scale - side / 2;
    const sy = crop.h / 2 - crop.y / scale - side / 2;
    const out = Math.max(1, Math.round(Math.min(OUTPUT, side)));
    try {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = out;
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("pas de dessin");
      // Fond blanc : le JPEG n’a pas de transparence.
      ctx.fillStyle = "#fff";
      ctx.fillRect(0, 0, out, out);
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(img, sx, sy, side, side, 0, 0, out, out);
      // `toDataURL`, pas `toBlob` : Chromium encode un `toBlob` pendant les temps morts de la
      // page, et sur un poste chargé le clic ne montrait rien pendant des secondes (#1034).
      const [, encoded] = canvas.toDataURL("image/jpeg", 0.9).split(",");
      if (!encoded) throw new Error("image vide");
      onDone(Uint8Array.from(atob(encoded), (c) => c.charCodeAt(0)), "image/jpeg");
    } catch {
      onError("Cette image ne peut pas être recadrée. Essayez une photo JPEG ou PNG.");
    }
  };

  const scale = crop ? baseOf(crop) * crop.zoom : 0;
  return (
    <div className="cropper-box">
      <div
        ref={frame}
        className="cropper"
        style={{ width: VIEW, height: VIEW }}
        tabIndex={0}
        role="img"
        aria-label="Cadrage de la photo : glissez ou utilisez les flèches pour la déplacer, + et − pour zoomer"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onKeyDown={onKeyDown}
      >
        {src && (
          <img
            ref={image}
            src={src}
            alt=""
            draggable={false}
            style={
              crop
                ? {
                    width: crop.w * scale,
                    height: crop.h * scale,
                    transform: `translate(-50%, -50%) translate(${crop.x}px, ${crop.y}px)`,
                  }
                : { visibility: "hidden" }
            }
            onLoad={(e) => {
              const { naturalWidth: w, naturalHeight: h } = e.currentTarget;
              if (w && h) setCrop({ w, h, zoom: 1, x: 0, y: 0 });
              else onError("Image vide.");
            }}
            onError={() => onError("Ce format d’image n’est pas pris en charge. Essayez une photo JPEG ou PNG.")}
          />
        )}
        <div className="cropper-mask" />
      </div>
      <label className="cropper-zoom">
        <span>Zoom</span>
        <input
          type="range"
          min={1}
          max={MAX_ZOOM}
          step={0.01}
          value={crop?.zoom ?? 1}
          disabled={!crop || busy}
          onChange={(e) => {
            const next = Number(e.target.value);
            setCrop((c) => c && zoomed(c, next));
          }}
        />
      </label>
      <p className="field-hint cropper-hint">Glissez la photo pour la placer dans le cercle.</p>
      <div className="cropper-actions">
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={onCancel}>
          Annuler
        </button>
        <button type="button" className="btn btn-primary" disabled={!crop || busy} onClick={save}>
          {busy ? "Envoi…" : "Enregistrer la photo"}
        </button>
      </div>
    </div>
  );
}
