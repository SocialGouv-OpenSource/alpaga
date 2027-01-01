// Écran de secours (#1186) : Alpaga s’est fermé plusieurs fois de suite à l’ouverture. Il s’ouvre alors
// sans charger les conversations et laisse choisir. Rien ici ne lit une donnée du compte.

import { useEffect, useRef, useState } from "react";
import { openExternal, SITE, TCHAP_WEB } from "../lib/links";
import { blockedLine } from "../lib/releaseNotes";
import { checkForUpdate, getState, loadUpdateMode, openAnyway, updateNow, useStore, type UpdateStatus } from "../lib/store";
import { IS_ANDROID, IS_MOBILE } from "../mobile/platform";
import { Card, ErrorBox } from "./Welcome";
import { IconExternal } from "./icons";

/** iPhone : les mises à jour passent par TestFlight, qu’un lien web n’ouvre pas à coup sûr. */
const IS_IPHONE = IS_MOBILE && !IS_ANDROID;

const UP_TO_DATE = "Vous avez déjà la dernière version d’Alpaga.";

/** Où en est la mise à jour, cherchée dès l’ouverture de l’écran, en une phrase. */
function progress(update: UpdateStatus): string | null {
  switch (update.kind) {
    case "checking":
      return "Recherche d’une mise à jour…";
    case "available":
      return `Alpaga ${update.version} est disponible.`;
    case "blocked":
      return blockedLine(update);
    case "installing":
      return `Installation d’Alpaga ${update.version}… Alpaga redémarrera de lui-même.`;
    case "current":
      return UP_TO_DATE;
    default:
      return null;
  }
}

export function RescueScreen() {
  const update = useStore((s) => s.update);
  const mode = useStore((s) => s.updateMode);
  const [opening, setOpening] = useState(false);
  const [refused, setRefused] = useState(false);
  const title = useRef<HTMLHeadingElement>(null);
  // Un lecteur d’écran lit d’abord ce qui s’est passé, avant les choix.
  useEffect(() => {
    title.current?.focus();
    // La mise à jour est cherchée tout de suite, et un échec se dit : c’est elle qui peut réparer.
    if (IS_MOBILE) return;
    void loadUpdateMode().then(() => {
      if (getState().updateMode === "auto") void checkForUpdate(true);
    });
  }, []);

  // Téléphone et paquet `.deb` : la nouvelle version se télécharge sur le site.
  const bySite = IS_MOBILE || mode === "manual";
  // Sans mise à jour automatique, rien n’est cherché : ne pas en conclure qu’Alpaga est à jour (#918).
  const line = !IS_MOBILE && mode === "auto" ? progress(update) : null;
  // Rien à installer : le bouton utile est « Ouvrir quand même ». L’ordre, lui, ne change pas.
  const openFirst = IS_IPHONE || line === UP_TO_DATE || (line !== null && update.kind === "blocked");
  const updating = update.kind === "checking" || update.kind === "installing";

  const open = async () => {
    setRefused(false);
    setOpening(true);
    try {
      await openAnyway();
    } catch {
      setOpening(false);
      setRefused(true);
    }
  };

  return (
    <Card peek={false}>
      <h1 ref={title} tabIndex={-1} className="rescue-title">
        Alpaga ne s’est pas ouvert normalement
      </h1>
      <p className="rescue-safe">Vos messages ne sont pas perdus&nbsp;: ils sont toujours dans Tchap.</p>
      <p>
        Alpaga s’est fermé plusieurs fois de suite à l’ouverture. Il attend votre choix avant de charger vos
        conversations.
      </p>
      <div className="welcome-form">
        {IS_IPHONE ? (
          <p className="rescue-note">Pour mettre Alpaga à jour, ouvrez l’application TestFlight.</p>
        ) : (
          <button
            type="button"
            className={openFirst ? "btn btn-secondary" : "btn btn-primary"}
            aria-disabled={updating || opening}
            onClick={() => {
              if (updating || opening) return;
              if (bySite) return openExternal(SITE);
              void updateNow();
            }}
          >
            Mettre à jour Alpaga
            {bySite && <IconExternal size={14} />}
          </button>
        )}
        {bySite && !IS_IPHONE && (
          <p className="welcome-hint">La dernière version se télécharge sur le site d’Alpaga.</p>
        )}
        {/* La région reste en place : un lecteur d’écran ne lit que ce qui s’y ajoute. */}
        <div role="status" className="rescue-status">
          {line && (
            <p className="welcome-hint">
              {line}
              {/* Le pourcentage se voit, sans être annoncé à chaque pas. */}
              {update.kind === "installing" && update.percent !== null && (
                <span aria-hidden="true">{` ${update.percent}\u00a0%`}</span>
              )}
            </p>
          )}
        </div>
        {!bySite && update.kind === "failed" && (
          <ErrorBox
            text={
              update.version === null
                ? "La recherche d’une mise à jour a échoué. Vérifiez votre connexion à internet, puis réessayez."
                : "La mise à jour n’a pas pu s’installer. Vérifiez votre connexion à internet, puis réessayez."
            }
          />
        )}
        <button
          type="button"
          className={openFirst ? "btn btn-primary" : "btn btn-secondary"}
          aria-disabled={opening || update.kind === "installing"}
          onClick={() => {
            if (!opening && update.kind !== "installing") void open();
          }}
        >
          {opening ? "Ouverture…" : "Ouvrir quand même"}
        </button>
        {refused && <ErrorBox text="Alpaga n’a pas pu s’ouvrir. Réessayez, ou utilisez Tchap web en attendant." />}
        <button type="button" className="btn btn-secondary" onClick={() => openExternal(TCHAP_WEB)}>
          Ouvrir Tchap web
          <IconExternal size={14} />
        </button>
        <p className="welcome-hint">
          Tchap web s’ouvre dans votre navigateur&nbsp;: vous y retrouvez vos conversations en attendant.
        </p>
      </div>
    </Card>
  );
}
