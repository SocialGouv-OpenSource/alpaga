// Icônes en SVG (tracés au trait, 24 × 24), reprises de la maquette.

import type { ReactNode } from "react";

function Icon({ size = 16, width = 2, children }: { size?: number; width?: number; children: ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={width}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className="icon"
    >
      {children}
    </svg>
  );
}

type P = { size?: number };

export const IconSearch = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="11" cy="11" r="7" />
    <path d="m20 20-3.5-3.5" />
  </Icon>
);
export const IconMenu = ({ size }: P) => (
  <Icon size={size}>
    <path d="M4 6h16M4 12h16M4 18h16" />
  </Icon>
);
export const IconHash = ({ size }: P) => (
  <Icon size={size}>
    <path d="M5 9h14M5 15h14M10 3 8 21M16 3l-2 18" />
  </Icon>
);
export const IconLock = ({ size }: P) => (
  <Icon size={size}>
    <rect x="5" y="11" width="14" height="10" rx="2" />
    <path d="M8 11V7a4 4 0 0 1 8 0v4" />
  </Icon>
);
export const IconGlobe = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="9" />
    <path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" />
  </Icon>
);
export const IconUsers = ({ size }: P) => (
  <Icon size={size}>
    <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
    <circle cx="9" cy="7" r="4" />
    <path d="M22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75" />
  </Icon>
);
export const IconThreads = ({ size }: P) => (
  <Icon size={size}>
    <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />
    <path d="M8 9h8M8 13h5" />
  </Icon>
);
export const IconAt = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="4" />
    <path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8" />
  </Icon>
);
export const IconBookmark = ({ size }: P) => (
  <Icon size={size}>
    <path d="M19 21l-7-5-7 5V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z" />
  </Icon>
);
export const IconChevron = ({ size = 12 }: P) => (
  <Icon size={size} width={2.5}>
    <path d="m9 6 6 6-6 6" />
  </Icon>
);
export const IconPlus = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 5v14M5 12h14" />
  </Icon>
);
/** Dézoomer (#781) : le trait seul. */
export const IconMinus = ({ size }: P) => (
  <Icon size={size}>
    <path d="M5 12h14" />
  </Icon>
);
export const IconPen = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 20h9" />
    <path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4z" />
  </Icon>
);
export const IconGrid = ({ size }: P) => (
  <Icon size={size}>
    <rect x="3" y="3" width="7" height="7" rx="1" />
    <rect x="14" y="3" width="7" height="7" rx="1" />
    <rect x="3" y="14" width="7" height="7" rx="1" />
    <rect x="14" y="14" width="7" height="7" rx="1" />
  </Icon>
);
export const IconClose = ({ size = 18 }: P) => (
  <Icon size={size}>
    <path d="M18 6 6 18M6 6l12 12" />
  </Icon>
);
export const IconReply = ({ size }: P) => (
  <Icon size={size}>
    <path d="M9 14 4 9l5-5" />
    <path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11" />
  </Icon>
);
/** Transférer un message (#616) : la flèche de la réponse, dans l’autre sens. */
export const IconForward = ({ size }: P) => (
  <Icon size={size}>
    <path d="m15 14 5-5-5-5" />
    <path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13" />
  </Icon>
);
/** Sondage (#627) : trois barres de résultats. */
export const IconPoll = ({ size }: P) => (
  <Icon size={size}>
    <path d="M5 20v-6M12 20V5M19 20v-9M3 20h18" />
  </Icon>
);
/** Raccourcis clavier (#651). */
export const IconKeyboard = ({ size }: P) => (
  <Icon size={size}>
    <rect x="3" y="6" width="18" height="12" rx="2" />
    <path d="M7 10h.01M11 10h.01M15 10h.01M7 14h10" />
  </Icon>
);
/** Image (#671). */
export const IconImage = ({ size }: P) => (
  <Icon size={size}>
    <rect x="3" y="4" width="18" height="16" rx="2" />
    <circle cx="9" cy="10" r="1.5" />
    <path d="m21 16-5-5-9 9" />
  </Icon>
);
/** Voir en grand (#671). */
export const IconExpand = ({ size }: P) => (
  <Icon size={size}>
    <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />
  </Icon>
);
export const IconCode = ({ size }: P) => (
  <Icon size={size}>
    <path d="m16 18 6-6-6-6M8 6l-6 6 6 6" />
  </Icon>
);
export const IconClip = ({ size }: P) => (
  <Icon size={size}>
    <path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48" />
  </Icon>
);
export const IconFile = ({ size }: P) => (
  <Icon size={size}>
    <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
    <path d="M14 3v5h5" />
  </Icon>
);
export const IconAlert = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 9v4M12 17h.01" />
    <path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z" />
  </Icon>
);
export const IconLogout = ({ size }: P) => (
  <Icon size={size}>
    <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4M16 17l5-5-5-5M21 12H9" />
  </Icon>
);
export const IconKey = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="7.5" cy="15.5" r="4.5" />
    <path d="m10.7 12.3 9.8-9.8M17 6l3 3M14.5 8.5l2 2" />
  </Icon>
);

