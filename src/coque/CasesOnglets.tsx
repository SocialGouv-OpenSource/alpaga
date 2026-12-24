// Les cases des intégrations dans les réglages, décochées par défaut, une
// par intégration que ce poste peut voir. Sur le modèle de « Ouvrir Alpaga à l'ouverture de
// session ». Titre et description viennent du moteur.

import { useEffect, useId, useRef, useState } from "react";
import { errorText } from "../lib/format";
import { closeModal } from "../lib/store";
import { type CaseReglage, type SecretAttendu, ouvrirOnglet, queEffacer, reglage, useCases } from "./reglage";

export function CasesOnglets() {
  const cases = useCases();
  // Relues à chaque ouverture du dialogue.
  useEffect(() => void reglage.lire(true), []);
  return cases.map((c) => <Case key={c.cle} c={c} />);
}

export function Case({ c }: { c: CaseReglage }) {
  const [occupe, setOccupe] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Éteinte, elle n'attend pas de clé, mais celle qui reste peut s'effacer.
  const secret = c.secret && (c.actif || queEffacer(c.secret)) ? c.secret : null;
  // La clé qui restait effacée, son formulaire part avec le focus : la case le reprend.
  const coche = useRef<HTMLInputElement>(null);
  const montre = useRef(false);
  useEffect(() => {
    if (montre.current && !secret && document.activeElement === document.body) coche.current?.focus();
    montre.current = !!secret;
  }, [secret]);
  const toggle = async (on: boolean) => {
    setError(null);
    setOccupe(true);
    try {
      await reglage.regler(c.cle, on);
    } catch (e) {
      setError(`Réglage non enregistré : ${errorText(e)}`);
    } finally {
      setOccupe(false);
    }
  };
  return (
    <>
      <label className={`choice${c.actif ? " on" : ""}`}>
        <input ref={coche} type="checkbox" checked={c.actif} disabled={occupe} onChange={(e) => void toggle(e.target.checked)} />
        <span>
          <span className="choice-title">{c.titre}</span>
          <span className="choice-desc">{c.description}</span>
        </span>
      </label>
      {error && (
        <p className="row-error" role="alert" style={{ margin: 0 }}>
          {error}
        </p>
      )}
      {secret && <Secret cle={c.cle} secret={secret} />}
      {c.actif && c.onglet && <Ouvrir c={c} />}
    </>
  );
}

/** Son onglet fermé, c'est d'ici qu'on le rouvre : tous les systèmes n'ont pas de barre de menus. */
export function Ouvrir({ c }: { c: CaseReglage }) {
  // Les réglages se ferment d'abord : l'onglet passe devant le chat, et eux avec.
  const ouvrir = () => {
    closeModal();
    void ouvrirOnglet(c.cle).catch(() => {});
  };
  return (
    <div className="coque-gestes">
      <button type="button" className="btn btn-secondary" onClick={ouvrir}>
        Ouvrir {c.onglet}
      </button>
    </div>
  );
}

const ETATS: Record<SecretAttendu["etat"], string> = {
  absent: "Aucune clé n’est enregistrée.",
  garde: "Une clé est enregistrée.",
  autre: "La clé enregistrée est celle d’un autre serveur. Elle ne sera pas envoyée à celui-ci\u00a0: saisissez-la de nouveau.",
  illisible: "Alpaga n’a pas pu lire la clé sur ce poste. Déverrouillez le trousseau s’il ne l’est pas, puis rouvrez les réglages.",
  reste: "Une clé est encore gardée sur ce poste.",
  "a-effacer":
    "Ce que ce poste gardait n’a pas encore pu être effacé en entier. Rien n’en sert plus, et Alpaga réessaie. Pour ne pas attendre, déverrouillez le trousseau s’il ne l’est pas, puis choisissez «\u00a0Supprimer la clé et les données lues\u00a0».",
};

