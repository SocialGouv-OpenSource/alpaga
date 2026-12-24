// Joindre un fichier sous Android (#336). Sur iPhone, le champ de fichier de la page ouvre
// le menu d’iOS : « Photothèque », « Prendre une photo », « Choisir un fichier ». La WebView
// d’Android n’a pas ce menu : sans précision, elle n’ouvre que les documents. Le trombone y
// ouvre donc une feuille des mêmes choix, et le champ dit au système lequel ouvrir.

/** Ce que l’agent veut joindre. */
export type AttachSource = "photos" | "camera" | "files";

/**
 * Ouvre le sélecteur du système pour `source`, par le champ de fichier `input`. À appeler
 * pendant le toucher : le navigateur ne l’ouvre pas sans un geste.
 * - photos : le sélecteur de photos d’Android, sans accès à la galerie entière ;
 * - camera : l’appareil photo du téléphone (attribut `capture`, lu par wry), sans
 *   autorisation à demander. La photo passe en mémoire, puis quitte le téléphone (#383) ;
 * - files : tous les documents.
 */
export function pickFiles(input: HTMLInputElement, source: AttachSource) {
  input.accept = source === "files" ? "" : "image/*";
  input.multiple = source !== "camera";
  if (source === "camera") input.setAttribute("capture", "environment");
  else input.removeAttribute("capture");
  input.click();
}
