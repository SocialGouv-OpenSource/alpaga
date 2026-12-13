// Interface mobile : sur téléphone (iOS, Android), ou avec ?mobile dans
// l’adresse pour la mettre au point dans un navigateur.

export const IS_MOBILE =
  typeof navigator !== "undefined" &&
  (/iPhone|iPod|Android/i.test(navigator.userAgent) || new URLSearchParams(location.search).has("mobile"));

/** Android (sinon iOS, sur téléphone) : pour nommer les bons réglages. */
export const IS_ANDROID = typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);
