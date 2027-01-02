// Écrans d'accueil : connexion, attente du navigateur, synchronisation, clé de récupération.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { copyText } from "../lib/clipboard";
import { useDialogFocus } from "../lib/focus";
import { isTauri } from "../lib/links";
import { DOWN_WAITING } from "../lib/panne";
import { IS_MOBILE } from "../mobile/platform";
import { DEFAULT_SERVER, TCHAP_SERVERS } from "../lib/servers";
import { sasLabel } from "../lib/sas";
import {
  acceptVerification,
  cancelLogin,
  cancelVerification,
  confirmVerification,
  enterDemo,
  login,
  loginBrowser,
  loginPassword,
  onOtherServer,
  otherServer,
  recover,
  rejectVerification,
  setState,
  skipRecovery,
  startVerification,
  useStore,
} from "../lib/store";
import type { VerificationUpdate } from "../lib/types";
import { IconAlert, IconInfo } from "./icons";
import { isolated } from "./ui";
import aguets from "../mobile/mascotte/aguets.webp";
import icone from "../mobile/mascotte/icone.webp";

const SERVER_KEY = "alpaga.server";

/** Le serveur choisi la dernière fois, s’il est encore dans la liste. Sinon, la liste montrerait
    le premier alors que la connexion partirait vers l’ancien (#1336). */
function lastServer() {
  const kept = localStorage.getItem(SERVER_KEY);
  return TCHAP_SERVERS.find((s) => s.url === kept)?.url ?? DEFAULT_SERVER;
}

function Brand() {
  const other = useStore(onOtherServer);
  return (
    <div className="brand">
      <img className="brand-mark" src={icone} width={44} height={44} alt="" draggable={false} />
      <div>
        <div className="brand-name">Alpaga</div>
        <div className="brand-sub">
          {IS_MOBILE ? "Client mobile pour Tchap" : other ? "Client de bureau pour Matrix" : "Client de bureau pour Tchap"}
        </div>
      </div>
    </div>
  );
}

/** `peek` : la mascotte penchée sur la carte. Pas sur l’écran de secours, qui annonce une panne. */
export function Card({ children, peek = true }: { children: ReactNode; peek?: boolean }) {
  // L'écran entier est la zone principale (RGAA 9.2) : connexion, attente, vérification.
  return (
    <main className="welcome">
      <div className="welcome-card">
        {/* Sur ordinateur, la mascotte se penche par-dessus le bord de la carte. */}
        {peek && !IS_MOBILE && <img className="welcome-peek" src={aguets} alt="" draggable={false} />}
        <Brand />
        {children}
      </div>
    </main>
  );
}

export function ErrorBox({ text }: { text?: string | null }) {
  if (!text) return null;
  return (
    <div className="error" role="alert">
      <IconAlert />
      <span>{text}</span>
    </div>
  );
}

export function LoadingScreen() {
  return (
    <Card>
      <div className="waiting">
        <div className="spinner" />
        <span>Ouverture de votre session…</span>
      </div>
    </Card>
  );
}

/** « Synchronisation de vos salons… », et la panne du serveur si elle dure. */
export function SyncingScreen() {
  const down = useStore((s) => s.syncDown);
  return (
    <Card>
      <div className="waiting">
        <div className="spinner" />
        <span>Synchronisation de vos salons…</span>
      </div>
      {/* En place avant son texte : une zone insérée déjà remplie n’est pas toujours lue. */}
      <div role="status">{down && <p className="welcome-hint">{DOWN_WAITING[down]}</p>}</div>
    </Card>
  );
}

/** L’adresse d’une connexion hors Tchap partie dans le navigateur (#1856). L’écran d’attente remplace
    « Autre serveur » : après un échec ou « Annuler », on y revient avec cette adresse. */
let browserAddress: string | null = null;

