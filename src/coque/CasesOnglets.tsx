// Les cases des intégrations dans les réglages, décochées par défaut, une
// par intégration que ce poste peut voir. Sur le modèle de « Ouvrir Alpaga à l'ouverture de
// session ». Titre et description viennent du moteur.

import { useEffect, useState } from "react";
import { errorText } from "../lib/format";
import { closeModal } from "../lib/store";
import { type CaseReglage, ouvrirOnglet, reglage, useCases } from "./reglage";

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
