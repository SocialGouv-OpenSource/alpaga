// Prototype « Résumer les non-lus de ce canal » (hors tronc, à ne pas livrer) : le
// bandeau du canal, l'aperçu avant envoi et les réglages. Mode démo seulement, sur des
// conversations fictives ; la garde est dans le moteur (src-tauri/src/ia.rs).
//
// Le résumé s'affiche comme du texte brut : ni Markdown, ni lien, ni bouton tiré de son
// contenu. Un message piégé peut dicter sa réponse au modèle ; elle ne déclenche rien.

import { useEffect, useId, useState } from "react";
import { formatFullDate } from "../lib/format";
import {
  apercuIa,
  arreterResume,
  effacerCleIa,
  iaResumable,
  lancerResume,
  oublierResume,
  reglerIa,
  saisirCleIa,
  useIa,
  type IaApercu,
} from "../lib/ia";
import { closeModal, openModal, useStore } from "../lib/store";
import type { Channel } from "../lib/types";
import { DialogHead, Overlay } from "./Dialogs";
import { IconAlert, IconInfo, IconSparkle } from "./icons";
import { scrollBehavior } from "./Messages";
import { channelName, sentence } from "./ui";
import "./Ia.css";

const pluriel = (n: number, un: string, plusieurs: string) => `${n}\u00a0${n > 1 ? plusieurs : un}`;

const quand = (le: string) => formatFullDate(new Date(le).getTime());

/** Va au premier message résumé, celui que suit le repère « Nouveaux messages ». */
function voirLesMessages(premier: string | null) {
  const cible =
    (premier && document.querySelector<HTMLElement>(`main [data-id="${CSS.escape(premier)}"]`)) ||
    document.querySelector<HTMLElement>("main .new-line");
  cible?.scrollIntoView({ block: "center", behavior: scrollBehavior() });
  cible?.focus?.({ preventScroll: true });
}

/**
 * Sous l'en-tête du canal : « Résumer les non-lus » quand le canal a des non-lus, puis
 * le résumé, au fil de l'eau. `newFrom` : le premier message non lu de la visite.
 */
export function IaPanel({ c, newFrom }: { c: Channel; newFrom: string | null }) {
  const mode = useStore((s) => s.mode);
  const etat = useIa((m) => m.etat);
  const resume = useIa((m) => m.resumes[c.id]);
  // Le premier non-lu de la visite où l'on a résumé : le lien y mène encore après lecture.
  const [premier, setPremier] = useState<string | null>(newFrom);
  useEffect(() => {
    if (newFrom) setPremier(newFrom);
  }, [newFrom]);
  if (mode !== "demo" || !iaResumable(etat, c.id)) return null;

  if (!resume) {
    if (!newFrom) return null;
    return (
      <div className="ia-offer">
        <IconSparkle />
        <span className="grow">Ce canal a des messages non lus.</span>
        <button type="button" className="btn btn-secondary btn-sm" onClick={() => openModal("ia-preview", c.id)}>
          Résumer les non-lus
        </button>
      </div>
    );
  }

  const { apercu } = resume;
  const enCours = resume.etat === "flux";
  return (
    <section className="ia-summary" aria-label="Résumé des messages non lus">
      <div className="ia-summary-head">
        <IconSparkle />
        <h2>Résumé des non-lus</h2>
        <span className="ia-badge">Généré par IA</span>
        <span className="ia-meta grow">
          {apercu.fournisseur} · {apercu.modele} · {pluriel(apercu.messages, "message", "messages")}
        </span>
        {enCours ? (
          <button type="button" className="btn-link" onClick={() => arreterResume(c.id)}>
            Arrêter
          </button>
        ) : (
          <button type="button" className="btn-link" onClick={() => oublierResume(c.id)}>
            Fermer
          </button>
        )}
      </div>
      {/* Texte brut : React n'interprète rien, et les retours à la ligne sont gardés par le style. */}
      <div className="ia-text" aria-busy={enCours}>
        {resume.texte}
        {enCours && <span className="ia-caret" aria-hidden="true" />}
      </div>
      <p className="ia-status" role="status">
        {enCours
          ? resume.texte
            ? "Résumé en cours…"
            : `Envoi à ${apercu.fournisseur}…`
          : resume.etat === "fini"
            ? "Résumé terminé."
            : resume.etat === "arrete"
              ? "Résumé arrêté avant la fin."
              : ""}
      </p>
      {resume.etat === "erreur" && (
        <div className="row-error" role="alert">
          {resume.erreur ?? "Le résumé a échoué."}{" "}
          <button type="button" className="btn-link" onClick={() => openModal("ia-preview", c.id)}>
            Réessayer
          </button>
        </div>
      )}
      <p className="ia-foot">
        Un résumé peut se tromper ou oublier un point : vérifiez dans les messages.{" "}
        <button type="button" className="btn-link" onClick={() => voirLesMessages(premier)}>
          Voir les {pluriel(apercu.messages, "message résumé", "messages résumés")}
        </button>
      </p>
    </section>
  );
}

