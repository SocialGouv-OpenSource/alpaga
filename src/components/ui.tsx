import { colorFor, initials } from "../lib/format";
import type { Channel } from "../lib/types";
import { IconGlobe, IconHash, IconLock, IconUsers } from "./icons";

export function Avatar({ id, name, size = 36 }: { id: string; name: string; size?: number }) {
  return (
    <span
      className="avatar"
      aria-hidden="true"
      style={{ width: size, height: size, background: colorFor(id), fontSize: Math.max(8, Math.round(size * 0.36)) }}
    >
      {initials(name)}
    </span>
  );
}

/** Icône d'un canal : # (équipe), cadenas (invitation), globe (forum), avatar (message direct). */
export function ChannelIcon({ channel, presence = false }: { channel: Channel; presence?: boolean }) {
  switch (channel.kind) {
    case "team":
      return <IconHash />;
    case "forum":
      return <IconGlobe />;
    case "group":
      return <IconUsers />;
    case "dm":
      return (
        <span style={{ position: "relative", display: "inline-flex" }}>
          <Avatar id={channel.peer ?? channel.id} name={channel.name} size={20} />
          {presence && <span className="presence" />}
        </span>
      );
    default:
      return <IconLock />;
  }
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