/** Le secret d'une intégration : on le saisit, on le remplace, on le supprime. On ne le relit pas. */
export function Secret({ cle, secret, garder = reglage.garder }: { cle: string; secret: SecretAttendu; garder?: typeof reglage.garder }) {
  const id = useId();
  const [saisie, setSaisie] = useState<string | null>(null);
  const [occupe, setOccupe] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Le bouton ou le champ qui avait le focus peut partir avec ce qu'on vient de faire.
  const formulaire = useRef<HTMLFormElement>(null);
  const [supprimer, setSupprimer] = useState(false);
  // Une clé remplacée laisse le même état qu'avant : sans ceci, rien ne dirait que c'est fait.
  const [remplacee, setRemplacee] = useState(false);
  const [geste, setGeste] = useState(0);
  useEffect(() => {
    // Après un échec, il ne bouge que s'il est perdu.
    if (!geste || (error && formulaire.current?.contains(document.activeElement))) return;
    formulaire.current?.querySelector<HTMLElement>("input, button")?.focus();
  }, [geste]);
  const reste = queEffacer(secret);
  const present = reste || secret.etat === "garde" || secret.etat === "autre";
  const ouvert = !reste && (saisie !== null || !present);
  const changer = (valeur: string | null) => {
    setError(null);
    setRemplacee(false);
    setSupprimer(false);
    setSaisie(valeur);
    setGeste((n) => n + 1);
  };
  const demander = () => {
    changer(null);
    setSupprimer(true);
  };
  const confier = async (valeur: string) => {
    setError(null);
    setOccupe(true);
    try {
      await garder(cle, valeur, secret.pour);
      changer(null);
      setRemplacee(present && valeur !== "");
    } catch (e) {
      setError(errorText(e));
      setSupprimer(false);
      setGeste((n) => n + 1);
    } finally {
      setOccupe(false);
    }
  };
  return (
    <form
      ref={formulaire}
      className="coque-secret"
      aria-label={secret.libelle}
      onSubmit={(e) => {
        e.preventDefault();
        if (!occupe && saisie?.trim()) void confier(saisie);
      }}
    >
      <p className="field-hint" role="status">
        {remplacee && secret.etat === "garde" ? "La nouvelle clé est enregistrée." : ETATS[secret.etat]}
      </p>
      {ouvert && (
        <>
          {secret.sansCompte && (
            <p className="field-hint" id={`${id}-poste`}>
              Cette clé sera gardée par ce poste, sans compte. Toute personne qui ouvre cette session de l’ordinateur verra les données.
            </p>
          )}
          <label className="label" htmlFor={id}>
            {present ? `${secret.libelle} (nouvelle)` : secret.libelle}
          </label>
          <input
            id={id}
            className="field"
            type="password"
            autoComplete="off"
            spellCheck={false}
            value={saisie ?? ""}
            aria-invalid={!!error}
            aria-describedby={[error && `${id}-erreur`, secret.sansCompte && `${id}-poste`, `${id}-aide`].filter(Boolean).join(" ")}
            onChange={(e) => setSaisie(e.target.value)}
          />
          <p className="field-hint" id={`${id}-aide`}>
            Rangée dans le trousseau de ce poste, et envoyée à {secret.pour} seulement.
            {secret.etat === "garde" && " Celle d’avant sert tant que vous n’enregistrez pas."}
          </p>
        </>
      )}
      {error && (
        <p className="row-error" role="alert" id={`${id}-erreur`} style={{ margin: 0 }}>
          {error}
        </p>
      )}
      {supprimer && (
        <p className="field-hint" id={`${id}-question`}>
          La clé et les dernières données lues seront effacées de ce poste. Il faudra saisir la clé de nouveau pour s’en resservir.
        </p>
      )}
      {supprimer && (
        <div className="coque-gestes">
          <button type="button" className="btn btn-secondary" disabled={occupe} aria-describedby={`${id}-question`} onClick={() => changer(null)}>
            {secret.etat === "a-effacer" ? "Annuler" : "Garder la clé"}
          </button>
          <button type="button" className="btn btn-danger" disabled={occupe} onClick={() => void confier("")}>
            Confirmer la suppression
          </button>
        </div>
      )}
      {!supprimer && (
        <div className="coque-gestes">
          {ouvert ? (
            <button type="submit" className="btn btn-primary" disabled={occupe || !saisie?.trim()}>
              Enregistrer la clé
            </button>
          ) : (
            !reste && (
              <button type="button" className="btn btn-secondary" disabled={occupe} onClick={() => changer("")}>
                Remplacer la clé
              </button>
            )
          )}
          {ouvert && present && (
            <button type="button" className="btn btn-secondary" disabled={occupe} onClick={() => changer(null)}>
              Annuler
            </button>
          )}
          {present && !ouvert && (
            <button type="button" className="btn btn-secondary" disabled={occupe} onClick={demander}>
              Supprimer la clé et les données lues
            </button>
          )}
        </div>
      )}
    </form>
  );
}
