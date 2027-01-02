// Sélecteur d’emoji de la zone de saisie (#264), comme dans Mattermost : recherche par nom en
// français, catégories, emojis récents, aperçu du nom et du code. Au clavier, le focus reste
// dans la recherche : les flèches parcourent la grille, Entrée insère, Échap ferme.
// Chargé à la première ouverture seulement, comme sa liste d’emoji.

import { memo, startTransition, useCallback, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import {
  COMMON_EMOJI,
  emojiTone,
  GROUPS,
  loadEmoji,
  recentEmoji,
  rememberEmoji,
  searchEmoji,
  setEmojiTone,
  TONE_HANDS,
  TONES,
  toned,
  type Emoji,
} from "../lib/emoji";
import { plural } from "../lib/format";
import { IS_MOBILE } from "../mobile/platform";
import { IconSearch } from "./icons";
import { SAYS_CHOICE, useListField } from "./useListField";

/** Emoji par ligne : les flèches haut et bas passent d’une ligne à l’autre. */
const COLUMNS = 9;

/**
 * Sous Windows, temps pendant lequel la grille, déjà à l’écran, reste cachée aux lecteurs d’écran.
 * Dès la deuxième ouverture, le Narrateur restait en mode balayage : plus rien ne s’écrivait, ici
 * puis dans « Aller à… » (#1744). Seule différence trouvée avec la première : les milliers d’éléments
 * de la grille arrivaient en même temps que le focus du champ. Cause supposée, pas prouvée.
 */
const GRID_AFTER_MS = 1000;

/** L’étiquette du champ de recherche du sélecteur, pour le lecteur d’écran et l’infobulle (#1471). */
const RECHERCHE_EMOJI = "Rechercher un emoji";

interface Section {
  key: string;
  name: string;
  items: Emoji[];
}

interface Props {
  /** L’emoji choisi, à insérer ; `byKeyboard` : choisi par Entrée, et non au doigt ou à la souris. */
  onPick: (unicode: string, byKeyboard: boolean) => void;
  /** Fermeture sans choix ; `back` : par Échap, le focus revient à ce qui a ouvert le sélecteur. */
  onClose: (back: boolean) => void;
  /** Nom de la fenêtre pour le lecteur d’écran : « Réagir avec un emoji » pour une réaction (#299). */
  label?: string;
  /** Le sélecteur prend le focus à l’ouverture, sauf quand la fenêtre qui le contient s’en charge (feuille d’actions). */
  focusOnOpen?: boolean;
}

/** Nom d’un emoji, avec sa teinte de peau si elle est choisie. */
const toneName = (e: Emoji, tone: number) => (tone > 0 && e.skins ? `${e.label}, ${TONES[tone].toLowerCase()}` : e.label);

interface SectionProps {
  id: string;
  section: Section;
  /** Rang de son premier emoji dans toute la grille. */
  start: number;
  /** Rang de l’emoji actif s’il est dans cette catégorie, sinon -1. */
  active: number;
  tone: number;
  onHover: (index: number) => void;
  onPick: (e: Emoji) => void;
}

/** Une catégorie, redessinée seulement quand l’emoji actif y entre, y bouge ou en sort (#1106). */
const EmojiSection = memo(function EmojiSection({ id, section, start, active, tone, onHover, onPick }: SectionProps) {
  return (
    <div className="emoji-section" role="group" aria-labelledby={`${id}-${section.key}`} data-section={section.key}>
      <div id={`${id}-${section.key}`} className="emoji-section-name">
        {section.name}
      </div>
      <div className="emoji-cells">
        {section.items.map((e, j) => (
          <div
            key={e.unicode}
            id={`${id}-e${start + j}`}
            role="option"
            aria-selected={start + j === active}
            aria-label={toneName(e, tone)}
            data-index={start + j}
            className="emoji-cell"
            onMouseEnter={() => onHover(start + j)}
            onMouseDown={(ev) => ev.preventDefault()}
            onClick={() => onPick(e)}
          >
            {toned(e, tone)}
          </div>
        ))}
      </div>
    </div>
  );
});

const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

export function EmojiPicker({ onPick, onClose, label = "Emoji", focusOnOpen = true }: Props) {
  const id = useId();
  const [all, setAll] = useState<Emoji[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  /** Une lettre ou une flèche a été frappée. */
  const [told, setTold] = useState(false);
  // Catégories posées (#1106) : la première tout de suite, puis une par image. Les 1 914 emojis
  // d’un coup figeaient l’app plusieurs secondes sur une machine lente.
  const [shown, setShown] = useState(1);
  const [recents] = useState(recentEmoji);
  // Couleur de peau (#792) : retenue sur l’appareil, choisie dans une rangée de six mains.
  const [tone, setTone] = useState(emojiTone);
  const [tonesOpen, setTonesOpen] = useState(false);
  const toneToggle = useRef<HTMLButtonElement>(null);
  const tonesRow = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const grid = useRef<HTMLDivElement>(null);
  /** L’emoji actif a changé au clavier : il vient à l’écran (pas au survol). */
  const byKeys = useRef(false);
  const close = useRef(onClose);
  close.current = onClose;
  /** La grille est donnée aux lecteurs d’écran : voir `GRID_AFTER_MS`. */
  const [exposed, setExposed] = useState(!SAYS_CHOICE);

  useEffect(() => {
    let live = true;
    loadEmoji().then(
      (list) => live && setAll(list),
      () => live && setFailed(true),
    );
    return () => {
      live = false;
    };
  }, []);

  // Le focus entre dans le sélecteur. Au bureau, dans sa recherche ; au téléphone, sur son
  // cadre : VoiceOver et TalkBack l’annoncent, et le clavier, qui cacherait la grille, reste
  // fermé (#320).
  useEffect(() => {
    if (!focusOnOpen) return;
    if (IS_MOBILE) root.current?.focus({ preventScroll: true });
    else search.current?.focus();
  }, []);

  // Après l’effet du focus : la seconde se compte à partir de lui.
  useEffect(() => {
    if (exposed) return;
    const timer = window.setTimeout(() => setExposed(true), GRID_AFTER_MS);
    return () => window.clearTimeout(timer);
  }, [exposed]);

  // Un appui ailleurs ferme le sélecteur ; son bouton, dans la zone de saisie, le referme lui-même.
  useEffect(() => {
    const outside = (e: PointerEvent) => {
      const target = e.target instanceof Element ? e.target : null;
      if (target && (root.current?.contains(target) || target.closest(".emoji-toggle"))) return;
      close.current(false);
    };
    document.addEventListener("pointerdown", outside, true);
    return () => document.removeEventListener("pointerdown", outside, true);
  }, []);

  const sections = useMemo<Section[]>(() => {
    if (!all) return [];
    if (query.trim()) return [{ key: "found", name: "Résultats", items: searchEmoji(all, query, undefined, [...recents, ...COMMON_EMOJI]) }];
    const byUnicode = new Map(all.map((e) => [e.unicode, e]));
    const recent = recents.flatMap((u) => byUnicode.get(u) ?? []);
    return [
      ...(recent.length ? [{ key: "recents", name: "Récents", items: recent }] : []),
      ...GROUPS.map((g) => ({ key: `g${g.id}`, name: g.name, items: all.filter((e) => e.group === g.id) })),
    ];
  }, [all, query, recents]);

  // Lignes de la grille : chaque catégorie en commence une.
  const { flat, rows, rowOf } = useMemo(() => {
    const flat: Emoji[] = [];
    const rows: number[][] = [];
    const rowOf: number[] = [];
    for (const s of sections)
      s.items.forEach((e, i) => {
        if (i % COLUMNS === 0) rows.push([]);
        rowOf.push(rows.length - 1);
        rows[rows.length - 1].push(flat.length);
        flat.push(e);
      });
    return { flat, rows, rowOf };
  }, [sections]);

  useEffect(() => setActive(0), [query]);
  const index = Math.min(active, flat.length - 1);
  const current = index >= 0 ? flat[index] : undefined;
  const optionId = (i: number) => `${id}-e${i}`;

  useEffect(() => {
    if (!byKeys.current) return;
    document.getElementById(optionId(index))?.scrollIntoView({ block: "nearest" });
  }, [index]);

  // Une image affichée, puis la catégorie suivante. Une frappe passe avant.
  const complete = shown >= sections.length;
  useEffect(() => {
    if (!all || complete) return;
    let timer = 0;
    const frame = requestAnimationFrame(() => {
      timer = window.setTimeout(() => startTransition(() => setShown((n) => n + 1)));
    });
    return () => {
      cancelAnimationFrame(frame);
      window.clearTimeout(timer);
    };
  }, [all, complete, shown]);

  // Dit une fois toute la grille posée : un lecteur d’écran qui annonce un rang et un nombre
  // compte alors tous les emojis. Par une annonce (Windows), seulement après une touche.
  const listField = useListField({
    list: `${id}-grid`,
    chosen: current && complete && (told || !SAYS_CHOICE) ? optionId(index) : undefined,
    index,
    count: flat.length,
  });

  const pick = (e: Emoji, byKeyboard: boolean) => {
    rememberEmoji(e.unicode);
    onPick(toned(e, tone), byKeyboard);
  };

  // La rangée s’ouvre : le focus va sur la teinte en cours.
  useEffect(() => {
    if (tonesOpen) tonesRow.current?.querySelector<HTMLElement>('[aria-pressed="true"]')?.focus();
  }, [tonesOpen]);

  const chooseTone = (next: number) => {
    setTone(next);
    setEmojiTone(next);
    setTonesOpen(false);
    toneToggle.current?.focus();
  };

  /** Échap dans la rangée des teintes : elle se referme, le sélecteur reste ouvert. */
  const onTonesKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    setTonesOpen(false);
    toneToggle.current?.focus();
  };

  // Les mêmes fonctions d’un rendu à l’autre : une catégorie inchangée n’est pas redessinée.
  const latestPick = useRef(pick);
  latestPick.current = pick;
  const onCellPick = useCallback((e: Emoji) => latestPick.current(e, false), []);
  const onCellHover = useCallback((i: number) => {
    byKeys.current = false;
    setActive(i);
  }, []);

  /** Échap, où que soit le focus dans le sélecteur, au téléphone aussi (#320). */
  const onEscape = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Escape" || e.nativeEvent.isComposing) return;
    // Ferme le sélecteur seulement : ni la modification en cours, ni le fil, ni la feuille.
    e.preventDefault();
    e.stopPropagation();
    onClose(true);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" && !e.nativeEvent.isComposing) {
      e.preventDefault();
      if (current) pick(current, true);
      return;
    }
    if (!current) return;
    const row = rowOf[index];
    const col = rows[row].indexOf(index);
    const near = (r: number) => rows[r][Math.min(col, rows[r].length - 1)];
    let next: number;
    if (e.key === "ArrowRight") next = Math.min(index + 1, flat.length - 1);
    else if (e.key === "ArrowLeft") next = Math.max(index - 1, 0);
    else if (e.key === "ArrowDown") next = row + 1 < rows.length ? near(row + 1) : index;
    else if (e.key === "ArrowUp") next = row > 0 ? near(row - 1) : index;
    else return;
    e.preventDefault();
    byKeys.current = true;
    setTold(true);
    // La grille se remplit encore : l’emoji visé est peut-être dans une catégorie à venir.
    setShown(Infinity);
    setActive(next);
  };

  /** Catégorie touchée pendant « Chargement… » : on y va dès que la liste arrive (#219). */
  const pending = useRef<string | null>(null);

  /** Catégorie choisie : la recherche s’efface, la grille va à son début. */
  const jump = (key: string) => {
    setQuery("");
    setShown(Infinity);
    byKeys.current = false;
    requestAnimationFrame(() => {
      const section = grid.current?.querySelector<HTMLElement>(`[data-section="${key}"]`);
      if (!grid.current || !section) {
        pending.current = key;
        return;
      }
      pending.current = null;
      grid.current.scrollTop = section.offsetTop;
      const first = Number(section.querySelector("[role=option]")?.getAttribute("data-index"));
      if (!Number.isNaN(first)) setActive(first);
      if (!IS_MOBILE) search.current?.focus();
    });
  };
  // La liste est là, et la catégorie touchée pendant le chargement est posée : on y va.
  useEffect(() => {
    if (all && pending.current) jump(pending.current);
    // `jump` change à chaque rendu ; seule l'arrivée de la liste et des catégories compte ici.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [all, shown]);

  // Les catégories restent en place pendant la recherche : en choisir une l’efface.
  const nav = [
    ...(recents.length ? [{ key: "recents", name: "Récents", icon: "🕘" }] : []),
    ...GROUPS.map((g) => ({ key: `g${g.id}`, name: g.name, icon: g.icon })),
  ];
  let at = 0;
  return (
    <div ref={root} className="emoji-picker" role="dialog" aria-label={label} tabIndex={-1} onKeyDown={onEscape}>
      <div className="emoji-search">
        <IconSearch size={16} />
        <input
          ref={search}
          type="text"
          aria-label={RECHERCHE_EMOJI}
          // Le nom vient de l’attribut seul : le texte indicatif s’efface à la saisie, le
          // title reprend l’étiquette, au survol (RGAA 11.1.3, #1471).
          title={RECHERCHE_EMOJI}
          placeholder="Rechercher un emoji"
          {...listField}
          autoComplete="off"
          spellCheck={false}
          value={query}
          onChange={(e) => {
            setTold(true);
            setQuery(e.target.value);
          }}
          onKeyDown={onKeyDown}
        />
        <button
          ref={toneToggle}
          type="button"
          className="emoji-tone-toggle"
          aria-label={`Couleur de peau\u00a0: ${TONES[tone].toLowerCase()}`}
          title="Couleur de peau"
          aria-expanded={tonesOpen}
          aria-controls={`${id}-tones`}
          onClick={() => setTonesOpen((open) => !open)}
        >
          <span aria-hidden="true">{TONE_HANDS[tone]}</span>
        </button>
      </div>
      {tonesOpen && (
        <div ref={tonesRow} id={`${id}-tones`} className="emoji-tones" role="group" aria-label="Couleur de peau" onKeyDown={onTonesKey}>
          {TONES.map((name, i) => (
            <button
              key={name}
              type="button"
              className="emoji-tone"
              aria-label={name}
              title={name}
              aria-pressed={i === tone}
              onClick={() => chooseTone(i)}
            >
              <span aria-hidden="true">{TONE_HANDS[i]}</span>
            </button>
          ))}
        </div>
      )}
      <div className="emoji-groups">
        {nav.map((g) => (
          <button
            key={g.key}
            type="button"
            className="emoji-group"
            aria-label={g.name}
            title={g.name}
            onClick={() => jump(g.key)}
          >
            <span aria-hidden="true">{g.icon}</span>
          </button>
        ))}
      </div>
      {!all || !flat.length ? (
        <p className="emoji-empty">
          {failed
            ? "Liste des emojis indisponible pour le moment."
            : !all
              ? "Chargement…"
              : `Aucun emoji pour « ${query.trim()} ».`}
        </p>
      ) : (
        <div ref={grid} id={`${id}-grid`} className="emoji-grid" role="listbox" aria-label="Emoji" aria-hidden={!exposed || undefined}>
          {sections.slice(0, shown).map((s) => {
            const start = at;
            at += s.items.length;
            return (
              <EmojiSection
                key={s.key}
                id={id}
                section={s}
                start={start}
                active={index >= start && index < at ? index : -1}
                tone={tone}
                onHover={onCellHover}
                onPick={onCellPick}
              />
            );
          })}
        </div>
      )}
      <div className="emoji-preview" aria-hidden="true">
        {current && (
          <>
            <span className="emoji-preview-glyph">{toned(current, tone)}</span>
            <span className="emoji-preview-text">
              <span className="emoji-preview-name">{capitalize(toneName(current, tone))}</span>
              {current.codes[0] && <span className="emoji-preview-code">:{current.codes[0]}:</span>}
            </span>
          </>
        )}
      </div>
      <div className="sr-only" role="status">
        {/* Le nombre est déjà dans l’annonce de l’emoji choisi : deux phrases se couperaient. */}
        {all && query.trim() && !(SAYS_CHOICE && flat.length) ? plural(flat.length, "emoji trouvé", "emojis trouvés") : ""}
      </div>
    </div>
  );
}
