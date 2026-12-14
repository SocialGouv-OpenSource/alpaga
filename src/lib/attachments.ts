// Pièces jointes des messages : tailles à la française, type affiché sur la
// carte, place réservée aux images, et verdicts de l’antivirus de Tchap déjà
// rendus (en mémoire, oubliés à la déconnexion).
import type { Attachment, MediaVerdict, Message } from "./types";

const UNITS = ["Ko", "Mo", "Go"];

/** Taille à la française : « 512 octets », « 86 Ko », « 1,2 Mo ». */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} ${bytes < 2 ? "octet" : "octets"}`;
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = value < 10 ? 1 : 0;
  return `${new Intl.NumberFormat("fr-FR", { maximumFractionDigits: digits }).format(value)} ${UNITS[unit]}`;
}

/** Type affiché sur la carte d’un fichier : son extension, en capitales (PDF, CSV…). */
export function fileType(name: string): string {
  return /\.([a-z0-9]{1,4})$/i.exec(name)?.[1].toUpperCase() ?? "";
}

/** « PDF · 1,2 Mo » : le type et la taille, ce qu’on en sait. */
export function fileMeta(attachment: Attachment): string {
  const size = attachment.size != null ? formatSize(attachment.size) : "";
  return [fileType(attachment.name), size].filter(Boolean).join(" · ") || "Fichier";
}

/** « plan-de-bascule.png · 86 Ko » : sous une image. */
export function imageMeta(attachment: Attachment): string {
  return attachment.size != null ? `${attachment.name} · ${formatSize(attachment.size)}` : attachment.name;
}

/** Place d’une image dans le message : 360 × 240 au plus, proportions gardées. */
export function imageBox(attachment: Attachment): { width: number; height: number } {
  const { width, height } = attachment;
  if (!width || !height || width <= 0 || height <= 0) return { width: 240, height: 160 };
  const scale = Math.min(1, 360 / width, 240 / height);
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

/** Légende d’une pièce jointe : le corps du message, s’il diffère du nom du fichier. */
export function captionOf(m: Message): string | null {
  return m.attachment && m.body.trim() && m.body !== m.attachment.name ? m.body : null;
}

const verdicts = new Map<string, MediaVerdict>();
const pending = new Map<string, Promise<MediaVerdict>>();

/** Verdict déjà rendu pour la pièce jointe de ce message. */
export const knownVerdict = (eventId: string) => verdicts.get(eventId);

/** Demande le verdict une seule fois, même si le message est affiché à plusieurs endroits. */
export function scanAttachment(eventId: string, scan: (eventId: string) => Promise<MediaVerdict>): Promise<MediaVerdict> {
  let request = pending.get(eventId);
  if (!request) {
    request = scan(eventId)
      .then((verdict) => {
        verdicts.set(eventId, verdict);
        return verdict;
      })
      .finally(() => pending.delete(eventId));
    pending.set(eventId, request);
  }
  return request;
}

/** Déconnexion : rien ne reste d’un compte à l’autre. */
export function forgetVerdicts() {
  verdicts.clear();
  pending.clear();
}
