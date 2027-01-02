import { Fragment, useEffect, useRef, useState, type ComponentProps, type ReactNode } from "react";
import { focusAfter } from "../lib/focus";
import { colorFor, formatFullDate, formatTime, initials, needsIsolation, trimEndOf } from "../lib/format";
import { avatarSrc, channelTitle, isDirect } from "../lib/store";
import type { Channel } from "../lib/types";
import { IconGlobe, IconHash, IconLock, IconUsers } from "./icons";
import cafe from "../mobile/mascotte/cafe.webp";
import casque from "../mobile/mascotte/casque.webp";
import lunettes from "../mobile/mascotte/lunettes.webp";
import ordinateur from "../mobile/mascotte/ordinateur.webp";
import perplexe from "../mobile/mascotte/perplexe.webp";

/** Poses de la mascotte pour les états vides, partagées avec le mobile (dessins du site, #221). */
const POSES = { cafe, casque, lunettes, ordinateur, perplexe };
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

const MENU_ITEMS = '[role="menuitem"], [role="menuitemradio"], [role="menuitemcheckbox"]';

/**
 * Menu déroulant : se ferme au clic à côté ou sur Échap. Ouvert au clavier, il
 * donne le focus à son premier choix ; ↑ ↓ Début Fin passent d’un choix à
 * l’autre ; Échap le ferme et rend le focus au bouton ; Tab le ferme et continue
 * après le bouton.
 */
export function useMenu() {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const root = ref.current;
    // Un choix `disabled` ne prend pas le focus : les flèches le sautent, sinon elles s'y
    // bloqueraient. Pour qu'un lecteur d'écran le trouve quand même, mieux vaut
    // `aria-disabled` (WAI-ARIA), comme « Monter » et « Descendre » d'une section (#172).
    const items = () => [...(root?.querySelectorAll<HTMLElement>(MENU_ITEMS) ?? [])].filter((el) => !el.matches(":disabled"));
    const button = () => root?.querySelector<HTMLElement>("[aria-expanded]") ?? null;
    const active = document.activeElement;
    if (active && active === button() && active.matches(":focus-visible")) items()[0]?.focus();
    /** Fermé par un clic ailleurs : le focus va là où l'on a cliqué. */
    let clickedAway = false;
    const close = (e: MouseEvent) => {
      if (root?.contains(e.target as Node)) return;
      clickedAway = true;
      setOpen(false);
    };
    const keys = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const inside = !!root?.contains(document.activeElement);
      if (e.key === "Escape") {
        // Échap ferme le menu, et seulement lui : pas la fenêtre ni le panneau (raccourci de App).
        e.preventDefault();
        setOpen(false);
        if (inside) button()?.focus();
        return;
      }
      const list = items();
      if (!inside || list.length === 0) return;
      if (e.key === "Tab") {
        e.preventDefault();
        setOpen(false);
        const b = button();
        if (!b || e.shiftKey) return b?.focus();
        focusAfter(b, root?.querySelector('[role="menu"]'));
        return;
      }
      const at = list.indexOf(document.activeElement as HTMLElement);
      const next =
        e.key === "ArrowDown"
          ? (at + 1) % list.length
          : e.key === "ArrowUp"
            ? (at <= 0 ? list.length : at) - 1
            : e.key === "Home"
              ? 0
              : e.key === "End"
                ? list.length - 1
                : -1;
      if (next < 0) return;
      e.preventDefault();
      list[next].focus();
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", keys, true);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", keys, true);
      // Un choix qui n'ouvre pas de fenêtre (« Copier le lien du canal ») disparaît avec le
      // menu : le focus tomberait sur la page (#386). Il revient au bouton du menu, une fois
      // la fenêtre ou le panneau éventuels ouverts, s'ils n'ont pas pris le focus.
      if (clickedAway) return;
      const b = button();
      requestAnimationFrame(() => {
        const lost = !document.activeElement || document.activeElement === document.body;
        if (lost && b?.isConnected) b.focus();
      });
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

interface MessageTimeProps extends Omit<ComponentProps<"time">, "dateTime" | "title"> {
  /** Date du message, en millisecondes. */
  ts: number;
}