/** Avant tout envoi : ce qui va partir, et vers qui. L'agent confirme, ou non. */
export function IaPreviewDialog() {
  const channel = useStore((s) => s.channels.find((c) => c.id === s.modalRoom));
  const [apercu, setApercu] = useState<IaApercu | null>(null);
  const [error, setError] = useState<string | null>(null);
  const id = useId();
  const roomId = channel?.id;
  useEffect(() => {
    if (!roomId) return;
    let live = true;
    apercuIa(roomId).then(
      (a) => live && setApercu(a),
      (e) => live && setError(e instanceof Error ? e.message : String(e)),
    );
    return () => {
      live = false;
    };
  }, [roomId]);
  if (!channel) return null;

  const envoyer = () => {
    if (!apercu?.pret) return;
    closeModal();
    void lancerResume(channel.id, apercu);
  };
  return (
    <Overlay label="Résumer les non-lus" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm ia-preview">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>{sentence`Résumer les non-lus de ${channelName(channel)} ?`}</h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>
            Pour les résumer, Alpaga envoie ces messages à un modèle de langue, hors de cet appareil. Voici ce qui
            partira si vous confirmez.
          </p>
          {error && (
            <div className="row-error" role="alert">
              {error}
            </div>
          )}
          {!apercu && !error && <p className="field-hint">Préparation de l’aperçu…</p>}
          {apercu && (
            <>
              <dl className="ia-facts">
                <dt>Messages</dt>
                <dd>
                  {pluriel(apercu.messages, "message non lu", "messages non lus")}, de{" "}
                  {pluriel(apercu.auteurs, "personne", "personnes")}
                </dd>
                <dt>Période</dt>
                <dd>
                  du {quand(apercu.debut)} au {quand(apercu.fin)}
                </dd>
                <dt>Contenu</dt>
                <dd>
                  Le texte des messages, le prénom de leurs auteurs et l’heure. Aucun identifiant, aucune pièce jointe
                  {apercu.piecesEcartees > 0 &&
                    ` (${pluriel(apercu.piecesEcartees, "pièce jointe reste", "pièces jointes restent")} sur cet appareil)`}
                  .
                </dd>
                <dt>Destinataire</dt>
                <dd>
                  <strong>{apercu.fournisseur}</strong> ({apercu.hote})<br />
                  {apercu.hebergement}
                  <br />
                  Modèle : {apercu.modele}
                </dd>
              </dl>
              <details className="ia-exact">
                <summary>Voir le texte exact envoyé</summary>
                <pre tabIndex={0}>
                  {apercu.consigne}
                  {"\n\n———\n\n"}
                  {apercu.texte}
                </pre>
              </details>
              <div className="note">
                <IconInfo />
                <span>Essai : cette conversation est fictive. Aucun message réel n’est envoyé à un modèle.</span>
              </div>
              {!apercu.pret && (
                <div className="note warn">
                  <IconAlert />
                  <span>
                    Aucune clé d’API n’est enregistrée pour {apercu.fournisseur}.{" "}
                    <button type="button" className="btn-link" onClick={() => openModal("ia-settings")}>
                      Ouvrir les réglages
                    </button>
                  </span>
                </div>
              )}
            </>
          )}
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            Annuler
          </button>
          <button type="button" className="btn btn-primary" disabled={!apercu?.pret} onClick={envoyer}>
            Envoyer et résumer
          </button>
        </div>
      </div>
    </Overlay>
  );
}

