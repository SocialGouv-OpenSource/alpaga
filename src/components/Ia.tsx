// Prototype « Résumer les non-lus de ce canal » (hors tronc, à ne pas livrer) : le
// bandeau du canal, l'aperçu avant envoi, les réglages et le journal des envois. Mode
// démo seulement, sur des conversations fictives ; la garde est dans le moteur
// (src-tauri/src/ia.rs).
//
// Le résumé s'affiche comme du texte brut : ni Markdown, ni lien, ni bouton tiré de son
// contenu. Un message piégé peut dicter sa réponse au modèle ; elle ne déclenche rien.
//
// Accessibilité (RGAA) : le résumé est une région titrée, où le focus arrive quand il
// commence ; son avancée se dit dans une zone d'état, pas mot à mot ; les zones qui
// défilent se parcourent au clavier ; chaque bouton dit sur quoi il agit.

import { useCallback, useEffect, useId, useRef, useState } from "react";
import { focusComposer } from "../lib/focus";
import { formatFullDate } from "../lib/format";
import {
  apercuIa,
  arreterEvaluationIa,
  arreterResume,
  autoriserSalonIa,
  effacerCleIa,
  effacerJournalIa,
  iaExclusion,
  iaResumable,
  journalIa,
  lancerEvaluationIa,
  lancerResume,
  montrerGrilleIa,
  oublierResume,
  prevoirEvaluationIa,
  reglerIa,
  saisirCleIa,
  useIa,
  type IaApercu,
  type IaLigne,
  type IaRefus,
  type IaResume,
} from "../lib/ia";
import { closeModal, openModal, useStore } from "../lib/store";
import type { Channel } from "../lib/types";
import { DialogHead, Overlay } from "./Dialogs";
import { IconAlert, IconInfo, IconLock, IconSparkle } from "./icons";
import { scrollBehavior } from "./Messages";
import { channelName, sentence } from "./ui";
import "./Ia.css";

const pluriel = (n: number, un: string, plusieurs: string) => `${n} ${n > 1 ? plusieurs : un}`;

const quand = (le: string) => formatFullDate(new Date(le).getTime());

/** Va au premier message résumé, celui que suit le repère « Nouveaux messages ». */
function voirLesMessages(premier: string | null) {
  const cible =
    (premier && document.querySelector<HTMLElement>(`main [data-id="${CSS.escape(premier)}"]`)) ||
    document.querySelector<HTMLElement>("main .new-line");
  cible?.scrollIntoView({ block: "center", behavior: scrollBehavior() });
  // Le focus suit : au clavier ou au lecteur d'écran, la lecture reprend aux messages.
  const scroller = cible?.closest<HTMLElement>(".scroller");
  (cible?.matches("[tabindex]") ? cible : scroller)?.focus?.({ preventScroll: true });
}

/** Où en est le résumé, en une phrase : dit dans une zone d'état, pas mot à mot. */
function avancee(resume: IaResume): string {
  const { apercu } = resume;
  switch (resume.etat) {
    case "fini":
      return "Résumé terminé.";
    case "arrete":
      return "Résumé arrêté avant la fin.";
    case "erreur":
      return "";
    case "flux":
      if (resume.texte) return "Résumé en cours…";
      if (resume.partie) return `Partie ${resume.partie.faite} sur ${resume.partie.total} lue par ${apercu.fournisseur}…`;
      return `Envoi à ${apercu.fournisseur}…`;
  }
}

/**
 * Sous l'en-tête du canal : « Résumer les non-lus » quand le canal a des non-lus, puis
 * le résumé, au fil de l'eau. `newFrom` : le premier message non lu de la visite.
 */
