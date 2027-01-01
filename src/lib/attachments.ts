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

/**
 * Nom d’une pièce jointe tel que la page l’affiche : chaque caractère de contrôle,
 * de mise en forme invisible (sens d’écriture compris) ou séparateur de ligne
 * devient « _ », comme dans le nom du fichier enregistré par le moteur.
 */
export function attachmentName(name: string): string {
  return name.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, "_");
}

/** Type affiché sur la carte d’un fichier : son extension, en capitales (PDF, CSV…). */
export function fileType(name: string): string {
  return /\.([a-z0-9]{1,4})$/i.exec(name)?.[1].toUpperCase() ?? "";
}

/** « PDF · 1,2 Mo » : le type et la taille, ce qu’on en sait. */
export function fileMeta(attachment: Attachment): string {
  const size = attachment.size != null ? formatSize(attachment.size) : "";
  return [fileType(attachmentName(attachment.name)), size].filter(Boolean).join(" · ") || "Fichier";
}

/** « plan-de-bascule.png · 86 Ko » : sous une image. */
export function imageMeta(attachment: Attachment): string {
  const name = attachmentName(attachment.name);
  return attachment.size != null ? `${name} · ${formatSize(attachment.size)}` : name;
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

/**
 * Son ou vidéo lu dans la conversation (#779) : au-delà, il ne passe pas par la mémoire de la
 * page, et seul « Télécharger » reste. Les messages vocaux et les vidéos de Tchap sont bien
 * plus petits.
 */
export const PLAY_LIMIT = 200 * 1024 * 1024;

/**
 * Type du Blob à lire (#779). Il vient de l’expéditeur : seul un type de son ou de vidéo est
 * gardé, jamais un `text/html` qui s’ouvrirait avec l’origine de l’app.
 */
export function playableType(mimetype: string | null): string {
  const type = (mimetype ?? "").trim().toLowerCase();
  return /^(audio|video)\/[\w.+-]+$/.test(type) || type === "application/ogg" ? type : "";
}

/** Hors Tchap (#1724) : écrit sur chaque pièce jointe, avant comme après le clic. */
export const UNSCANNED = "Fichier non analysé par un antivirus";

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
        // Le clic de la personne (#1724) a pu passer pendant la demande : il reste.
        const kept = verdicts.get(eventId) === "accepted" ? "accepted" : verdict;
        verdicts.set(eventId, kept);
        return kept;
      })
      .finally(() => pending.delete(eventId));
    pending.set(eventId, request);
  }
  return request;
}

/** Hors Tchap (#1724) : la personne a demandé cette pièce jointe, que personne n’a analysée. */
export const markAccepted = (eventId: string) => void verdicts.set(eventId, "accepted");

/** Déconnexion : rien ne reste d’un compte à l’autre. */
export function forgetVerdicts() {
  verdicts.clear();
  pending.clear();
}

// ---------------------------------------------------------------- copier l’image (#144)

/** L’image en PNG : le seul format d’image que tous les presse-papiers acceptent. */
export async function toPng(bytes: ArrayBuffer): Promise<Blob> {
  const head = new Uint8Array(bytes, 0, Math.min(4, bytes.byteLength));
  if (head[0] === 0x89 && head[1] === 0x50 && head[2] === 0x4e && head[3] === 0x47) {
    return new Blob([bytes], { type: "image/png" });
  }
  const bitmap = await createImageBitmap(new Blob([bytes]));
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  canvas.getContext("2d")?.drawImage(bitmap, 0, 0);
  bitmap.close();
  const png = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!png) throw new Error("image illisible");
  return png;
}

/**
 * Copie une image dans le presse-papiers. L’écriture part dès le clic, avec
 * l’image à venir : WebKit n’accepte la copie que pendant le geste de
 * l’utilisateur, et l’image arrive du moteur un peu après.
 */
export function copyImage(load: () => Promise<ArrayBuffer>): Promise<void> {
  const png = load().then(toPng);
  // Un échec revient par write().
  png.catch(() => undefined);
  return navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
}