export function LoginScreen({ error, notice }: { error?: string | null; notice?: string | null }) {
  const [server, setServer] = useState(lastServer);
  const desktop = isTauri();
  // Hors Tchap (#1179) : l’adresse à proposer, si le moteur le permet (`autre_serveur.rs`). Un agent n’en voit rien.
  const [other, setOther] = useState(browserAddress);
  const [elsewhere, setElsewhere] = useState(browserAddress !== null);
  // L’erreur d’une connexion à un autre serveur ne suit pas le retour aux serveurs Tchap.
  const [errorSeen, setErrorSeen] = useState(false);
  useEffect(() => {
    let alive = true;
    void otherServer().then((allowed) => alive && setOther(allowed ? allowed.adresse : null));
    return () => {
      alive = false;
    };
  }, []);
  if (elsewhere && other !== null) {
    const back = () => {
      browserAddress = null;
      setErrorSeen(true);
      setElsewhere(false);
    };
    return <OtherServerScreen address={browserAddress ?? other} failure={errorSeen ? null : error} onBack={back} />;
  }
  return (
    <Card>
      <h1>Connexion</h1>
      <p>Connectez-vous avec votre compte Tchap. La page de connexion s’ouvre dans votre navigateur.</p>
      <form
        className="welcome-form"
        onSubmit={(e) => {
          e.preventDefault();
          localStorage.setItem(SERVER_KEY, server);
          void login(server);
        }}
      >
        <div>
          <label htmlFor="server" className="label">
            Votre serveur Tchap
          </label>
          <select id="server" className="field" value={server} onChange={(e) => setServer(e.target.value)}>
            {TCHAP_SERVERS.map((s) => (
              <option key={s.url} value={s.url}>
                {s.name}
              </option>
            ))}
          </select>
        </div>
        <ErrorBox text={errorSeen ? null : error} />
        {notice && (
          // Une information avec un conseil, pas une alerte : ni rouge ni role="alert" (#589).
          <div className="note">
            <IconInfo />
            <span>{notice}</span>
          </div>
        )}
        {!desktop && (
          <div className="note warn">
            <IconAlert />
            <span>Dans un navigateur, seule la démo est disponible. La connexion passe par l’application de bureau.</span>
          </div>
        )}
        <button type="submit" className="btn btn-primary" disabled={!desktop}>
          Se connecter
        </button>
      </form>
      <div className="welcome-alt">
        <span>Envie de voir l’interface d’abord ?</span>
        <button type="button" className="btn-link" onClick={() => void enterDemo()}>
          Mode démo
        </button>
      </div>
      {other !== null && (
        <div className="welcome-alt">
          <span>Votre compte n’est pas sur Tchap ?</span>
          <button type="button" className="btn-link" onClick={() => setElsewhere(true)}>
            Autre serveur
          </button>
        </div>
      )}
    </Card>
  );
}

/**
 * Connexion à un serveur Matrix hors Tchap, par identifiant et mot de passe (#1179) ou par la page
 * du serveur (#1856). Le mot de passe ne vit que dans ce champ : il est vidé à chaque envoi, et rien
 * d’ici n’est gardé sur le disque. `failure` : ce qui a arrêté une connexion par le navigateur.
 */
function OtherServerScreen(props: { address: string; failure?: string | null; onBack: () => void }) {
  const { address, failure, onBack } = props;
  const [server, setServer] = useState(address);
  const [user, setUser] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(failure ?? null);
  const secret = useRef<HTMLInputElement>(null);
  const where = useRef<HTMLInputElement>(null);
  const ready = !!server.trim() && !!user.trim() && !!password && !busy;
  const openBrowser = async () => {
    setBusy(true);
    setError(null);
    setPassword("");
    browserAddress = server;
    const refusal = await loginBrowser(server);
    if (!refusal) browserAddress = null;
    setBusy(false);
    setError(refusal);
    // Le bouton, éteint pendant l’attente, a perdu le focus : il va à ce qui se corrige.
    if (refusal) where.current?.focus();
  };
  return (
    <Card>
      <h1>Autre serveur</h1>
      <p>Connectez-vous à un serveur Matrix qui n’est pas Tchap, avec le compte que vous y avez.</p>
      <form
        className="welcome-form"
        onSubmit={async (e) => {
          e.preventDefault();
          if (!ready) return;
          setBusy(true);
          setError(null);
          const sent = password;
          browserAddress = null;
          setPassword("");
          const failure = await loginPassword(server, user, sent);
          setBusy(false);
          setError(failure);
          if (failure) secret.current?.focus();
        }}
      >
        <div>
          <label htmlFor="other-server" className="label">
            Adresse du serveur
          </label>
          <input
            ref={where}
            id="other-server"
            className="field"
            type="text"
            inputMode="url"
            required
            autoFocus={!address}
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
            placeholder="https://matrix.exemple.fr"
            value={server}
            onChange={(e) => setServer(e.target.value)}
          />
        </div>
        <div>
          <label htmlFor="other-user" className="label">
            Identifiant
          </label>
          <input
            id="other-user"
            className="field"
            type="text"
            required
            autoFocus={!!address}
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
            value={user}
            onChange={(e) => setUser(e.target.value)}
          />
        </div>
        <div>
          <label htmlFor="other-password" className="label">
            Mot de passe
          </label>
          <input
            ref={secret}
            id="other-password"
            className="field"
            type="password"
            required
            autoComplete="off"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
          <p className="field-hint">N’utilisez pas ici le mot de passe de votre compte Tchap.</p>
        </div>
        <ErrorBox text={error} />
        <button type="submit" className="btn btn-primary" disabled={!ready}>
          {busy ? "Connexion…" : "Se connecter"}
        </button>
        <div>
          <button
            type="button"
            className="btn btn-secondary"
            disabled={!server.trim() || busy}
            aria-describedby="other-browser"
            onClick={() => void openBrowser()}
          >
            Se connecter par le navigateur
          </button>
          <p id="other-browser" className="field-hint">
            Sans mot de passe à saisir ici : la page du serveur s’ouvre dans votre navigateur.
          </p>
        </div>
        <button type="button" className="btn btn-secondary" disabled={busy} onClick={onBack}>
          Retour
        </button>
      </form>
    </Card>
  );
}

