// Icônes propres au mobile, au même trait que celles du bureau (24 × 24).

import type { ReactNode } from "react";

function Icon({ size = 22, children }: { size?: number; children: ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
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

/** Deux bulles : l’onglet des canaux et conversations. */
export const IconChats = ({ size }: P) => (
  <Icon size={size}>
    <path d="M17 9V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v11l3-3h3" />
    <path d="M21 21l-3-3h-7a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2z" />
  </Icon>
);

export const IconBack = ({ size = 24 }: P) => (
  <Icon size={size}>
    <path d="m15 18-6-6 6-6" />
  </Icon>
);

export const IconNext = ({ size = 18 }: P) => (
  <Icon size={size}>
    <path d="m9 18 6-6-6-6" />
  </Icon>
);

export const IconDown = ({ size = 16 }: P) => (
  <Icon size={size}>
    <path d="m6 9 6 6 6-6" />
  </Icon>
);

export const IconCompose = ({ size }: P) => (
  <Icon size={size}>
    <path d="M12 20h9" />
    <path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" />
  </Icon>
);

/** Un téléphone : les réglages propres à cet appareil (#500). */
export const IconPhone = ({ size }: P) => (
  <Icon size={size}>
    <rect x="7" y="2" width="10" height="20" rx="2" />
    <path d="M11 18h2" />
  </Icon>
);

/** Appareil photo : en prendre une, sous Android (#336). */
export const IconCamera = ({ size }: P) => (
  <Icon size={size}>
    <path d="M4 7h3l2-3h6l2 3h3a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2z" />
    <circle cx="12" cy="13" r="3.5" />
  </Icon>
);

/** Photos du téléphone, sous Android (#336) : une image. */
export const IconPhotos = ({ size }: P) => (
  <Icon size={size}>
    <rect x="3" y="4" width="18" height="16" rx="2" />
    <circle cx="8.5" cy="9.5" r="1.5" />
    <path d="m4 18 5-5 4 4 3-3 4 4" />
  </Icon>
);