/** Réglages du prototype : désactivé par défaut ; fournisseur, modèle et clé. */
export function IaSettingsDialog() {
  const etat = useIa((m) => m.etat);
  const [error, setError] = useState<string | null>(null);
  const [modele, setModele] = useState(etat?.modele ?? "");
  const [saisie, setSaisie] = useState(false);
  const id = useId();
  if (!etat?.essai) return null;
  const fournisseur = etat.fournisseurs.find((f) => f.id === etat.fournisseur) ?? etat.fournisseurs[0];

  const regler = async (active: boolean, choisi: string, nom: string) => setError(await reglerIa(active, choisi, nom));
  const changerFournisseur = (suivant: string) => {
    // Chaque fournisseur a ses modèles : on repart du premier.
    const premier = etat.fournisseurs.find((f) => f.id === suivant)?.modeles[0] ?? "";
    setModele(premier);
    void regler(etat.active, suivant, premier);
  };
  const validerModele = () => {
    if (modele.trim() && modele.trim() !== etat.modele) void regler(etat.active, etat.fournisseur, modele.trim());
  };
  const saisirCle = async () => {
    setSaisie(true);
    setError(await saisirCleIa(fournisseur.id));
    setSaisie(false);
  };

  return (
    <Overlay label="Résumé par IA" top={56}>
      <div className="dialog">
        <DialogHead title="Résumé par IA (essai)" sub="Prototype : conversations fictives du mode démo seulement" />
        <div className="dialog-body">
          <label className={`choice${etat.active ? " on" : ""}`}>
            <input
              type="checkbox"
              checked={etat.active}
              onChange={(e) => void regler(e.target.checked, etat.fournisseur, etat.modele)}
            />
            <span>
              <span className="choice-title">Proposer « Résumer les non-lus »</span>
              <span className="choice-desc">
                Désactivé par défaut. Rien n’est envoyé sans vous : chaque résumé commence par un aperçu de ce qui va
                partir, que vous confirmez.
              </span>
            </span>
          </label>
          <fieldset className="choice-group">
            <legend className="label">Fournisseur du modèle</legend>
            {etat.fournisseurs.map((f) => (
              <label key={f.id} className={`choice${f.id === fournisseur.id ? " on" : ""}`}>
                <input
                  type="radio"
                  name={`${id}-fournisseur`}
                  checked={f.id === fournisseur.id}
                  onChange={() => changerFournisseur(f.id)}
                />
                <span>
                  <span className="choice-title">
                    {f.nom} <span className="ia-host">{f.hote}</span>
                  </span>
                  <span className="choice-desc">{f.hebergement}</span>
                </span>
              </label>
            ))}
          </fieldset>
          <div>
            <label htmlFor={`${id}-modele`} className="label">
              Modèle
            </label>
            <input
              id={`${id}-modele`}
              className="field"
              list={`${id}-modeles`}
              value={modele}
              spellCheck={false}
              autoComplete="off"
              onChange={(e) => setModele(e.target.value)}
              onBlur={validerModele}
              onKeyDown={(e) => e.key === "Enter" && validerModele()}
            />
            <datalist id={`${id}-modeles`}>
              {fournisseur.modeles.map((m) => (
                <option key={m} value={m} />
              ))}
            </datalist>
            <p className="field-hint">Le nom exact du modèle chez {fournisseur.nom} : ces noms changent.</p>
          </div>
          {fournisseur.cle ? (
            <div className="ia-key">
              <div className="grow">
                <div className="choice-title">Clé d’API {fournisseur.nom}</div>
                <div className="choice-desc" role="status">
                  {fournisseur.cleEnregistree
                    ? "Une clé est enregistrée dans le trousseau de cet ordinateur."
                    : "Aucune clé enregistrée."}{" "}
                  Elle se saisit dans une fenêtre du système : Alpaga ne l’affiche jamais.
                </div>
              </div>
              <button type="button" className="btn btn-secondary btn-sm" disabled={saisie} onClick={() => void saisirCle()}>
                {saisie ? "Saisie en cours…" : fournisseur.cleEnregistree ? "Remplacer la clé…" : "Saisir la clé…"}
              </button>
              {fournisseur.cleEnregistree && (
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  disabled={saisie}
                  onClick={async () => setError(await effacerCleIa(fournisseur.id))}
                >
                  Effacer
                </button>
              )}
            </div>
          ) : (
            <p className="field-hint" style={{ margin: 0 }}>
              Pas de clé : lancez <kbd>node outils/faux-serveur-ia.mjs</kbd> dans un terminal. Il affiche ce qu’il
              reçoit et répond par les points attendus de la conversation, sans modèle.
            </p>
          )}
          {error && (
            <div className="row-error" role="alert">
              {error}
            </div>
          )}
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-primary" onClick={closeModal}>
            Fermer
          </button>
        </div>
      </div>
    </Overlay>
  );
}