/**
 * `url` : la page de connexion. Au bureau, l’écran la montre avec « Copier le lien » :
 * si le navigateur ne s’ouvre pas (#501), on la colle dans un navigateur, et le retour
 * vers Alpaga passe par le même lien. Pas au téléphone, où le navigateur s’ouvre toujours.
 */
export function WaitingBrowser({ homeserver, url }: { homeserver: string; url?: string | null }) {
  const name = TCHAP_SERVERS.find((s) => s.url === homeserver)?.name ?? homeserver;
  const [copied, setCopied] = useState<string | null>(null);
  const copy = () => {
    if (!url) return;
    copyText(url).then(
      () => setCopied("Lien copié. Collez-le dans la barre d’adresse de votre navigateur."),
      () => setCopied("Copie impossible : sélectionnez le lien et copiez-le."),
    );
  };
  return (
    <Card>
      <h1>Connexion en cours</h1>
      <p>
        Terminez la connexion dans la page qui vient de s’ouvrir dans votre navigateur (serveur {name}). À la fin,
        acceptez d’ouvrir Alpaga.
      </p>
      <div className="waiting">
        <div className="spinner" />
        <span>En attente du navigateur…</span>
      </div>
      <div className="welcome-form">
        {url && !IS_MOBILE && (
          <>
            <div>
              <label htmlFor="login-url" className="label">
                Le navigateur ne s’ouvre pas ? Ouvrez ce lien dans votre navigateur.
              </label>
              <input
                id="login-url"
                className="field"
                readOnly
                autoComplete="off"
                value={url}
                spellCheck={false}
                onFocus={(e) => e.currentTarget.select()}
              />
            </div>
            <button type="button" className="btn btn-secondary" onClick={copy}>
              Copier le lien
            </button>
            <p className="field-hint" role="status">
              {copied}
            </p>
          </>
        )}
        <button type="button" className="btn btn-secondary" onClick={cancelLogin}>
          Annuler
        </button>
      </div>
    </Card>
  );
}

function Waiting({ text }: { text: string }) {
  return (
    <div className="waiting">
      <div className="spinner" />
      <span>{text}</span>
    </div>
  );
}

/** Saisie de la clé de récupération du compte. */
function RecoveryForm({ error, onBack }: { error?: string | null; onBack: () => void }) {
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState(error);
  const other = useStore(onOtherServer);
  return (
    <form
      className="welcome-form"
      onSubmit={async (e) => {
        e.preventDefault();
        if (!key.trim()) return;
        setBusy(true);
        // Effacée pendant l’essai : la même phrase, rendue deux fois, est de nouveau annoncée.
        setRefusal(null);
        setRefusal(await recover(key));
        setBusy(false);
      }}
    >
      <div>
        <label htmlFor="recovery" className="label">
          Clé de récupération ou phrase de sécurité
        </label>
        <input
          id="recovery"
          required
          className="field"
          type="password"
          value={key}
          autoFocus
          autoComplete="off"
          spellCheck={false}
          placeholder="EsTc …"
          onChange={(e) => setKey(e.target.value)}
        />
        <p className="field-hint">
          {other
            ? "Vous l’avez enregistrée quand vous avez activé la sauvegarde de vos messages."
            : "Tchap vous l’a fait enregistrer quand vous avez activé la sauvegarde de vos messages."}{" "}
          Elle commence par « Es » : cherchez-la dans vos fichiers ou votre gestionnaire de mots de passe.
        </p>
      </div>
      <ErrorBox text={refusal} />
      <button type="submit" className="btn btn-primary" disabled={!key.trim() || busy}>
        {busy ? "Vérification…" : "Vérifier cette session"}
      </button>
      <button type="button" className="btn btn-secondary" onClick={onBack}>
        Retour
      </button>
    </form>
  );
}

