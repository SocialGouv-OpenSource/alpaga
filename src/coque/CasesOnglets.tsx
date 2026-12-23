// Les cases des intégrations dans les réglages, décochées par défaut, une
// par intégration que ce poste peut voir. Sur le modèle de « Ouvrir Alpaga à l'ouverture de
// session ». Titre et description viennent du moteur.

import { useEffect, useId, useState } from "react";
import { errorText } from "../lib/format";
import { closeModal } from "../lib/store";
import { type CaseReglage, type SecretAttendu, ouvrirOnglet, reglage, useCases } from "./reglage";

export function CasesOnglets() {
  const cases = useCases();
  // Relues à chaque ouverture du dialogue.
  useEffect(() => void reglage.lire(), []);
  return cases.map((c) => <Case key={c.cle} c={c} />);
}

function Case({ c }: { c: CaseReglage }) {
  const [occupe, setOccupe] = useState(false);
  const [error, setError] = useState<string | null>(null);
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
        <input type="checkbox" checked={c.actif} disabled={occupe} onChange={(e) => void toggle(e.target.checked)} />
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
      {c.actif && c.onglet && <Ouvrir c={c} />}
      {c.actif && c.secret && <Secret cle={c.cle} secret={c.secret} />}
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
    <div className="coque-secret-gestes">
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
  illisible: "Le trousseau de ce poste n’a pas répondu.",
};

/** Le secret d'une intégration : on le saisit, on le remplace, on le supprime. On ne le relit pas. */
export function Secret({ cle, secret }: { cle: string; secret: SecretAttendu }) {
  const id = useId();
  const [saisie, setSaisie] = useState<string | null>(null);
  const [occupe, setOccupe] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const present = secret.etat === "garde" || secret.etat === "autre";
  const ouvert = saisie !== null || !present;
  const garder = async (valeur: string) => {
    setError(null);
    setOccupe(true);
    try {
      await reglage.garder(cle, valeur);
      setSaisie(null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setOccupe(false);
    }
  };
  return (
    <form
      className="coque-secret"
      aria-label={secret.libelle}
      onSubmit={(e) => {
        e.preventDefault();
        if (saisie?.trim()) void garder(saisie);
      }}
    >
      <p className="field-hint" role="status">
        {ETATS[secret.etat]}
      </p>
      {ouvert && (
        <>
          <label className="label" htmlFor={id}>
            {secret.libelle}
          </label>
          <input
            id={id}
            className="field"
            type="password"
            autoComplete="off"
            spellCheck={false}
            value={saisie ?? ""}
            aria-describedby={`${id}-aide`}
            onChange={(e) => setSaisie(e.target.value)}
          />
          <p className="field-hint" id={`${id}-aide`}>
            Rangée dans le trousseau de ce poste, et envoyée à {secret.pour} seulement.
          </p>
        </>
      )}
      {error && (
        <p className="row-error" role="alert" style={{ margin: 0 }}>
          {error}
        </p>
      )}
      <div className="coque-secret-gestes">
        {ouvert ? (
          <button type="submit" className="btn btn-primary" disabled={occupe || !saisie?.trim()}>
            Enregistrer la clé
          </button>
        ) : (
          <button type="button" className="btn btn-secondary" disabled={occupe} onClick={() => setSaisie("")}>
            Remplacer
          </button>
        )}
        {ouvert && present && (
          <button type="button" className="btn btn-secondary" disabled={occupe} onClick={() => setSaisie(null)}>
            Annuler
          </button>
        )}
        {present && !ouvert && (
          <button type="button" className="btn btn-secondary" disabled={occupe} onClick={() => void garder("")}>
            Supprimer
          </button>
        )}
      </div>
    </form>
  );
}
