// Appel de groupe en cours dans le canal (#1160, #1161), sous l’en-tête, et les questions posées
// avant d’y entrer. Sur Mac, quand le réglage des appels est allumé, un canal chiffré se rejoint
// dans un onglet d’Alpaga ; partout ailleurs, le bouton mène à Tchap web.

import { useEffect, useId } from "react";
import { useCases } from "../coque/reglage";
import { callCount, callText } from "../lib/a11y";
import { appel, useAppel } from "../lib/appel";
import { openExternal } from "../lib/links";
import { tchapWebRoom } from "../lib/permalinks";
import { announce, channelById, closeModal, useStore } from "../lib/store";
import type { Channel } from "../lib/types";
import { Overlay } from "./Dialogs";
import { IconCall } from "./icons";
import { channelName, sentence } from "./ui";

/** L’appel est dit une fois, à l’ouverture du canal ou quand il y commence, pas à chaque arrivée. */
export function CallBanner({ c }: { c: Channel }) {
  const participants = c.callParticipants ?? 0;
  const active = participants > 0;
  // Le nombre ne relance pas l’annonce : il n’est pas parmi les dépendances.
  useEffect(() => {
    if (active) announce(callText(c, participants));
  }, [c.id, active]);
  const allume = useCases().some((one) => one.cle === "appel" && one.actif);
  const etat = useAppel(allume);
  const sien = etat.appel?.roomId === c.id;
  // Un échec ne vaut que tant qu’on regarde ce canal et que son appel dure.
  useEffect(() => () => appel.oublier(c.id), [c.id, active]);
  if (!active && !sien) return null;

  const dedans = sien && etat.appel?.joined;
  // En clair, ou de chiffrement pas encore connu, Alpaga ne rejoint pas : le moteur refuse aussi.
  const ici = sien || (allume && c.encrypted);
  const echec = ici && !sien && etat.echec?.roomId === c.id ? etat.echec : null;
  const sansService = echec !== null && echec.raison === null;
  const rate = echec !== null && echec.raison !== null;
  const enCours = etat.enCours === c.id;
  // Un seul bouton pour entrer et revenir : il garde le focus quand son nom change. Il ne se
  // désactive pas pendant l’ouverture, pour la même raison.
  let geste: string | null = null;
  if (ici && !sansService) {
    if (enCours) geste = "Connexion…";
    else if (rate) geste = "Réessayer";
    else geste = sien ? "Revenir à l’appel" : "Rejoindre l’appel";
  }

  return (
    <div className="banner banner-info" role="group" aria-label="Appel de groupe">
      <IconCall />
      <span className="grow">
        {rate ? (
          <span role="alert">
            <strong>Impossible de rejoindre l’appel</strong> · {echec.raison}
          </span>
        ) : (
          <>
            <strong>{dedans ? "Vous êtes dans l’appel" : "Appel de groupe en cours"}</strong>
            {active && <> · {callCount(participants)}</>}
            {sansService && <span role="alert"> · Votre serveur ne permet pas de le rejoindre.</span>}
          </>
        )}
      </span>
      {geste && (
        <button
          key="geste"
          type="button"
          className="btn btn-sm btn-primary"
          aria-disabled={etat.enCours !== null}
          onClick={() => void appel.rejoindre(c.id)}
        >
          {geste}
        </button>
      )}
      {(!ici || rate) && (
        <button
          key="web"
          type="button"
          className="btn btn-sm btn-secondary"
          onClick={() => openExternal(tchapWebRoom(c.id))}
        >
          Ouvrir dans Tchap web
        </button>
      )}
    </div>
  );
}

/** Avant d’entrer : quitter un autre appel, ou entrer sans voir tout le monde. */
export function CallQuestionDialog() {
  const question = useAppel(false).question;
  const autre = useStore((s) => channelById(s, question?.genre === "autreAppel" ? question.autre : null));
  const id = useId();
  if (!question) return null;
  const quitter = question.genre === "autreAppel";
  const titre = !quitter ? "Rejoindre quand même ?" : autre ? sentence`Quitter l’appel de ${channelName(autre)} ?` : "Quitter l’autre appel ?";
  let texte = "Alpaga ne tient qu’un appel à la fois.";
  if (question.genre === "autreService")
    texte =
      question.participants === 1
        ? "Un participant passe par un autre service d’appel que le vôtre : vous ne le verrez pas et ne l’entendrez pas."
        : `${question.participants} participants passent par un autre service d’appel que le vôtre : vous ne les verrez pas et ne les entendrez pas.`;
  return (
    <Overlay label="Rejoindre l’appel" top={56} alert={{ title: `${id}-title`, text: `${id}-text` }}>
      <div className="dialog dialog-confirm">
        <div className="dialog-head">
          <div className="dialog-head-text">
            <h2 id={`${id}-title`}>{titre}</h2>
          </div>
        </div>
        <div className="dialog-body">
          <p id={`${id}-text`}>{texte}</p>
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn btn-secondary" autoFocus onClick={closeModal}>
            Annuler
          </button>
          <button type="button" className="btn btn-primary" onClick={() => void appel.confirmer()}>
            {quitter ? "Quitter et rejoindre" : "Rejoindre quand même"}
          </button>
        </div>
      </div>
    </Overlay>
  );
}