/**
 * Étapes de la vérification avec un autre appareil. `onClose` : demande reçue dans l’app déjà
 * ouverte (#1725), dont la fenêtre se ferme à la fin.
 */
function VerificationSteps({ update, onClose }: { update: VerificationUpdate; onClose?: () => void }) {
  const received = useStore((s) => s.verificationReceived);
  const other = useStore(onOtherServer);
  switch (update.stage) {
    case "received":
      return (
        <div className="welcome-form">
          <p className="welcome-hint" style={{ overflowWrap: "anywhere" }}>
            L’appareil « {isolated(update.device)} », connecté à votre compte, demande une vérification. Acceptez-la
            seulement si vous venez de la lancer vous-même sur cet appareil.
          </p>
          <button type="button" className="btn btn-primary" onClick={acceptVerification}>
            Accepter
          </button>
          <button type="button" className="btn btn-secondary" onClick={cancelVerification}>
            Refuser
          </button>
        </div>
      );
    case "requested":
    case "accepted":
      return (
        <div className="welcome-form">
          <Waiting
            text={update.stage === "requested" ? "En attente de votre autre appareil…" : "Préparation de la comparaison…"}
          />
          {!received && (
            <p className="welcome-hint">
              {other
                ? "Ouvrez une autre session de votre compte, par exemple Element : une demande de vérification s’y affiche."
                : IS_MOBILE
                  ? "Ouvrez Tchap sur votre ordinateur ou sur un autre téléphone : une demande de vérification s’y affiche."
                  : "Ouvrez Tchap sur votre téléphone ou sur un autre ordinateur : une demande de vérification s’y affiche."}{" "}
              Acceptez-la.
            </p>
          )}
          <button type="button" className="btn btn-secondary" onClick={cancelVerification}>
            Annuler
          </button>
          {update.stage === "requested" && (
            <>
              {/* Un appareil qui ne connaît pas encore cette session (Tchap resté
                  en arrière-plan sur un téléphone) ignore la demande : une fois
                  Tchap ouvert là-bas, la renvoyer suffit. */}
              <p className="welcome-hint">
                {other
                  ? "Rien ne s’affiche ? Laissez l’autre session ouverte quelques secondes, puis renvoyez la demande."
                  : "Rien ne s’affiche ? Laissez Tchap ouvert sur l’autre appareil quelques secondes, puis renvoyez la demande."}
              </p>
              <button type="button" className="btn-link welcome-later" onClick={startVerification}>
                Renvoyer la demande
              </button>
            </>
          )}
        </div>
      );
    case "emojis":
      return (
        <div className="welcome-form">
          <p className="welcome-hint">Votre autre appareil affiche-t-il les mêmes emojis, dans le même ordre ?</p>
          <ol className="sas-emojis" aria-label="Emojis à comparer">
            {update.emojis.map((emoji, i) => (
              <li key={i}>
                <span className="sas-symbol" aria-hidden="true">
                  {emoji.symbol}
                </span>
                <span className="sas-label">{sasLabel(emoji)}</span>
              </li>
            ))}
          </ol>
          <button type="button" className="btn btn-primary" onClick={confirmVerification}>
            Ils correspondent
          </button>
          <button type="button" className="btn btn-secondary" onClick={rejectVerification}>
            Ils ne correspondent pas
          </button>
        </div>
      );
    case "confirmed":
      return (
        <div className="welcome-form">
          <Waiting text="En attente de la confirmation sur l’autre appareil…" />
          <button type="button" className="btn btn-secondary" onClick={cancelVerification}>
            Annuler
          </button>
        </div>
      );
    case "done":
      if (onClose)
        return (
          <div className="welcome-form">
            <p className="welcome-hint">Vérification réussie.</p>
            <button type="button" className="btn btn-primary" onClick={onClose}>
              Fermer
            </button>
          </div>
        );
      return <Waiting text="Session vérifiée. Récupération de vos messages…" />;
    case "cancelled":
      if (onClose)
        return (
          <div className="welcome-form">
            <ErrorBox text={update.reason} />
            <button type="button" className="btn btn-primary" onClick={onClose}>
              Fermer
            </button>
          </div>
        );
      return (
        <div className="welcome-form">
          <ErrorBox text={update.reason} />
          <button type="button" className="btn btn-primary" onClick={startVerification}>
            Réessayer
          </button>
          <button type="button" className="btn btn-secondary" onClick={cancelVerification}>
            Retour
          </button>
        </div>
      );
  }
}

