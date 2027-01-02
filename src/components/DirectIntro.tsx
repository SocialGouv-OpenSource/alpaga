// Ce qui s’affiche avant le premier message à une personne : bureau (Main.tsx) et téléphone
// (mobile/DirectScreen.tsx).

import { useStore } from "../lib/store";
import type { Person } from "../lib/types";
import { Avatar, isolated, sentence } from "./ui";

export function DirectIntro({ person }: { person: Person }) {
  const sending = useStore((s) => s.directSending);
  return (
    <div className="intro">
      <div style={{ marginBottom: 12 }}>
        <Avatar id={person.userId ?? person.name} name={person.name} size={56} avatar={person.avatar} />
      </div>
      <div className="intro-title">Conversation avec {isolated(person.name)}</div>
      <p>
        {sending
          ? "Création de la conversation…"
          : sentence`Votre premier message crée la conversation : elle sera chiffrée, et ${person.name} recevra une invitation.`}
      </p>
    </div>
  );
}