/**
 * Heure d’un message. Au survol, une infobulle donne la date complète, jour de la semaine
 * compris (#506) : celle du système (`title`), comme pour l’adresse d’un lien. Le texte reste
 * l’heure seule, ou `children` : c’est lui que lit un lecteur d’écran, et le jour est déjà dit
 * par le séparateur de date de la conversation.
 */
export function MessageTime({ ts, children, ...rest }: MessageTimeProps) {
  return (
    <time {...rest} dateTime={new Date(ts).toISOString()} title={formatFullDate(ts)}>
      {children ?? formatTime(ts)}
    </time>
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

// ------------------------------------------------------------------ texte venu des autres (#333)
//
// Un nom écrit de droite à gauche, ou qui contient un caractère de contrôle du sens
// d’écriture, peut déplacer le texte d’Alpaga qui l’entoure sur la même ligne. Il va
// alors dans un `<bdi>`, qui l’isole. Un texte qui ne peut rien déplacer (lettres
// latines, chiffres, ponctuation) reste tel quel : la page ne change pas.

/** Texte venu des autres (nom, salon, objet, extrait) dans une ligne d’Alpaga, isolé s’il le faut. */
export function isolated(text: string): ReactNode {
  return needsIsolation(text) ? <bdi>{text}</bdi> : text;
}

/** Titre d’un canal dans une ligne d’Alpaga, « #nom » : son nom isolé s’il le faut, le dièse devant. */
export function channelName(c: Channel): ReactNode {
  if (!needsIsolation(c.name)) return channelTitle(c);
  return isDirect(c) ? <bdi>{c.name}</bdi> : <>#<bdi>{c.name}</bdi></>;
}

/**
 * Phrase d’Alpaga où s’insèrent des textes venus des autres, isolés s’il le faut :
 * sentence`Début de ${channelName(c)}`. Sans rien à isoler, elle reste une seule chaîne.
 */
export function sentence(parts: TemplateStringsArray, ...values: ReactNode[]): ReactNode {
  if (values.every((v) => typeof v === "string" && !needsIsolation(v)))
    return parts.reduce((out, part, i) => `${out}${values[i - 1] as string}${part}`);
  return parts.flatMap((part, i) => {
    if (i === 0) return [part];
    const value = values[i - 1];
    return [<Fragment key={i}>{typeof value === "string" ? isolated(value) : value}</Fragment>, part];
  });
}

export function accessLabel(c: Channel, external: boolean | null): string {
  const crypto = c.encrypted ? "chiffré" : "non chiffré";
  if (c.kind === "dm") return `Message direct · ${crypto}`;
  if (c.kind === "group") return `Groupe · ${crypto}`;
  const who = c.kind === "team" ? "Toute l’équipe" : c.kind === "forum" ? "Forum public" : "Sur invitation";
  return `${who}${external ? " · externes autorisés" : ""} · ${crypto}`;
}

/** Présentation d’un canal, sous son titre : son objet et son équipe y sont isolés s’il le faut (#333). */
export function channelIntro(c: Channel, teamName: string, external: boolean | null): ReactNode {
  if (c.kind === "dm" || c.kind === "group")
    return c.encrypted
      ? "Les messages de cette conversation sont chiffrés de bout en bout."
      : "Conversation privée.";
  const base =
    c.kind === "team"
      ? sentence`Les membres de ${teamName} trouvent ce canal dans « Parcourir les canaux » et le rejoignent en un clic.`
      : c.kind === "forum"
        ? c.ownServerOnly
          ? "Forum ouvert aux agents de votre serveur Tchap, et à eux seuls."
          : "Forum ouvert à tous les agents de Tchap."
        : "Seules les personnes invitées voient ce canal.";
  const topic = c.topic ? sentence`${trimEndOf(c.topic, /[.\s]/)}. ` : "";
  const more = external ? " Des externes y sont invités nommément." : "";
  if (typeof topic === "string" && typeof base === "string") return topic + base + more;
  return (
    <>
      {topic}
      {base}
      {more}
    </>
  );
}
