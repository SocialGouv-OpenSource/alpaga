// Photos de l’appareil photo d’Android (#383). Quand un champ de fichier le propose
// (attribut `capture`), wry fait écrire la photo prise dans le dossier externe de l’app
// (`Android/data/…/files/Pictures`), sous « JPEG_<date>_<heure>_<n>.jpg », et ne l’efface
// jamais. Dès que la page la reçoit, elle en garde une copie en mémoire, puis Android
// efface ce dossier : envoyée, retirée de la zone de saisie ou abandonnée, la photo ne
// reste pas sur le téléphone.

import { IS_ANDROID } from "./platform";

/** Nom que wry donne à une photo prise (`File.createTempFile`). */
const CAMERA_PHOTO = /^JPEG_(\d{4})(\d\d)(\d\d)_(\d\d)(\d\d)(\d\d)_\d+\.jpg$/;

/** Pont de MainActivity. */
const bridge = () => (window as { AlpagaAndroid?: { clearPhotos?(): void } }).AlpagaAndroid;

/**
 * Remplace chaque photo prise par sa copie en mémoire, puis fait effacer le dossier des
 * photos. Une photo plus grosse que `limit` n’est pas lue, comme tout fichier joint
 * (#146) : refusée, elle ne servira pas. Une photo illisible reste sur le disque, et le
 * dossier n’est vidé qu’au prochain lancement.
 */
export async function takeCameraPhotos(files: File[], limit: number, android = IS_ANDROID): Promise<File[]> {
  if (!android || !files.some((file) => CAMERA_PHOTO.test(file.name))) return files;
  let copied = true;
  const kept = await Promise.all(
    files.map(async (file) => {
      if (!CAMERA_PHOTO.test(file.name) || file.size > limit) return file;
      try {
        // Le nom part avec la photo, et tout le canal le lit : la date et l’heure (#336).
        const name = file.name.replace(CAMERA_PHOTO, "Photo $1-$2-$3 $4.$5.$6.jpg");
        return new File([await file.arrayBuffer()], name, { type: file.type, lastModified: file.lastModified });
      } catch {
        copied = false;
        return file;
      }
    }),
  );
  if (copied) bridge()?.clearPhotos?.();
  return kept;
}
