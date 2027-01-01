// Rapports d’erreur (#1695) : l’information du premier lancement, et la fenêtre où l’agent voit
// ce qui part et le coupe. Rien ne s’affiche tant que la version n’a pas d’adresse de serveur.
// Le moteur relève, filtre et envoie (`rapports.rs`) ; l’état par défaut se décide là-bas, et
// les deux cas sont écrits ici : envoyé sauf refus, ou seulement après accord.

import { useEffect, useId, useState } from "react";
import { focusComposer } from "../lib/focus";
import { errorText } from "../lib/format";
import { openExternal } from "../lib/links";
import {
  announce,
  closeModal,
  errorReportsToTell,
  loadErrorReports,
  openModal,
  sendErrorReports,
  tellErrorReports,
  useStore,
} from "../lib/store";
import { IS_MOBILE } from "../mobile/platform";
import { DialogHead, Overlay } from "./Dialogs";
import { IconExternal, IconInfo } from "./icons";

const DETAIL = "https://github.com/SocialGouv-OpenSource/alpaga/blob/main/docs/donnees-personnelles.md";

/**
 * L’information, une fois, sans bloquer la lecture. Elle revient si l’état par défaut change
 * ensuite : ce qu’elle disait n’est plus vrai.
 */
export function ErrorReportsNotice() {
  const show = useStore(errorReportsToTell);
  const on = useStore((s) => !!s.errorReports?.on);
  const [error, setError] = useState<string | null>(null);
  // Le bouton cliqué disparaît avec le bandeau : le focus ne se perd pas.
  const leave = () => {
    if (!IS_MOBILE) focusComposer();
  };
  const refuse = () =>
    sendErrorReports(false).then(
      () => {
        announce("Aucun rapport d’erreur ne sera envoyé.");
        leave();
      },
      (e) => setError(errorText(e)),
    );
  // Zone d’annonce toujours en place : un lecteur d’écran lit ce qui s’y ajoute.
  return (
    <div className={IS_MOBILE ? "m-sync" : undefined} role="status">
      {show && (
        <div className={`${IS_MOBILE ? "m-banner m-banner-info" : "banner banner-info"} reports-notice`}>
          <IconInfo />
          <span className="grow">
            {on
              ? "Quand Alpaga rencontre une erreur, il envoie un rapport pour aider à la corriger, sans vos messages ni votre nom."
              : "Quand Alpaga rencontre une erreur, un rapport peut aider à la corriger, sans vos messages ni votre nom. Rien ne part sans votre accord."}
            {error && ` Votre choix n’a pas été enregistré\u00a0: ${error}`}
          </span>
          <button type="button" className="btn-link" onClick={() => openModal("error-reports")}>
            Voir et choisir
          </button>
          {on ? (
            <button
              type="button"
              className="btn-link"
              onClick={() => {
                tellErrorReports();
                leave();
              }}
            >
              J’ai compris
            </button>
          ) : (
            <button type="button" className="btn-link" onClick={() => void refuse()}>
              Non merci
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/** Ce qui part, ce qui ne part jamais, le dernier rapport tel quel, et la case qui coupe tout. */
export function ErrorReportsDialog() {
  const reports = useStore((s) => s.errorReports);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const id = useId();
  // Un rapport a pu partir depuis le lancement. L’avoir ouverte vaut information.
  useEffect(() => {
    void loadErrorReports().then(tellErrorReports);
  }, []);
  if (!reports?.available) return null;
  const choose = (send: boolean) => {
    // Pas `disabled` : la case perdrait le focus.
    if (busy) return;
    setBusy(true);
    setError(null);
    sendErrorReports(send)
      .then(
        () => announce(send ? "Rapports d’erreur activés." : "Rapports d’erreur coupés. Ceux qui attendaient sont effacés."),
        (e) => setError(errorText(e)),
      )
      .finally(() => setBusy(false));
  };
  return (
    <Overlay label="Rapports d’erreur" top={56}>
      <div className="dialog">
        <DialogHead title="Rapports d’erreur" sub={IS_MOBILE ? "Sur ce téléphone" : "Sur cet ordinateur"} />
        <div className="dialog-body reports">
          <label className={`choice${reports.on ? " on" : ""}`}>
            <input
              type="checkbox"
              checked={reports.on}
              aria-describedby={`${id}-desc`}
              onChange={(e) => choose(e.target.checked)}
            />
            <span>
              <span className="choice-title">Envoyer les rapports d’erreur</span>
              <span className="choice-desc" id={`${id}-desc`}>
                Quand Alpaga plante ou rencontre une erreur, un rapport part vers un serveur des ministères sociaux, pour
                aider à la corriger. Si vous coupez l’envoi, les rapports en attente sont effacés.
              </span>
            </span>
          </label>
          {error && (
            <p className="row-error" role="alert">
              Votre choix n’a pas été enregistré{"\u00a0"}: {error}
            </p>
          )}
          <section aria-labelledby={`${id}-part`}>
            <h3 id={`${id}-part`}>Ce qui part</h3>
            <ul>
              <li>le type de l’erreur et sa place dans le code d’Alpaga{"\u00a0"};</li>
              <li>la version d’Alpaga{"\u00a0"};</li>
              <li>votre système, sa version et le type de processeur{"\u00a0"};</li>
              <li>la date et l’heure, sans les minutes{"\u00a0"};</li>
              <li>un numéro tiré au hasard, différent pour chaque rapport.</li>
            </ul>
          </section>
          <section aria-labelledby={`${id}-jamais`}>
            <h3 id={`${id}-jamais`}>Ce qui ne part jamais</h3>
            <ul>
              <li>vos messages et vos fichiers{"\u00a0"};</li>
              <li>votre nom, votre adresse e-mail et votre identifiant Tchap, ni ceux des autres{"\u00a0"};</li>
              <li>le nom de vos canaux, de vos équipes et de votre appareil.</li>
            </ul>
            <p>
              Rien ne relie deux rapports d’un même appareil. Le serveur voit votre adresse IP, comme tout serveur, mais ne la
              garde pas.
            </p>
          </section>
          <details className="reports-last">
            <summary>Voir le dernier rapport envoyé</summary>
            {reports.last ? <pre>{reports.last}</pre> : <p>Aucun rapport envoyé depuis cet appareil.</p>}
          </details>
          <div className="dialog-foot">
            <button type="button" className="btn btn-secondary" onClick={() => openExternal(DETAIL)}>
              Lire le détail
              <IconExternal size={14} />
            </button>
            <button type="button" className="btn btn-primary" onClick={closeModal}>
              Terminé
            </button>
          </div>
        </div>
      </div>
    </Overlay>
  );
}
