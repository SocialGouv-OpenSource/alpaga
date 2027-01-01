// Recherches de personnes (#1582) : les mêmes règles partout (« Inviter », « Nouveau message »,
// « Aller à… », l’onglet Rechercher du téléphone). D’abord les personnes que l’on connaît, d’après
// ce que l’app a déjà : celles avec qui on a une conversation privée, les plus récentes en tête,
// puis les membres des canaux de l’équipe ouverte. Ensuite le reste de l’annuaire, dans son ordre.

import { frenchList } from "./format";
import { filterPeople } from "./mentions";
import type { Channel, Person } from "./types";

/** Les titres des deux groupes, quand les deux existent. */
export const KNOWN_PEOPLE = "Personnes que vous connaissez";
export const DIRECTORY_PEOPLE = "Annuaire Tchap";

/** Une personne connue a toujours un compte. */
export type KnownPerson = Person & { userId: string };

const hasAccount = (p: Person): p is KnownPerson => p.userId !== null;

/** Les personnes des conversations privées, dans l’ordre reçu. */
export function directPeople(directs: Channel[], isExternal: (userId: string) => boolean): KnownPerson[] {
  return directs.flatMap((c) =>
    c.kind === "dm" && !c.invited && c.peer
      ? [{ userId: c.peer, name: c.name, avatar: c.avatar, email: null, external: isExternal(c.peer) }]
      : [],
  );
}

/** Un seul passage par personne : le premier compte. */
export function onlyOnce<T extends Person>(people: T[]): T[] {
  const seen = new Set<string>();
  return people.filter((p) => {
    const key = p.userId ?? `email:${p.email}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

export interface KnownSources {
  /** Conversations privées, les plus récentes en tête. */
  directs: KnownPerson[];
  /** Membres des canaux de l’équipe ouverte. */
  team: Person[];
  /** Faux pour une personne à ne pas proposer ici : ignorée, déjà listée, déjà dans le canal. */
  accepts: (p: KnownPerson) => boolean;
}

/**
 * Les personnes connues qui répondent à ce qui est tapé ; toutes si rien ne l’est. Les
 * conversations privées restent devant les membres de l’équipe, quel que soit le mot trouvé.
 */
export function knownPeople({ directs, team, accepts }: KnownSources, query: string): KnownPerson[] {
  const wanted = (people: Person[]) => filterPeople(people.filter(hasAccount).filter(accepts), query);
  return onlyOnce([...wanted(directs), ...wanted(team)]);
}

/**
 * La liste déjà affichée ne bouge pas : ce qui arrive ensuite pour la même recherche (les membres
 * de l’équipe, une conversation qui remonte) s’ajoute dessous.
 */
export function keepShown<T extends Person>(shown: T[], next: T[], limit: number): T[] {
  return onlyOnce([...shown, ...next]).slice(0, limit);
}

/**
 * De la réponse précédente de l’annuaire, les personnes qui répondent encore à ce qui est tapé :
 * elles restent affichées en attendant la nouvelle. Rien pour une adresse ou un identifiant, qui
 * donne une personne à chaque frappe.
 */
export function stillFound(shown: Person[], query: string): Person[] {
  if (query.includes("@")) return [];
  const matching = new Set<Person>(filterPeople(shown.filter(hasAccount), query));
  return shown.filter((p) => !p.email && matching.has(p));
}

/** Le reste de l’annuaire, dans son ordre : sans les personnes connues déjà affichées. */
export function restOfDirectory(directory: Person[], known: KnownPerson[]): Person[] {
  const shown = new Set(known.map((p) => p.userId));
  return onlyOnce(directory).filter((p) => !p.userId || !shown.has(p.userId));
}

/** Le prénom, pour un nom de canal : le premier mot du nom affiché, ou le début d’une adresse. */
function firstName(name: string): string {
  const word = name.trim().split(/\s+/)[0] ?? "";
  if (!word.includes("@")) return word;
  const start = word.replace(/^@/, "").split(/[@:._-]/)[0];
  return start.charAt(0).toLocaleUpperCase("fr") + start.slice(1);
}

/** Au-delà, les derniers ne sont plus que comptés. */
const NAMED = 4;

/**
 * Nom proposé pour un canal à plusieurs (#1777) : les prénoms de ses membres. Le nôtre y est
 * aussi, en dernier : tous lisent le même nom.
 */
export function namedAfter(people: string[], me: string): string {
  const names = [...people, me].map(firstName).filter((name) => name !== "");
  if (names.length <= NAMED) return frenchList(names);
  return frenchList([...names.slice(0, NAMED - 1), `${names.length - NAMED + 1} autres`]);
}
