// Conversation directe pas encore créée, en pleine page (#2025) : le premier message la crée, puis
// `ChannelScreen` prend la place. Au bureau, `DirectDraftView` (Main.tsx).

import { useEffect, useRef } from "react";
import { Composer } from "../components/Composer";
import { DirectIntro } from "../components/DirectIntro";
import { BottomScroller } from "../components/Messages";
import { Avatar } from "../components/ui";
import { closeDirectDraft, directKey, sendFirstMessage } from "../lib/store";
import type { Person } from "../lib/types";
import { BackButton } from "./ChannelScreen";
import { SyncBanner } from "./Home";

export function DirectScreen({ person, covered }: { person: Person; covered: boolean }) {
  const key = directKey(person.userId ?? person.name);

  // Comme pour un canal, le focus va au titre de l’écran. À la fermeture, s’il s’était perdu, il
  // revient à la personne dans la recherche, ou au titre du canal dessous.
  const title = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    title.current?.focus({ preventScroll: true });
    return () => {
      const active = document.activeElement;
      if (active && active !== document.body) return;
      const row = `.m-page:not([inert]) [data-person-row="${CSS.escape(person.userId ?? "")}"]`;
      document.querySelector<HTMLElement>(`${row}, .m-channel h1`)?.focus({ preventScroll: true });
    };
  }, [person.userId]);

  return (
    <section className="m-layer m-channel" aria-label={`Nouvelle conversation avec ${person.name}`} inert={covered}>
      <header className="m-head">
        <BackButton onClick={closeDirectDraft} />
        <h1 ref={title} className="m-head-h" tabIndex={-1}>
          <span className="m-head-room">
            <Avatar id={person.userId ?? person.name} name={person.name} size={32} avatar={person.avatar} />
            <span className="m-head-text">
              <span className="m-head-title">
                <span className="ellipsis">{person.name}</span>
                {person.external && (
                  <span className="ext-tag" title="Externe">
                    EXT
                  </span>
                )}
              </span>
              <span className="m-head-sub ellipsis">Nouvelle conversation privée</span>
            </span>
          </span>
        </h1>
      </header>
      <SyncBanner />
      <BottomScroller resetKey={key} onNearTop={() => {}}>
        <DirectIntro person={person} />
      </BottomScroller>
      <Composer
        draftKey={key}
        focusKey={key}
        label={`Message à ${person.name}`}
        placeholder={`Écrire à ${person.name}`}
        onSend={(body) => void sendFirstMessage(body)}
      />
    </section>
  );
}
