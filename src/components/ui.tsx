import { useEffect, useRef, useState, type ReactNode } from "react";
import { colorFor, initials } from "../lib/format";
import { avatarSrc } from "../lib/store";
import type { Channel } from "../lib/types";
import { IconGlobe, IconHash, IconLock, IconUsers } from "./icons";
import cafe from "../mobile/mascotte/cafe.webp";
import casque from "../mobile/mascotte/casque.webp";
import coucou from "../mobile/mascotte/coucou.webp";
import perplexe from "../mobile/mascotte/perplexe.webp";

/** Poses de la mascotte pour les états vides, partagées avec le mobile. */
const POSES = { cafe, casque, coucou, perplexe };
export type Pose = keyof typeof POSES;

/** État vide : la mascotte au-dessus de la phrase qui dit quoi faire. */
export function EmptyState({ pose, children }: { pose: Pose; children: ReactNode }) {
  return (
    <div className="empty-state">
      <img className={`empty-art ${pose}`} src={POSES[pose]} alt="" draggable={false} />
      <p className="empty">{children}</p>
    </div>
  );
}

/** Menu déroulant : se ferme au clic à côté ou sur Échap. */
export function useMenu() {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", esc);
    };
  }, [open]);
  return { open, setOpen, ref };
}

/**
 * Image d'un avatar (`mxc://`), posée sur ce qu'il y a dessous (initiales,
 * icône) une fois chargée ; si elle ne charge pas, ce dessous reste.
 */
export function AvatarImage({ avatar }: { avatar?: string | null }) {
  const src = avatarSrc(avatar);
  const [loaded, setLoaded] = useState<{ src: string; ok: boolean } | null>(null);
  if (!src) return null;
  const ok = loaded?.src === src ? loaded.ok : undefined;
  if (ok === false) return null;
  return (
    <img
      className={`avatar-img${ok ? " ready" : ""}`}
      src={src}
      alt=""
      loading="lazy"
      decoding="async"
      draggable={false}
      onLoad={() => setLoaded({ src, ok: true })}
      onError={() => setLoaded({ src, ok: false })}
    />
  );
}

interface AvatarProps {
  id: string;
  name: string;
  size?: number;
  /** Adresse `mxc://` de l'image ; sans elle, les initiales. */
  avatar?: string | null;
}

export function Avatar({ id, name, size = 36, avatar }: AvatarProps) {
  return (
    <span
      className="avatar"
      aria-hidden="true"
      style={{ width: size, height: size, background: colorFor(id), fontSize: Math.max(8, Math.round(size * 0.36)) }}
    >
      {initials(name)}
      <AvatarImage avatar={avatar} />
    </span>
  );
}

/** Image d'un salon à la place de son icône, qui reste si l'image manque. */
export function RoomImage({ avatar, children }: { avatar?: string | null; children: ReactNode }) {
  if (!avatarSrc(avatar)) return <>{children}</>;
  return (
    <span className="room-image">
      {children}
      <AvatarImage avatar={avatar} />
    </span>
  );
}

/**
 * Icône d'un canal : son image s'il en a une, sinon # (équipe), cadenas
 * (invitation), globe (forum), groupe ; avatar de l'autre personne pour un
 * message direct.
 */
export function ChannelIcon({ channel }: { channel: Channel }) {
  if (channel.kind === "dm")
    return <Avatar id={channel.peer ?? channel.id} name={channel.name} size={20} avatar={channel.avatar} />;
  const icon =
    channel.kind === "team" ? (
      <IconHash />
    ) : channel.kind === "forum" ? (
      <IconGlobe />
    ) : channel.kind === "group" ? (
      <IconUsers />
    ) : (
      <IconLock />
    );
  return <RoomImage avatar={channel.avatar}>{icon}</RoomImage>;
}

export function accessLabel(c: Channel, external: boolean | null): string {
  const crypto = c.encrypted ? "chiffré" : "non chiffré";
  if (c.kind === "dm") return `Message direct · ${crypto}`;
  if (c.kind === "group") return `Groupe · ${crypto}`;
  const who = c.kind === "team" ? "Toute l’équipe" : c.kind === "forum" ? "Forum public" : "Sur invitation";
  return `${who}${external ? " · externes autorisés" : ""} · ${crypto}`;
}

export function channelIntro(c: Channel, teamName: string, external: boolean | null): string {
  if (c.kind === "dm" || c.kind === "group")
    return c.encrypted
      ? "Les messages de cette conversation sont chiffrés de bout en bout."
      : "Conversation privée.";
  const base =
    c.kind === "team"
      ? `Les membres de ${teamName} trouvent ce canal dans « Parcourir les canaux » et le rejoignent en un clic.`
      : c.kind === "forum"
        ? "Forum ouvert à tous les agents de Tchap."
        : "Seules les personnes invitées voient ce canal.";
  const topic = c.topic ? `${c.topic.replace(/[.\s]+$/, "")}. ` : "";
  return topic + base + (external ? " Des externes y sont invités nommément." : "");
}
