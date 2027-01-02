// Personnes citées dans le message en cours et absentes du canal (#1824) : au-dessus de la zone de
// saisie, qu’elles n’en seront pas prévenues, avec « Inviter » pour qui en a le droit. L’avis se
// déduit du texte et des membres : il revient avec un brouillon, et part avec la mention ou dès que
// la personne est invitée. Rien n’est envoyé sans le clic.

import { useEffect, useMemo, useRef, useState } from "react";
import { parseCommand } from "../lib/commands";
import { mentionRanges, type MentionRef } from "../lib/mentions";
import { isExternalUser } from "../lib/permalinks";
import {
  announce,
  getState,
  invitePerson,
  isDirect,
  loadMentionable,
  mentionableFresh,
  notify,
  onOtherServer,
  useStore,
} from "../lib/store";
import { IconAlert } from "./icons";
import { isolated } from "./ui";

/** Attente avant de relire des membres que l’on n’a pas pu lire. */
const RETRY_AFTER = 5_000;

const NOT_HERE = "n’est pas dans ce canal et ne recevra pas de notification.";

/** Les personnes que le texte cite vraiment : « @Nom » effacé ou mis en code ne compte plus. */
export function citedPeople(text: string, refs: MentionRef[]): { userId: string; name: string }[] {
  // « /invite @… » et « /msg @… » n’écrivent rien dans ce canal.
  const parsed = parseCommand(text);
  if (parsed.kind === "command" && (parsed.command.name === "invite" || parsed.command.name === "msg")) return [];
  const written = new Set(mentionRanges(text, refs).map(([start, end]) => text.slice(start, end)));
  const people = new Map<string, string>();
  for (const { label, userId } of refs) if (userId && written.has(label)) people.set(userId, label.slice(1));
  return [...people].map(([userId, name]) => ({ userId, name }));
}

export function AbsentNotice({
  roomId,
  text,
  refs,
  onInvited,
}: {
  roomId: string;
  text: string;
  refs: MentionRef[];
  /** Le bouton disparaît alors qu’il a le focus : le rendre à la zone de saisie. */
  onInvited: () => void;
}) {
  const direct = useStore((s) => [...s.channels, ...s.replaced].some((c) => c.id === roomId && isDirect(c)));
  const info = useStore((s) => s.mentionable[roomId]);
  const fresh = useStore((s) => mentionableFresh(s, roomId));
  const membersVersion = useStore((s) => s.membersVersion);
  const other = useStore(onOtherServer);
  // Par personne : "busy", "done" ou le message d’erreur de Tchap.
  const [rows, setRows] = useState<Record<string, string>>({});
  const cited = useMemo(() => (direct || !refs.length ? [] : citedPeople(text, refs)), [direct, text, refs]);
  const some = cited.length > 0;

  // Un brouillon repris cite quelqu’un sans qu’un « @ » ait fait lire les membres. Une lecture
  // manquée se refait : sans elle, l’avis manquerait et rien ne le dirait.
  useEffect(() => {
    if (!some) return;
    let timer: number | undefined;
    let alive = true;
    const read = async () => {
      await loadMentionable(roomId);
      if (alive && !mentionableFresh(getState(), roomId)) timer = window.setTimeout(() => void read(), RETRY_AFTER);
    };
    void read();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [roomId, some, membersVersion]);

  // Des membres lus plus tôt peuvent ignorer une arrivée : rien ne se dit avant une première lecture
  // à jour. Ensuite l’avis reste pendant les relectures, sans clignoter ni se redire.
  const checked = useRef(false);
  if (fresh) checked.current = true;
  const ready = checked.current;

  const absent = useMemo(() => {
    if (!info || !ready) return [];
    const here = new Set(info.people.map((m) => m.userId));
    return cited.filter((p) => !here.has(p.userId) && rows[p.userId] !== "done");
  }, [info, ready, cited, rows]);

  // Dit une fois par personne, tant qu’elle reste citée.
  const told = useRef(new Set<string>());
  useEffect(() => {
    const untold = absent.filter((p) => !told.current.has(p.userId));
    told.current = new Set(absent.map((p) => p.userId));
    if (untold.length) announce(untold.map((p) => `${p.name} ${NOT_HERE}`).join(" "));
  }, [absent]);

  // Hors de l’état : un double clic tombe avant le rendu suivant, et inviterait deux fois.
  const inviting = useRef(new Set<string>());
  const invite = async (p: { userId: string; name: string }, external: boolean, button: HTMLElement) => {
    if (inviting.current.has(p.userId)) return;
    inviting.current.add(p.userId);
    setRows((r) => ({ ...r, [p.userId]: "busy" }));
    const failure = await invitePerson(roomId, { ...p, avatar: null, email: null, external });
    inviting.current.delete(p.userId);
    // Avant que le bouton parte. L’agent a pu aller ailleurs pendant l’envoi : ce qu’il tape y reste.
    const focused = document.activeElement === button;
    setRows((r) => ({ ...r, [p.userId]: failure ?? "done" }));
    if (failure) return;
    notify(`Invitation envoyée à ${p.name}.`);
    if (focused) onInvited();
  };

  return absent.map((p) => {
    const state = rows[p.userId];
    const external = !other && isExternalUser(p.userId);
    const closed = external && !info?.externalAllowed;
    return (
      <div key={p.userId} className="composer-context composer-absent">
        <IconAlert size={16} />
        <span className="grow">
          {isolated(p.name)} {NOT_HERE}
          {info?.canInvite && closed && " Ce canal est fermé aux externes."}
          {state && state !== "busy" && (
            <span className="row-error" role="alert">
              {state}
            </span>
          )}
        </span>
        {info?.canInvite && !closed && (
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            aria-label={`Inviter ${p.name} dans ce canal`}
            // Pas `disabled`, qui ferait perdre le focus au clavier pendant l’envoi.
            aria-disabled={state === "busy"}
            onMouseDown={(e) => e.preventDefault()}
            onClick={(e) => void invite(p, external, e.currentTarget)}
          >
            {state === "busy" ? "…" : "Inviter"}
          </button>
        )}
      </div>
    );
  });
}