export function IaPanel({ c, newFrom }: { c: Channel; newFrom: string | null }) {
  const mode = useStore((s) => s.mode);
  const etat = useIa((m) => m.etat);
  const resume = useIa((m) => m.resumes[c.id]);
  const titre = useRef<HTMLHeadingElement>(null);
  const id = useId();
  // Le premier non-lu de la visite où l'on a résumé : le lien y mène encore après lecture.
  const [premier, setPremier] = useState<string | null>(newFrom);
  useEffect(() => {
    if (newFrom) setPremier(newFrom);
  }, [newFrom]);
  // Un résumé commence : le focus va à son titre, d'où la lecture se poursuit.
  const demande = resume?.demande;
  useEffect(() => {
    if (demande !== undefined) titre.current?.focus({ preventScroll: true });
  }, [demande]);
  if (mode !== "demo" || !iaResumable(etat, c.id)) return null;

  if (!resume) {
    if (!newFrom) return null;
    const exclusion = iaExclusion(c);
    if (exclusion) {
      return (
        <p className="ia-offer ia-offer-off">
          <IconSparkle />
          <span className="grow">Pas de résumé par IA ici. {exclusion}</span>
        </p>
      );
    }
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
  const fermer = () => {
    oublierResume(c.id);
    focusComposer();
  };
  return (
    <section className="ia-summary" aria-labelledby={`${id}-titre`}>
      <div className="ia-summary-head">
        <IconSparkle />
        <h2 id={`${id}-titre`} ref={titre} tabIndex={-1}>
          Résumé des non-lus <span className="ia-badge">Généré par IA</span>
        </h2>
        <span className="ia-meta grow">
          {apercu.fournisseur} · {apercu.modele} · {pluriel(apercu.messages, "message", "messages")}
        </span>
        {enCours ? (
          <button type="button" className="btn-link" aria-label="Arrêter le résumé" onClick={() => arreterResume(c.id)}>
            Arrêter
          </button>
        ) : (
          <button type="button" className="btn-link" aria-label="Fermer le résumé" onClick={fermer}>
            Fermer
          </button>
        )}
      </div>
      {/* Texte brut : React n'interprète rien, et les retours à la ligne sont gardés par le
          style. La zone défile : elle se parcourt au clavier. */}
      <div
        className="ia-text"
        role="group"
        aria-label="Texte du résumé, généré par IA"
        aria-busy={enCours}
        tabIndex={0}
      >
        {resume.texte}
        {enCours && <span className="ia-caret" aria-hidden="true" />}
      </div>
      <p className="ia-status" role="status">
        {avancee(resume)}
      </p>
      {resume.etat === "erreur" && (
        <div className="row-error" role="alert">
          {resume.erreur ?? "Le résumé a échoué."}{" "}
          <button type="button" className="btn-link" onClick={() => openModal("ia-preview", c.id)}>
            Réessayer le résumé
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

/** Ce que le nettoyage a remplacé, en une phrase ; rien s'il n'a rien trouvé. */
function retraitsDits({ retraits }: IaApercu): string | null {
  const dits = [
    retraits.identifiants && pluriel(retraits.identifiants, "identifiant", "identifiants"),
    retraits.adresses && pluriel(retraits.adresses, "adresse e-mail", "adresses e-mail"),
    retraits.telephones && pluriel(retraits.telephones, "numéro de téléphone", "numéros de téléphone"),
    retraits.noms && pluriel(retraits.noms, "nom complet ramené au prénom", "noms complets ramenés au prénom"),
  ].filter(Boolean);
  return dits.length ? `Retiré du texte : ${dits.join(", ")}.` : null;
}

/** Avant tout envoi : ce qui va partir, et vers qui. L'agent confirme, ou non. */
export function IaPreviewDialog() {
  const channel = useStore((s) => s.channels.find((c) => c.id === s.modalRoom));
  const [vu, setVu] = useState<{ apercu: IaApercu } | { refus: IaRefus } | null>(null);
  const id = useId();
  // Le texte exact, replié d'abord. Un bouton, et non <details> : la fenêtre mène
  // elle-même le focus, et ne connaît ni <summary> ni ce qu'un <details> fermé cache.
  const [exact, setExact] = useState(false);
  const annuler = useRef<HTMLButtonElement>(null);
  const roomId = channel?.id;
  const lire = useCallback(async () => {
    if (roomId) setVu(await apercuIa(roomId));
  }, [roomId]);
  useEffect(() => {
    let live = true;
    if (roomId) void apercuIa(roomId).then((suite) => live && setVu(suite));
    return () => {
      live = false;
    };
  }, [roomId]);
  if (!channel) return null;
  const apercu = vu && "apercu" in vu ? vu.apercu : null;
  const refus = vu && "refus" in vu ? vu.refus : null;

  const envoyer = () => {
    if (!apercu?.pret) return;
    closeModal();
    void lancerResume(channel.id, apercu);
  };
  // Autoriser, ou retirer l'autorisation : l'aperçu se relit, et le moteur rejuge. Le
  // bouton cliqué disparaît avec ce qu'il disait : le focus va à « Annuler », le choix
  // sûr, au lieu de se perdre hors de la fenêtre.
  const autoriser = async (autorise: boolean) => {
    const erreur = await autoriserSalonIa(channel.id, autorise);
    if (erreur) setVu({ refus: { code: "erreur", message: erreur } });
    else await lire();
    setExact(false);
    annuler.current?.focus();
  };
  const notes = apercu
    ? [
        (apercu.supprimes > 0 || apercu.illisibles > 0) &&
          `Ne partent pas : ${[
            apercu.supprimes && pluriel(apercu.supprimes, "message supprimé par son auteur", "messages supprimés par leurs auteurs"),
            apercu.illisibles && pluriel(apercu.illisibles, "message illisible sur cet appareil", "messages illisibles sur cet appareil"),
          ]
            .filter(Boolean)
            .join(", ")}.`,
        apercu.ecartes > 0 &&
          `Trop de non-lus : seuls les ${apercu.messages} plus récents partent, ${pluriel(apercu.ecartes, "plus ancien reste", "plus anciens restent")} de côté.`,
        apercu.raccourcis > 0 &&
          `${pluriel(apercu.raccourcis, "message très long", "messages très longs")} : seul le début part.`,
        apercu.lots.length > 1 &&
          `Trop long pour une seule demande : ${apercu.lots.length} demandes successives, puis une demande qui réunit leurs relevés.`,
        retraitsDits(apercu),
      ].filter((note): note is string => typeof note === "string")
    : [];

  return (
    <Overlay label="Résumer les non-lus" top={40} alert={{ title: `${id}-title`, text: `${id}-text` }}>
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
          {!vu && (
            <p className="field-hint" role="status">
              Préparation de l’aperçu…
            </p>
          )}
          {refus && refus.code === "salonNonAutorise" && (
            <div className="note warn" role="status">
              <IconLock />
              <span>
                Ce salon est chiffré de bout en bout. Le résumer envoie ses messages non lus, déchiffrés, à un modèle.
                C’est à vous de l’autoriser, pour ce salon seulement ; vous pourrez retirer cette autorisation dans les
                réglages. Rien ne part à cette étape : l’aperçu vient ensuite.
                {/* Ici, et non à la place de « Envoyer et résumer » : un double clic n'envoie rien. */}
                <button type="button" className="btn btn-secondary btn-sm ia-allow" onClick={() => void autoriser(true)}>
                  Autoriser le résumé dans ce salon
                </button>
              </span>
            </div>
          )}
          {refus && refus.code !== "salonNonAutorise" && (
            <div className="row-error" role="alert">
              {refus.message}
            </div>
          )}
          {apercu && (
            <>
              <dl className="ia-facts">
                <dt>Messages</dt>
                <dd>
                  {pluriel(apercu.messages, "message non lu", "messages non lus")}, de{" "}
                  {pluriel(apercu.auteurs, "personne", "personnes")}
                  {apercu.fils > 0 && `, dont ${pluriel(apercu.fils, "réponse dans un fil", "réponses dans des fils")}`}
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
              {notes.length > 0 && (
                <ul className="ia-notes">
                  {notes.map((note) => (
                    <li key={note}>{note}</li>
                  ))}
                </ul>
              )}
              {apercu.incomplet && (
                <div className="note warn">
                  <IconAlert />
                  <span>
                    Votre dernière position de lecture n’a pas été retrouvée : la liste des non-lus peut être
                    incomplète.
                  </span>
                </div>
              )}
              <div className="ia-exact">
                <button
                  type="button"
                  className="btn-link"
                  aria-expanded={exact}
                  aria-controls={`${id}-exact`}
                  onClick={() => setExact(!exact)}
                >
                  {exact ? "Masquer le texte exact envoyé" : "Voir le texte exact envoyé"}
                </button>
                {exact && (
                  <div id={`${id}-exact`}>
                    <p className="field-hint">
                      Le nom d’une personne que ce salon ne connaît pas, ou un nom de famille écrit seul, n’est pas
                      reconnu : relisez ce texte avant d’envoyer.
                    </p>
                    <pre tabIndex={0} role="group" aria-label="Texte exact envoyé au modèle">
                      {apercu.lots.map((lot, rang) => `${rang > 0 ? "\n\n———\n\n" : ""}${apercu.consigne}\n\n———\n\n${lot}`)}
                      {apercu.synthese && `\n\n———\n\n${apercu.synthese}\n\n———\n\n(les relevés rendus par le modèle pour chaque partie)`}
                    </pre>
                  </div>
                )}
              </div>
              {apercu.chiffre && (
                <div className="note">
                  <IconLock />
                  <span>
                    Salon chiffré : vous avez autorisé le résumé ici.{" "}
                    <button type="button" className="btn-link" onClick={() => void autoriser(false)}>
                      Retirer l’autorisation
                    </button>
                  </span>
                </div>
              )}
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
                      Ouvrir les réglages du résumé
                    </button>
                  </span>
                </div>
              )}
            </>
          )}
        </div>
        <div className="dialog-foot">
          <button ref={annuler} type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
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

const ISSUES: Record<string, string> = { ok: "Réponse reçue", erreur: "Erreur", parti: "Sans réponse connue" };

/** Le journal des envois : qui a reçu combien, jamais quoi. */
function IaJournal() {
  const channels = useStore((s) => s.channels);
  const [lignes, setLignes] = useState<IaLigne[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    void journalIa().then((suite) => live && setLignes(suite));
    return () => {
      live = false;
    };
  }, []);
  const effacer = async () => {
    const erreur = await effacerJournalIa();
    setError(erreur);
    if (!erreur) setLignes([]);
  };
  const nom = (salon: string) => channels.find((c) => c.id === salon)?.name ?? salon;
  return (
    <div className="ia-journal">
      <div className="ia-journal-head">
        <h3 className="label">Journal des envois</h3>
        {lignes && lignes.length > 0 && (
          <button type="button" className="btn-link" onClick={() => void effacer()}>
            Effacer le journal
          </button>
        )}
      </div>
      <p className="field-hint">
        Chaque résumé demandé laisse une ligne sur cet ordinateur : le salon, le destinataire et des nombres. Ni texte,
        ni résumé.
      </p>
      {lignes && lignes.length === 0 && <p className="field-hint">Aucun envoi pour l’instant.</p>}
      {lignes && lignes.length > 0 && (
        <div className="ia-journal-scroll" role="group" aria-label="Journal des envois" tabIndex={0}>
          <table>
            <caption className="sr-only">Résumés demandés, du plus récent au plus ancien</caption>
            <thead>
              <tr>
                <th scope="col">Date</th>
                <th scope="col">Salon</th>
                <th scope="col">Destinataire</th>
                <th scope="col">Messages</th>
                <th scope="col">Caractères</th>
                <th scope="col">Issue</th>
              </tr>
            </thead>
            <tbody>
              {lignes.map((ligne) => (
                <tr key={ligne.id}>
                  <td>{formatFullDate(ligne.id)}</td>
                  <td>{nom(ligne.salon)}</td>
                  <td>
                    {ligne.fournisseur}
                    <br />
                    <span className="ia-host">{ligne.modele}</span>
                  </td>
                  <td>{ligne.messages}</td>
                  <td>
                    {ligne.caracteres}
                    {ligne.demandes > 1 && ` en ${ligne.demandes} demandes`}
                  </td>
                  <td>
                    {ISSUES[ligne.issue] ?? ligne.issue}
                    {ligne.erreur && ` : ${ligne.erreur}`}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {error && (
        <div className="row-error" role="alert">
          {error}
        </div>
      )}
    </div>
  );
}

/** Le nom d'un fichier, sans son dossier. */
const fichier = (chemin: string) => chemin.split(/[\\/]/).pop() ?? chemin;

/**
 * L'évaluation du français : les vingt conversations fictives passent par le modèle des
 * réglages, et par un second s'il est donné. L'agent confirme le nombre de demandes ; la
 * grille à noter s'écrit dans Téléchargements.
 */
function IaEvaluationBloc({ modele, fournisseur }: { modele: string; fournisseur: string }) {
  const evaluation = useIa((m) => m.evaluation);
  const [second, setSecond] = useState("");
  const [prevues, setPrevues] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const id = useId();
  const enCours = evaluation?.etat === "cours";

  const prevoir = async () => {
    setError(null);
    const suite = await prevoirEvaluationIa(second);
    if ("refus" in suite) setError(suite.refus.message);
    else setPrevues(suite.demandes);
  };
  const lancer = () => {
    setPrevues(null);
    void lancerEvaluationIa(second);
  };
  const rapport = evaluation?.rapport;
  return (
    <div className="ia-eval">
      <h3 className="label">Évaluer le français</h3>
      <p className="field-hint">
        Les vingt conversations fictives passent par le modèle des réglages ({modele}), et par un second si vous en
        nommez un. Les réponses sont rangées à côté des points attendus, dans une grille à noter, sans dire quel modèle
        a répondu.
      </p>
      <label htmlFor={`${id}-second`} className="label">
        Second modèle à comparer (facultatif)
      </label>
      <input
        id={`${id}-second`}
        className="field"
        value={second}
        spellCheck={false}
        autoComplete="off"
        disabled={enCours}
        onChange={(e) => {
          setSecond(e.target.value);
          setPrevues(null);
        }}
      />
      {prevues === null && !enCours && (
        <button type="button" className="btn btn-secondary btn-sm ia-eval-go" onClick={() => void prevoir()}>
          Préparer l’évaluation…
        </button>
      )}
      {prevues !== null && !enCours && (
        <div className="note warn" role="alert">
          <IconAlert />
          <span>
            {prevues} demandes vont partir vers {fournisseur}, une toutes les deux secondes : les vingt conversations
            fictives, une fois par modèle. Rien d’autre ne part.
            <span className="ia-eval-actions">
              <button type="button" className="btn btn-secondary btn-sm" onClick={() => setPrevues(null)}>
                Annuler l’évaluation
              </button>
              <button type="button" className="btn btn-primary btn-sm" onClick={lancer}>
                Envoyer les {prevues} demandes
              </button>
            </span>
          </span>
        </div>
      )}
      <p className="field-hint" role="status">
        {enCours &&
          (evaluation.total > 0
            ? `Évaluation en cours : ${evaluation.faite} demandes sur ${evaluation.total}.`
            : "Évaluation en cours…")}
        {evaluation?.etat === "arrete" && "Évaluation arrêtée. Aucune grille n’a été écrite."}
        {evaluation?.etat === "fini" &&
          rapport &&
          `Évaluation terminée : ${pluriel(rapport.demandes, "demande", "demandes")}${rapport.erreurs > 0 ? `, dont ${pluriel(rapport.erreurs, "sans réponse", "sans réponse")}` : ""}.`}
      </p>
      {enCours && (
        <button type="button" className="btn btn-secondary btn-sm" onClick={arreterEvaluationIa}>
          Arrêter l’évaluation
        </button>
      )}
      {evaluation?.etat === "fini" && rapport && (
        <div className="note">
          <IconInfo />
          <span>
            Trois fichiers sont dans Téléchargements : la grille à lire (<kbd>{fichier(rapport.grille)}</kbd>), les
            notes à remplir (<kbd>{fichier(rapport.notes)}</kbd>) et la clé qui dit quelle lettre est quel modèle (
            <kbd>{fichier(rapport.cle)}</kbd>). Ne donnez pas la clé aux personnes qui notent.{" "}
            <button type="button" className="btn-link" onClick={async () => setError(await montrerGrilleIa())}>
              Montrer la grille dans son dossier
            </button>
          </span>
        </div>
      )}
      {(error || evaluation?.etat === "erreur") && (
        <div className="row-error" role="alert">
          {error ?? evaluation?.erreur}
        </div>
      )}
    </div>
  );
}

/** Réglages du prototype : désactivé par défaut ; fournisseur, modèle, clé, salons autorisés, évaluation, journal. */
export function IaSettingsDialog() {
  const etat = useIa((m) => m.etat);
  const channels = useStore((s) => s.channels);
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
    <Overlay label="Résumé par IA" top={40}>
      <div className="dialog dialog-wide">
        <DialogHead title="Résumé par IA (essai)" sub="Prototype : conversations fictives du mode démo seulement" />
        <div className="dialog-body ia-settings">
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
                partir, que vous confirmez. Jamais dans un message direct ni dans un salon ouvert à des externes.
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
              aria-describedby={`${id}-modele-aide`}
              onChange={(e) => setModele(e.target.value)}
              onBlur={validerModele}
              onKeyDown={(e) => e.key === "Enter" && validerModele()}
            />
            <datalist id={`${id}-modeles`}>
              {fournisseur.modeles.map((m) => (
                <option key={m} value={m} />
              ))}
            </datalist>
            <p className="field-hint" id={`${id}-modele-aide`}>
              Le nom exact du modèle chez {fournisseur.nom} : ces noms changent.
            </p>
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
                {saisie
                  ? "Saisie en cours…"
                  : fournisseur.cleEnregistree
                    ? `Remplacer la clé ${fournisseur.nom}…`
                    : `Saisir la clé ${fournisseur.nom}…`}
              </button>
              {fournisseur.cleEnregistree && (
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  disabled={saisie}
                  onClick={async () => setError(await effacerCleIa(fournisseur.id))}
                >
                  Effacer la clé
                </button>
              )}
            </div>
          ) : (
            <p className="field-hint" style={{ margin: 0 }}>
              Pas de clé : lancez <kbd>node outils/faux-serveur-ia.mjs</kbd> dans un terminal. Il affiche ce qu’il
              reçoit et répond par les points attendus de la conversation, sans modèle.
            </p>
          )}
          <div>
            <h3 className="label">Salons chiffrés autorisés</h3>
            {etat.salonsAutorises.length === 0 ? (
              <p className="field-hint">
                Aucun. Un salon chiffré ne se résume qu’après votre accord, donné dans ce salon au moment de résumer.
              </p>
            ) : (
              <ul className="ia-salons">
                {etat.salonsAutorises.map((salon) => {
                  const nom = channels.find((c) => c.id === salon)?.name ?? salon;
                  return (
                    <li key={salon}>
                      <span className="grow ellipsis">{nom}</span>
                      <button
                        type="button"
                        className="btn-link"
                        aria-label={`Retirer l’autorisation de ${nom}`}
                        onClick={async () => setError(await autoriserSalonIa(salon, false))}
                      >
                        Retirer l’autorisation
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
          <IaEvaluationBloc modele={etat.modele} fournisseur={fournisseur.nom} />
          <IaJournal />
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
