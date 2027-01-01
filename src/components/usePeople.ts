// Recherche de personnes (#1582), commune aux fenêtres du bureau et au téléphone : les personnes
// connues tout de suite, puis l’annuaire dessous. Les règles sont dans `lib/people.ts`.

import { useEffect, useMemo, useRef, useState } from "react";
import { errorText, plural } from "../lib/format";
import { directPeople, keepShown, knownPeople, restOfDirectory, stillFound, type KnownPerson } from "../lib/people";
import { isExternalUser } from "../lib/permalinks";
import { announce, byRecency, loadKnownPeople, onOtherServer, searchPeople, useStore } from "../lib/store";
import type { Person } from "../lib/types";

/** En dessous, l’annuaire ne cherche pas. */
const MIN_LENGTH = 2;
const NOBODY: Person[] = [];
const anyone = () => true;

/** Recherche dans l’annuaire Tchap, 350 ms après la dernière frappe, dès 2 caractères. */
function useDirectory(term: string) {
  const active = term.length >= MIN_LENGTH;
  // La réponse garde son texte : celle d’une recherche d’avant ne passe pas pour celle-ci.
  const [answer, setAnswer] = useState<{ term: string; results: Person[] | null; error: string | null } | null>(null);

  useEffect(() => {
    setAnswer(null);
    if (!active) return;
    let alive = true;
    const timer = window.setTimeout(() => {
      searchPeople(term).then(
        (results) => alive && setAnswer({ term, results, error: null }),
        (e) => alive && setAnswer({ term, results: null, error: errorText(e) }),
      );
    }, 350);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [term, active]);

  const current = active && answer?.term === term ? answer : null;
  return { results: current?.results ?? null, error: current?.error ?? null, searching: active && !current };
}

interface Options {
  /** Personnes connues affichées, au plus. */
  limit?: number;
  /** Personnes de l’annuaire affichées, au plus. */
  directoryLimit?: number;
  /** Faux pour une personne à ne montrer dans aucun des deux groupes (déjà listée ailleurs). */
  accepts?: (p: Person) => boolean;
  /** Sans rien taper : les personnes connues à proposer. Par défaut, aucune. */
  suggest?: (p: Person) => boolean;
}

export function usePeople(query: string, { limit = 20, directoryLimit = 20, accepts = anyone, suggest }: Options = {}) {
  const typed = query.trim();
  const typing = typed.length >= MIN_LENGTH;
  const term = typing ? typed : "";
  const channels = useStore((s) => s.channels);
  const team = useStore((s) => s.knownTeams[s.teamId]?.people ?? NOBODY);
  const teamId = useStore((s) => s.teamId);
  const ignoredUsers = useStore((s) => s.ignoredUsers);
  const ignoredKnown = useStore((s) => s.ignoredKnown);
  const other = useStore(onOtherServer);
  const directory = useDirectory(term);

  useEffect(() => void loadKnownPeople(), [teamId]);

  // Conversations privées, les plus récentes en tête, sans les personnes ignorées.
  const directs = useMemo(() => {
    if (!ignoredKnown) return [];
    const ignored = new Set(ignoredUsers);
    const recent = channels.filter((c) => c.kind === "dm").sort(byRecency);
    return directPeople(recent, (id) => !other && isExternalUser(id)).filter((p) => !ignored.has(p.userId));
  }, [channels, ignoredUsers, ignoredKnown, other]);

  const wanted = typing ? accepts : suggest;
  const found = useMemo(() => {
    if (!ignoredKnown || !wanted) return [];
    const ignored = new Set(ignoredUsers);
    return knownPeople({ directs, team, accepts: (p) => !ignored.has(p.userId) && wanted(p) }, term);
  }, [directs, team, ignoredUsers, ignoredKnown, term, wanted]);

  // Ce qui est affiché pour ce texte y reste, à sa place : les membres de l’équipe, lus un peu
  // après, s’ajoutent dessous. Une fois l’annuaire affiché, plus rien ne s’intercale.
  // La réponse précédente de l’annuaire reste pour les noms qui correspondent encore : l’effacer à
  // chaque lettre ferait remonter puis redescendre ce qui est dessous.
  const shown = useRef<{ term: string; people: KnownPerson[]; rest: Person[]; closed: boolean }>({
    term: "",
    people: [],
    rest: [],
    closed: false,
  });
  const last =
    shown.current.term === term
      ? shown.current
      : { term, people: [], rest: typing ? stillFound(shown.current.rest, term) : [], closed: false };
  const kept = wanted ? last.people.filter(wanted) : [];
  const known = last.closed ? kept : keepShown(kept, found, limit);
  const answered = directory.error ? [] : [...last.rest, ...(directory.results ?? [])];
  const rest = restOfDirectory(answered, known).filter(accepts).slice(0, directoryLimit);
  shown.current = { term, people: known, rest, closed: last.closed || rest.length > 0 };

  // Le nombre de résultats, dit une fois par recherche : quand l’annuaire a répondu.
  const count = known.length + rest.length;
  const some = count > 0;
  useEffect(() => {
    if (typing && !directory.searching && some) announce(plural(count, "personne trouvée", "personnes trouvées"));
    // Une personne de plus ensuite ne se redit pas.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [term, directory.searching, some]);

  return {
    /** Personnes connues, à montrer sans attendre l’annuaire. */
    known,
    /** Le reste de l’annuaire, à montrer dessous. */
    directory: rest,
    /** Tout le monde des conversations privées, les plus récentes en tête. */
    directs,
    /** Au moins deux caractères : la recherche est lancée. */
    typing,
    searching: directory.searching,
    error: directory.error,
    /** L’annuaire a répondu, et personne ne correspond, connu ou non. */
    nobody: typing && !directory.searching && !directory.error && !some,
  };
}