export const IconUserPlus = ({ size }: P) => (
  <Icon size={size}>
    <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
    <circle cx="9" cy="7" r="4" />
    <path d="M19 8v6M22 11h-6" />
  </Icon>
);

export const IconSettings = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.6 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.6a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
  </Icon>
);

export const IconBell = ({ size }: P) => (
  <Icon size={size}>
    <path d="M18 8A6 6 0 0 0 6 8c0 7-3 9-3 9h18s-3-2-3-9" />
    <path d="M13.73 21a2 2 0 0 1-3.46 0" />
  </Icon>
);
/** Micro : enregistrer un message vocal (#964). */
export const IconMic = ({ size }: P) => (
  <Icon size={size}>
    <rect x="9" y="3" width="6" height="11" rx="3" />
    <path d="M5 11a7 7 0 0 0 14 0M12 18v3" />
  </Icon>
);
/** Horloge remontée : l’historique des modifications d’un message (#965). */
export const IconHistory = ({ size }: P) => (
  <Icon size={size}>
    <path d="M3 12a9 9 0 1 0 3-6.7" />
    <path d="M3 4v4h4" />
    <path d="M12 7v5l3 2" />
  </Icon>
);
/** Horloge : un rappel (#661). */
export const IconClock = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 7v5l3 2" />
  </Icon>
);
/** Enveloppe marquée d'un point : « Marquer comme non lu » (#741). */
export const IconUnread = ({ size }: P) => (
  <Icon size={size}>
    <path d="M4 6h11M4 6v12h16v-7" />
    <path d="M4 6l8 7 3.5-3" />
    <circle cx="19" cy="6" r="2.5" />
  </Icon>
);
/** Cloche barrée : notifications coupées. */
export const IconBellOff = ({ size }: P) => (
  <Icon size={size}>
    <path d="M13.73 21a2 2 0 0 1-3.46 0" />
    <path d="M18.63 13A17.89 17.89 0 0 1 18 8" />
    <path d="M6.26 6.26A5.86 5.86 0 0 0 6 8c0 7-3 9-3 9h14" />
    <path d="M18 8a6 6 0 0 0-9.33-5" />
    <path d="m1 1 22 22" />
  </Icon>
);

export const IconMore = ({ size }: P) => (
  <Icon size={size} width={2.5}>
    <circle cx="5" cy="12" r="1" />
    <circle cx="12" cy="12" r="1" />
    <circle cx="19" cy="12" r="1" />
  </Icon>
);

export const IconLink = ({ size }: P) => (
  <Icon size={size}>
    <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
    <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
  </Icon>
);

export const IconQuote = ({ size }: P) => (
  <Icon size={size}>
    <path d="M17 6H3M21 12H8M21 18H8M3 12v6" />
  </Icon>
);

/** Répondre en citant (#603) : des guillemets, distincts de la citation de mise en forme et de la flèche des fils. */
export const IconQuoteReply = ({ size }: P) => (
  <Icon size={size}>
    <path d="M10 9a2.5 2.5 0 1 1-5 0a2.5 2.5 0 0 1 5 0c0 4-2 7-5 8" />
    <path d="M19 9a2.5 2.5 0 1 1-5 0a2.5 2.5 0 0 1 5 0c0 4-2 7-5 8" />
  </Icon>
);

export const IconList = ({ size }: P) => (
  <Icon size={size}>
    <path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01" />
  </Icon>
);

export const IconListOrdered = ({ size }: P) => (
  <Icon size={size}>
    <path d="M10 6h11M10 12h11M10 18h11M4 6h1v4M4 10h2M6 18H4c0-1 2-2 2-3s-1-1.5-2-1" />
  </Icon>
);

export const IconUser = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="12" cy="8" r="4" />
    <path d="M4 21c0-4.4 3.6-8 8-8s8 3.6 8 8" />
  </Icon>
);