/** Deux façons de vérifier : un autre appareil (le plus simple) ou la clé. */
function VerifySession({ error, onLater }: { error?: string | null; onLater: () => void }) {
  const verification = useStore((s) => s.verification);
  const [withKey, setWithKey] = useState(!!error);
  if (verification) return <VerificationSteps update={verification} />;
  if (withKey) return <RecoveryForm error={error} onBack={() => setWithKey(false)} />;
  return (
    <div className="welcome-form">
      <button type="button" className="btn btn-primary" onClick={startVerification}>
        Vérifier avec un autre appareil
      </button>
      <button type="button" className="btn btn-secondary" onClick={() => setWithKey(true)}>
        Saisir ma clé de récupération
      </button>
      <button type="button" className="btn-link welcome-later" onClick={onLater}>
        Plus tard
      </button>
    </div>
  );
}

/** Hors Tchap (#1726), sur ordinateur seulement : rien n’y parle de Tchap. */
const VERIFY_INTRO_ELSEWHERE =
  "Pour lire vos messages chiffrés sur cet ordinateur, confirmez que c’est bien vous : depuis une autre session de votre compte, par exemple Element, ou avec la clé de récupération de votre compte.";
const VERIFY_INTRO = IS_MOBILE
  ? "Pour lire vos messages chiffrés sur ce téléphone, confirmez que c’est bien vous : depuis un appareil où Tchap est déjà ouvert (votre ordinateur, par exemple), ou avec la clé de récupération de votre compte."
  : "Pour lire vos messages chiffrés sur cet ordinateur, confirmez que c’est bien vous : depuis un appareil où Tchap est déjà ouvert (votre téléphone, par exemple), ou avec la clé de récupération de votre compte.";

export function RecoveryScreen({ error }: { error?: string | null }) {
  const other = useStore(onOtherServer);
  return (
    <Card>
      <h1>Vérifiez cette session</h1>
      <p>{other ? VERIFY_INTRO_ELSEWHERE : VERIFY_INTRO}</p>
      <VerifySession error={error} onLater={skipRecovery} />
    </Card>
  );
}

/**
 * Même vérification, ouverte plus tard depuis l'application : session non vérifiée, ou clés
 * de l'ancien historique absentes de cet appareil (#551).
 */
export function RecoveryDialog() {
  const received = useStore((s) => s.session.kind === "ready" && s.verificationReceived);
  const show = useStore(
    (s) => s.showRecovery && s.session.kind === "ready" && (!s.session.verified || !!s.session.keysMissing),
  );
  if (received) return <ReceivedCard />;
  return show ? <RecoveryCard /> : null;
}

function RecoveryCard() {
  const card = useRef<HTMLDivElement>(null);
  useDialogFocus(card);
  const other = useStore(onOtherServer);
  return (
    <div className="overlay">
      <div
        ref={card}
        tabIndex={-1}
        className="welcome-card"
        role="dialog"
        aria-modal="true"
        aria-label="Vérifier cette session"
      >
        <Brand />
        <h1 style={{ margin: "0 0 6px", fontSize: 18 }}>Vérifiez cette session</h1>
        <p style={{ margin: "0 0 18px", color: "var(--muted)" }}>{other ? VERIFY_INTRO_ELSEWHERE : VERIFY_INTRO}</p>
        <VerifySession
          onLater={() => {
            cancelVerification();
            setState({ showRecovery: false });
          }}
        />
      </div>
    </div>
  );
}

/** Demande partie d’un autre appareil du compte (#1725), dans l’app déjà ouverte. */
function ReceivedCard() {
  const card = useRef<HTMLDivElement>(null);
  const update = useStore((s) => s.verification);
  // La fenêtre s’ouvre d’elle-même, peut-être en pleine saisie : le focus va sur elle, pas sur
  // « Accepter », qu’une touche Entrée ou Espace déjà partie choisirait.
  useEffect(() => card.current?.focus(), []);
  useDialogFocus(card, cancelVerification);
  if (!update) return null;
  return (
    <div className="overlay">
      <div
        ref={card}
        tabIndex={-1}
        className="welcome-card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="received-title"
        aria-describedby="received-steps"
        onKeyDown={(e) => {
          // Avant une fenêtre restée dessous, qui se fermerait à sa place.
          if (e.key !== "Escape") return;
          e.preventDefault();
          cancelVerification();
        }}
      >
        <Brand />
        <h1 id="received-title" style={{ margin: "0 0 6px", fontSize: 18 }}>
          Demande de vérification
        </h1>
        <div id="received-steps" aria-live="polite">
          <VerificationSteps update={update} onClose={cancelVerification} />
        </div>
      </div>
    </div>
  );
}
