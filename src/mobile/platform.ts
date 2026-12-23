// Interface mobile : sur téléphone (iOS, Android), ou avec ?mobile dans
// l’adresse pour la mettre au point dans un navigateur.

export const IS_MOBILE =
  // Node, pour les tests, a un navigator, mais pas de location.
  typeof navigator !== "undefined" &&
  typeof location !== "undefined" &&
  (/iPhone|iPod|Android/i.test(navigator.userAgent) || new URLSearchParams(location.search).has("mobile"));

/** Android (sinon iOS, sur téléphone) : pour nommer les bons réglages. */
export const IS_ANDROID = typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);

/** iPhone, dans l’app ou un navigateur. */
export const IS_IPHONE = typeof navigator !== "undefined" && /iPhone|iPod/i.test(navigator.userAgent);

/** Android 13 et plus confirme lui-même chaque copie. */
export const SYSTEM_COPY_FEEDBACK = IS_ANDROID && Number(/Android (\d+)/.exec(navigator.userAgent)?.[1] ?? 0) >= 13;