export const IconCopy = ({ size }: P) => (
  <Icon size={size}>
    <rect x="9" y="9" width="12" height="12" rx="2" />
    <path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1" />
  </Icon>
);

/** Texte à sélectionner : un curseur de texte entre deux crochets. */
export const IconSelectText = ({ size }: P) => (
  <Icon size={size}>
    <path d="M9 4h1a2 2 0 0 1 2 2 2 2 0 0 1 2-2h1M15 20h-1a2 2 0 0 1-2-2 2 2 0 0 1-2 2H9M12 6v12" />
    <path d="M6 8H4a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2M18 8h2a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-2" />
  </Icon>
);

/** Lien qui s’ouvre dans le navigateur. */
export const IconExternal = ({ size }: P) => (
  <Icon size={size}>
    <path d="M14 4h6v6M20 4 10 14" />
    <path d="M19 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h5" />
  </Icon>
);

/** Espace par défaut : salons rangés dans aucun espace. */
export const IconHome = ({ size }: P) => (
  <Icon size={size}>
    <path d="M3 10.5 12 3l9 7.5" />
    <path d="M5 9v11a1 1 0 0 0 1 1h4v-6h4v6h4a1 1 0 0 0 1-1V9" />
  </Icon>
);

/** Apparence : thème clair ou sombre. */
export const IconContrast = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor" />
  </Icon>
);

/** À propos d’Alpaga. */
export const IconInfo = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="9" />
    <path d="M12 11v5" />
    <path d="M12 7.5h.01" />
  </Icon>
);

/** Choix en cours dans un menu. */
export const IconCheck = ({ size }: P) => (
  <Icon size={size}>
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  </Icon>
);

/** Section de la barre latérale. */
export const IconFolder = ({ size }: P) => (
  <Icon size={size}>
    <path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2.5h7.5A2.5 2.5 0 0 1 21 10v7.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5z" />
  </Icon>
);

export const IconArrowLeft = ({ size }: P) => (
  <Icon size={size}>
    <path d="M19 12H5" />
    <path d="m11 6-6 6 6 6" />
  </Icon>
);

export const IconArrowRight = ({ size }: P) => (
  <Icon size={size}>
    <path d="M5 12h14" />
    <path d="m13 6 6 6-6 6" />
  </Icon>
);

/** Élargir le panneau de droite : son bord gauche part vers la gauche (#344). */
export const IconChevronsLeft = ({ size }: P) => (
  <Icon size={size}>
    <path d="m11 17-5-5 5-5" />
    <path d="m18 17-5-5 5-5" />
  </Icon>
);

/** Rétrécir le panneau de droite. */
export const IconChevronsRight = ({ size }: P) => (
  <Icon size={size}>
    <path d="m6 17 5-5-5-5" />
    <path d="m13 17 5-5-5-5" />
  </Icon>
);

export const IconArrowUp = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 19V5" />
    <path d="m6 11 6-6 6 6" />
  </Icon>
);

export const IconArrowDown = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 5v14" />
    <path d="m6 13 6 6 6-6" />
  </Icon>
);

export const IconTrash = ({ size }: P) => (
  <Icon size={size}>
    <path d="M4 7h16" />
    <path d="M10 11v6" />
    <path d="M14 11v6" />
    <path d="m6 7 1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12" />
    <path d="M9 7V4h6v3" />
  </Icon>
);

