// Le champ « Modèle » des réglages de la Synthèse (#1670) : un nom qui se tape, et, une fois le
// service vérifié, la liste de ses modèles, réduite à ce qui répond à la saisie. Le nom tapé
// compte tel quel, même hors de la liste : rien n’y est choisi sans un geste. La liste passe
// par-dessus ce qui suit, sans le déplacer sous le pointeur.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { matchingModels } from "../lib/digest-setup";
import { plural } from "../lib/format";
import type { DigestModel } from "../lib/types";
import { IconChevron } from "./icons";

export function ModelField({
  id,
  value,
  placeholder,
  models,
  describedBy,
  onChange,
}: {
  id: string;
  value: string;
  placeholder?: string;
  /** Les modèles du service ; `null` : pas encore vérifié, le champ n’a pas de liste. */
  models: DigestModel[] | null;
  describedBy: string;
  onChange: (model: string) => void;
}) {
  const [opened, setOpened] = useState(false);
  /** Ce qui a été tapé depuis l’ouverture. Ouverte sans rien taper, la liste montre tout. */
  const [query, setQuery] = useState("");
  /** L’option désignée au clavier ; -1 : aucune, Entrée garde le nom tapé. */
  const [index, setIndex] = useState(-1);
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  // Sans liste, rien n’est ouvert : celle qui arrive ensuite attend un geste, elle ne s’ouvre pas sous le pointeur.
  if (opened && models === null) setOpened(false);
  const open = opened && models !== null;
  const shown = useMemo(() => (open ? matchingModels(models, query) : []), [open, models, query]);
  const listId = `${id}-list`;
  const optionId = (i: number) => `${id}-option-${i}`;

  const show = (from: "first" | "last" | "none") => {
    if (!models) return;
    const current = models.findIndex((model) => model.id === value);
    const start = { first: 0, last: models.length - 1, none: -1 }[from];
    setQuery("");
    setIndex(current >= 0 ? current : start);
    setOpened(true);
  };
  const choose = (model: string) => {
    onChange(model);
    setOpened(false);
  };

  // En capture, sur la fenêtre : Échap referme la liste, avant de fermer les réglages (`useGuardedClose`).
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setOpened(false);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open]);

  useLayoutEffect(() => {
    // Ouverte au bas d’une petite fenêtre, la liste tomberait hors de l’écran.
    const shown = index >= 0 ? '[aria-selected="true"]' : ".model-pop";
    if (open) box.current?.querySelector(shown)?.scrollIntoView?.({ block: "nearest" });
  }, [open, index]);

  const onKeyDown = (e: ReactKeyboardEvent) => {
    // Une saisie en cours de composition (accents, écritures d’Asie) garde ses touches.
    if (!models || e.nativeEvent.isComposing) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (open) setIndex((i) => Math.min(i + 1, shown.length - 1));
      else show("first");
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (open) setIndex((i) => Math.max(i - 1, -1));
      else show("last");
    } else if (e.key === "Enter" && open) {
      e.preventDefault();
      if (shown[index]) choose(shown[index].id);
      else setOpened(false);
    }
  };

  return (
    <div
      ref={box}
      className="model-field"
      onBlur={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget)) setOpened(false);
      }}
    >
      <input
        ref={input}
        id={id}
        className="field"
        type="text"
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        maxLength={200}
        placeholder={placeholder}
        value={value}
        aria-describedby={describedBy}
        // Sans liste, un champ ordinaire : un lecteur d’écran n’annonce pas de choix qui n’existe pas.
        {...(models && {
          role: "combobox",
          "aria-autocomplete": "list",
          "aria-expanded": open && shown.length > 0,
          "aria-controls": listId,
          "aria-activedescendant": shown[index] ? optionId(index) : undefined,
        })}
        onChange={(e) => {
          onChange(e.target.value);
          setQuery(e.target.value);
          setIndex(-1);
          setOpened(true);
        }}
        onClick={() => {
          if (!open) show("none");
        }}
        onKeyDown={onKeyDown}
      />
      {models && (
        <button
          type="button"
          className="icon-btn model-toggle"
          // Le clavier ouvre la liste par les flèches du champ : ce bouton n’est pas un arrêt de plus.
          tabIndex={-1}
          aria-label="Modèles du service"
          title="Modèles du service"
          aria-expanded={open && shown.length > 0}
          aria-controls={listId}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            input.current?.focus();
            if (open) setOpened(false);
            else show("none");
          }}
        >
          <IconChevron />
        </button>
      )}
      {open && (
        // Le champ garde le focus : un clic choisit sans le quitter.
        <div className="model-pop" onMouseDown={(e) => e.preventDefault()}>
          {shown.length === 0 ? (
            <p className="field-hint" style={{ margin: "6px 8px", overflowWrap: "anywhere" }}>
              Aucun modèle du service ne porte ce nom. Il sera demandé tel que vous l’avez saisi.
            </p>
          ) : (
            <div id={listId} role="listbox" aria-label="Modèles du service">
              {shown.map((model, i) => (
                <div
                  key={model.id}
                  id={optionId(i)}
                  role="option"
                  className="model-option"
                  aria-selected={i === index}
                  onClick={() => choose(model.id)}
                >
                  <span>{model.id}</span>
                  {model.tools === false && <span className="model-unfit">ne convient pas, d’après le service</span>}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
      <div className="sr-only" role="status">
        {open && query.trim() ? (shown.length ? plural(shown.length, "modèle trouvé", "modèles trouvés") : "Aucun modèle trouvé") : ""}
      </div>
    </div>
  );
}