/** Message direct : une bulle. */
export const IconMessage = ({ size }: P) => (
  <Icon size={size}>
    <path d="M5 5h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-7l-5 4v-4H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z" />
  </Icon>
);
/** Le combiné : l’appel de groupe (#1160). La caméra reste à la réunion Visio (#840). */
export const IconCall = ({ size }: P) => (
  <Icon size={size}>
    <path d="M22 16.9v3a2 2 0 0 1-2.2 2 19.8 19.8 0 0 1-8.6-3.1 19.5 19.5 0 0 1-6-6A19.8 19.8 0 0 1 2.1 4.2 2 2 0 0 1 4.1 2h3a2 2 0 0 1 2 1.7c.1 1 .4 1.9.7 2.8a2 2 0 0 1-.5 2.1L8.1 9.9a16 16 0 0 0 6 6l1.3-1.3a2 2 0 0 1 2.1-.4c.9.3 1.8.6 2.8.7a2 2 0 0 1 1.7 2z" />
  </Icon>
);
export const IconVideo = ({ size }: P) => (
  <Icon size={size}>
    <rect x="2" y="6" width="14" height="12" rx="2" />
    <path d="m16 10.5 6-3.5v10l-6-3.5" />
  </Icon>
);
export const IconDoc = ({ size }: P) => (
  <Icon size={size}>
    <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
    <path d="M14 3v5h5M9 13h6M9 17h4" />
  </Icon>
);
export const IconTable = ({ size }: P) => (
  <Icon size={size}>
    <rect x="3" y="4" width="18" height="16" rx="2" />
    <path d="M3 10h18M3 15h18M9 4v16" />
  </Icon>
);
export const IconSend = ({ size }: P) => (
  <Icon size={size}>
    <path d="m22 2-11 11" />
    <path d="m22 2-7 20-4-9-9-4z" />
  </Icon>
);
export const IconSmile = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="10" />
    <path d="M8 14s1.5 2 4 2 4-2 4-2" />
    <path d="M9 9h.01" />
    <path d="M15 9h.01" />
  </Icon>
);
/** Épingle : tête et pointe. */
export const IconPin = ({ size }: P) => (
  <Icon size={size}>
    <path d="M9 3h6l-1 6 3.5 4h-11L10 9z" />
    <path d="M12 13v8" />
  </Icon>
);
/** Position partagée (#782) : le repère de carte. */
export const IconMapPin = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 21s-7-6.2-7-11.5a7 7 0 0 1 14 0C19 14.8 12 21 12 21z" />
    <circle cx="12" cy="9.5" r="2.5" />
  </Icon>
);
/** Lire un son ou une vidéo (#779) : le triangle. */
export const IconPlay = ({ size }: P) => (
  <Icon size={size}>
    <path d="M7 4.5v15l12-7.5z" />
  </Icon>
);
/** Plein écran d'une vidéo (#1484) : quatre coins, vers l'extérieur ou vers l'intérieur. */
export const IconFullscreen = ({ size }: P) => (
  <Icon size={size}>
    <path d="M9 4H4v5M15 4h5v5M20 15v5h-5M9 20H4v-5" />
  </Icon>
);
export const IconFullscreenExit = ({ size }: P) => (
  <Icon size={size}>
    <path d="M9 4v5H4M15 4v5h5M20 15h-5v5M9 20v-5H4" />
  </Icon>
);
/** Lecteur des sons (#1484) : deux barres, puis le haut-parleur, avec ses ondes ou barré. */
export const IconPause = ({ size }: P) => (
  <Icon size={size}>
    <path d="M8 5v14M16 5v14" />
  </Icon>
);
export const IconSound = ({ size }: P) => (
  <Icon size={size}>
    <path d="M11 5 6 9H3v6h3l5 4z" />
    <path d="M15 9a4 4 0 0 1 0 6M18 6a8 8 0 0 1 0 12" />
  </Icon>
);
export const IconMuted = ({ size }: P) => (
  <Icon size={size}>
    <path d="M11 5 6 9H3v6h3l5 4z" />
    <path d="m16 9 5 6M21 9l-5 6" />
  </Icon>
);
/** Télécharger : une flèche vers un plateau. */
export const IconDownload = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 4v11" />
    <path d="m7 10 5 5 5-5" />
    <path d="M5 20h14" />
  </Icon>
);
/** Partager, comme sur iPhone : la boîte et la flèche vers le haut (#336). */
export const IconShareIos = ({ size }: P) => (
  <Icon size={size}>
    <path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8" />
    <path d="m16 6-4-4-4 4" />
    <path d="M12 2v13" />
  </Icon>
);
/** Partager, comme sous Android : trois points reliés (#336). */
export const IconShareAndroid = ({ size }: P) => (
  <Icon size={size}>
    <circle cx="18" cy="5" r="3" />
    <circle cx="6" cy="12" r="3" />
    <circle cx="18" cy="19" r="3" />
    <path d="m8.59 13.51 6.83 3.98" />
    <path d="m15.41 6.51-6.82 3.98" />
  </Icon>
);
/** Déposer des fichiers : un nuage et une flèche. */
export const IconUpload = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 20v-9" />
    <path d="m8 14 4-4 4 4" />
    <path d="M20 16.6A4.5 4.5 0 0 0 17.5 8h-1.3A7 7 0 1 0 4 14.9" />
  </Icon>
);
/** « Gaufre » : le menu des services de La Suite numérique. */
export const IconWaffle = ({ size = 20 }: P) => (
  <Icon size={size} width={0}>
    {[5, 12, 19].flatMap((y) =>
      [5, 12, 19].map((x) => <circle key={`${x}-${y}`} cx={x} cy={y} r="2.2" fill="currentColor" />),
    )}
  </Icon>
);
