// La barre d'onglets de la fenêtre.
//
// Le chat est le premier onglet, fixe. Une intégration ouvre un onglet de plus, ou en garde
// un épinglé d'un lancement à l'autre. Sans autre onglet que le chat, ce composant ne rend
// rien, et la page est celle d'avant.
//
// La page d'un onglet n'est pas dans cette page : le moteur la pose sous la barre, dans sa
// propre vue web (`src-tauri/src/coque.rs`). La barre lui dit où elle finit ; le moteur
// tient l'état et le renvoie par l'événement « coque ». Un onglet vide n'a pas de page :
// c'est la barre qui dessine son état vide, ici, sous elle.
//
// Structure, pour le motif « onglets » de l'ARIA : la liste (`tablist`) n'a pour enfants,
// dans la page, que des onglets. Les deux boutons de chaque onglet, épingler et fermer,
// vivent à côté, dans une seconde rangée que la grille pose sur la première : chacun
// tombe sur la fin de son onglet, se clique en un geste, et se lit avec un nom complet.
// Un bouton ne peut être ni dans un `role="tab"`, ni dans la liste.

import { type CSSProperties, type KeyboardEvent, StrictMode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { IconAlert, IconChevron, IconClose, IconDoc, IconGrid, IconMessage, IconPin, IconVideo } from "../components/icons";
import { focusComposer } from "../lib/focus";
import { isTauri } from "../lib/links";
import { announce, markCurrentRead, setChatCovered, useStore } from "../lib/store";
import { IS_MOBILE } from "../mobile/platform";
import { SIMULEE, moteur, simulation } from "./moteur";
import type { Simulation } from "./simulation";
import {
  ATTENTION,
  CHAT,
  type EtatCoque,
  type EtatOnglet,
  SANS_ONGLET,
  SANS_SUITE,
  type Suite,
  aUneVue,
  annonceEpingle,
  annonceFermeture,
  barreVisible,
  detailSansAlerte,
  geste,
  nomDeLOnglet,
  nomDuChat,
  nomEpingler,
  nomFermer,
  ongletActif,
  pastille,
  titreDeFenetre,
  voisin,
} from "./onglets";
import "./coque.css";

const WINDOWS = isTauri() && !IS_MOBILE && /Win/.test(navigator.platform);

/** Monte la barre d'onglets à côté du chat, hors de sa racine. Sur Mac et sous Windows. */
export function monterCoque() {
  const app = WINDOWS || (isTauri() && !IS_MOBILE && /Mac/.test(navigator.platform));
  if (!app && !SIMULEE) return;
  const hote = document.createElement("div");
  hote.id = "coque";
  document.body.insertBefore(hote, document.getElementById("root"));
  createRoot(hote).render(
    <StrictMode>
      <Coque />
    </StrictMode>,
  );
}

const chat = () => document.getElementById("root");
const idOnglet = (id: string) => `coque-onglet-${id}`;
const idPanneau = (id: string) => `coque-panneau-${id}`;
const sombre = () => document.documentElement.dataset.theme === "dark";
const reduit = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
/** Amène un onglet à l'écran. */
const montrer = (id: string) => document.getElementById(idOnglet(id))?.scrollIntoView({ block: "nearest", inline: "nearest" });

/** L'icône d'un onglet, par son nom dans le jeu de l'app. */
function Icone({ nom }: { nom: string }) {
  if (nom === "video") return <IconVideo size={15} />;
  if (nom === "grille") return <IconGrid size={15} />;
  if (nom === "note") return <IconDoc size={15} />;
  return <IconMessage size={15} />;
}

/** L'état des onglets, lu au montage puis suivi ; et de quoi le relire. */
function useEtat(): [EtatCoque, () => void] {
  const [etat, setEtat] = useState<EtatCoque>(SANS_ONGLET);
  const monte = useRef(true);
  const relire = useRef(() => void moteur.etat().then((next) => monte.current && setEtat(next))).current;
  useEffect(() => {
    monte.current = true;
    relire();
    const stop = moteur.suivre(setEtat);
    return () => {
      monte.current = false;
      stop();
    };
  }, [relire]);
  return [etat, relire];
}

/** Ce qu'il faut dire après le prochain changement d'état, et où mettre le focus. */
interface Attente {
  /** Le geste vient de la barre : le focus y reste. */
  parLaBarre: boolean;
  /** L'onglet de la barre où il va : le voisin de gauche de celui qu'on ferme. */
  vers?: string;
}

function Coque() {
  const [etat, relire] = useEtat();
  const nonLus = useStore((s) => s.channels.filter((c) => !c.invited && (c.unread || c.mentions > 0)).length);
  const visible = barreVisible(etat);
  const actif = ongletActif(etat);
  const recouvert = visible && actif.id !== CHAT;
  const barre = useRef<HTMLDivElement>(null);
  const rangee = useRef<HTMLDivElement>(null);
  /** L'onglet où le clavier s'arrête dans la barre : celui devant, ou celui qu'une flèche a atteint. */
  const [pointe, setPointe] = useState(actif.id);
  /** Le chat a demandé l'attention pendant qu'un onglet le recouvrait. */
  const [attention, setAttention] = useState(false);
  /** Ce que la barre annonce elle-même : l'annonceur du chat est inerte quand il est recouvert. */
  const [annonce, setAnnonce] = useState("");
  const attente = useRef<Attente>({ parLaBarre: false });

  const dire = (message: string) => {
    if (chat()?.inert) setAnnonce((precedent) => (precedent === message ? `${message}\u00a0` : message));
    else announce(message);
  };

  // L'arrêt du clavier suit l'onglet devant, et ne pointe jamais un onglet disparu.
  useEffect(() => {
    setPointe(actif.id);
  }, [actif.id]);
  const arret = etat.onglets.some((o) => o.id === pointe) ? pointe : actif.id;

  // La barre prend sa place en haut de la fenêtre, et le chat descend.
  useLayoutEffect(() => {
    document.documentElement.classList.toggle("coque-ouverte", visible);
    return () => document.documentElement.classList.remove("coque-ouverte");
  }, [visible]);

  // Le moteur pose la page d'un onglet sous la barre : on lui dit où elle finit, dans les
  // unités de cette page, qui changent avec la taille du texte.
  useLayoutEffect(() => {
    if (!visible) return;
    const mesurer = () => {
      const bas = barre.current?.getBoundingClientRect().bottom;
      if (bas) moteur.placer(bas, window.innerHeight);
    };
    mesurer();
    window.addEventListener("resize", mesurer);
    return () => window.removeEventListener("resize", mesurer);
  }, [visible]);

  // La rangée déborde : l'onglet devant vient à l'écran, et ses bords disent s'il en reste
  // de chaque côté.
  const [bords, setBords] = useState({ avant: false, apres: false });
  /** L'onglet que la souris survole, lui ou ses boutons. */
  const [survol, setSurvol] = useState<string | null>(null);
  const border = () => {
    const el = rangee.current;
    if (!el) return;
    // Le chat reste collé à gauche : un onglet amené à l'écran s'arrête après lui.
    const chatLargeur = document.getElementById(idOnglet(CHAT))?.offsetWidth ?? 0;
    el.style.setProperty("--chat", `${chatLargeur}px`);
    const next = { avant: el.scrollLeft > 1, apres: el.scrollLeft + el.clientWidth < el.scrollWidth - 1 };
    setBords((now) => (now.avant === next.avant && now.apres === next.apres ? now : next));
  };
  const deborde = bords.avant || bords.apres;
  useLayoutEffect(() => {
    if (!visible) return;
    // Quand l'onglet devant change, et quand les boutons de défilement apparaissent (ils
    // prennent de la place) ; pas à chaque défilement, qui ramènerait toujours à lui.
    montrer(actif.id);
    border();
    window.addEventListener("resize", border);
    return () => window.removeEventListener("resize", border);
  }, [visible, actif.id, etat.onglets.length, deborde]);

  // Le chat recouvert : hors du clavier et des lecteurs d'écran, et rien n'y est lu.
  useLayoutEffect(() => {
    const root = chat();
    if (root) root.inert = recouvert;
    setChatCovered(recouvert);
    return () => {
      if (root) root.inert = false;
      setChatCovered(false);
    };
  }, [recouvert]);

  // Le titre de la fenêtre suit l'onglet devant. Le chat continue d'écrire le sien : on le
  // retient, pour le remettre au retour.
  useEffect(() => {
    if (!recouvert) return;
    const balise = document.querySelector("title");
    const titre = titreDeFenetre(actif.titre);
    let duChat = document.title;
    document.title = titre;
    const suivi = new MutationObserver(() => {
      if (document.title === titre) return;
      duChat = document.title;
      document.title = titre;
    });
    if (balise) suivi.observe(balise, { childList: true, characterData: true, subtree: true });
    return () => {
      suivi.disconnect();
      document.title = duChat;
    };
  }, [recouvert, actif.titre]);

  // Le chat demande l'attention pendant qu'un onglet le recouvre : son onglet prend une
  // marque, dite en mots, et on l'annonce. Le focus ne bouge pas. Elle tombe au retour.
  useEffect(() => {
    if (!recouvert) return setAttention(false);
    return moteur.attention(() => {
      setAttention(true);
      dire(`Chat\u00a0: ${ATTENTION}.`);
    });
  }, [recouvert]);

  // Ce qui change d'un état au suivant : ce qu'on annonce, et où va le focus.
  const avant = useRef(etat);
  useEffect(() => {
    const precedent = avant.current;
    avant.current = etat;
    if (precedent === etat) return;
    const { parLaBarre, vers } = attente.current;
    attente.current = { parLaBarre: false };
    const etaitRecouvert = barreVisible(precedent) && ongletActif(precedent).id !== CHAT;
    // Retour au chat : ce qui est sous les yeux est lu.
    if (etaitRecouvert && !recouvert) markCurrentRead();

    const fermes = precedent.onglets.filter((o) => !etat.onglets.some((n) => n.id === o.id) && o.id !== CHAT);
    fermes.forEach((o) => dire(annonceFermeture(o)));
    for (const onglet of etat.onglets) {
      const ancien = precedent.onglets.find((o) => o.id === onglet.id);
      if (!ancien) continue;
      if (onglet.alerte && onglet.alerte !== ancien.alerte) dire(`Onglet ${onglet.titre}\u00a0: ${onglet.alerte}.`);
      if (onglet.epingle !== ancien.epingle) dire(annonceEpingle(onglet, onglet.epingle));
      // La page a fini d'elle-même, et l'onglet épinglé reste : on dit ce qu'il montre.
      if (ancien.etat !== "vide" && onglet.etat === "vide" && onglet.vide) dire(`${onglet.titre}\u00a0: ${onglet.vide.phrase}`);
    }

    // L'onglet devant a changé, un onglet s'est fermé, ou la page de l'onglet devant a fini
    // et laisse son état vide.
    const ancienActif = ongletActif(precedent);
    const vide = ancienActif.id === actif.id && ancienActif.etat !== "vide" && actif.etat === "vide";
    const change = ancienActif.id !== actif.id || fermes.length > 0 || vide;
    if (!change) return;
    if (parLaBarre && visible) {
      // Le geste vient de la barre : le focus y reste, sur le voisin de gauche de l'onglet
      // fermé, sinon sur l'onglet devant.
      const cible = vers && etat.onglets.some((o) => o.id === vers) ? vers : actif.id;
      document.getElementById(idOnglet(cible))?.focus();
    } else if (actif.id === CHAT) {
      focusComposer();
    } else if (actif.etat === "vide") {
      document.getElementById(idPanneau(actif.id))?.focus();
    }
    // Sinon la page de l'onglet est une vue du moteur : c'est lui qui lui donne le focus.
  }, [etat]);

  // Un choix de la barre des menus (« Aller à… », « Réglages… ») s'adresse au chat : il
  // revient devant, tout de suite, pour que la fenêtre qui s'ouvre prenne le focus.
  useEffect(() => {
    return moteur.menu(() => {
      const root = chat();
      if (root) root.inert = false;
      moteur.activer(CHAT);
    });
  }, []);

  // La page d'un onglet rend le focus à la barre : Maj+Tab à son début ramène au dernier
  // bouton de la barre, Tab à sa fin au premier.
  useEffect(() => {
    return moteur.retour((bout) => {
      const arrets = [...(barre.current?.querySelectorAll<HTMLElement>('[tabindex="0"]') ?? [])];
      (bout === "debut" ? arrets[arrets.length - 1] : arrets[0])?.focus();
    });
  }, []);

  // Sous Windows, il n'y a pas de barre de menus pour porter les touches des onglets.
  useEffect(() => {
    if (!WINDOWS) return;
    const touche = (e: globalThis.KeyboardEvent) => {
      const voulu = geste(e, avant.current);
      if (!voulu) return;
      e.preventDefault();
      e.stopPropagation();
      if (voulu === "rien") return;
      if ("activer" in voulu) moteur.activer(voulu.activer);
      // Une touche tenue ne ferme pas un onglet après l'autre.
      else if (!e.repeat) moteur.fermer(voulu.fermer);
    };
    window.addEventListener("keydown", touche, true);
    return () => window.removeEventListener("keydown", touche, true);
  }, []);

  // Simulation : les touches que le menu de l'app porte dans l'app.
  useEffect(() => {
    const simulee = simulation;
    if (!simulee) return;
    const touche = (e: globalThis.KeyboardEvent) => {
      const seul = !e.altKey && !e.shiftKey;
      if (e.ctrlKey && !e.metaKey && !e.altKey && e.key === "Tab") simulee.tourner(e.shiftKey ? -1 : 1);
      else if (e.ctrlKey && !e.metaKey && seul && e.key.toLowerCase() === "w") moteur.fermer(simulee.etat().actif);
      else if (e.metaKey && !e.ctrlKey && seul && /^[1-9]$/.test(e.key)) simulee.allerAu(Number(e.key));
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", touche, true);
    return () => window.removeEventListener("keydown", touche, true);
  }, []);

  // Sans autre onglet que le chat : rien, pas même une zone d'annonce. Réglage décoché en
  // cours de route, la barre reste montée et ne rend plus rien.
  if (!visible) return null;

  const activer = (id: string) => {
    attente.current = { parLaBarre: true };
    moteur.activer(id);
  };
  const fermer = (onglet: EtatOnglet) => {
    const index = etat.onglets.findIndex((o) => o.id === onglet.id);
    attente.current = { parLaBarre: true, vers: etat.onglets[index - 1]?.id };
    moteur.fermer(onglet.id);
  };
  const surLOnglet = (e: KeyboardEvent, index: number) => {
    const onglet = etat.onglets[index];
    if ((e.key === "Delete" || e.key === "Backspace") && onglet.fermable) {
      e.preventDefault();
      return fermer(onglet);
    }
    const suivant = voisin(index, e.key, etat.onglets.length);
    if (suivant === null) return;
    e.preventDefault();
    const cible = etat.onglets[suivant];
    // Le focus déplace l'arrêt du clavier (`onFocus`), et l'onglet vient à l'écran.
    document.getElementById(idOnglet(cible.id))?.focus();
    montrer(cible.id);
  };
  // Tab, depuis le dernier arrêt de la barre : le focus entre dans la page de l'onglet
  // devant, quand c'est une vue du moteur. Le chat, recouvert, n'a rien à lui offrir ; un
  // état vide est dans cette page, le navigateur y va seul.
  const versLaPage = (e: KeyboardEvent) => {
    if (e.key !== "Tab" || e.shiftKey || !aUneVue(actif)) return;
    const arrets = [...(barre.current?.querySelectorAll<HTMLElement>('[tabindex="0"]') ?? [])];
    if (arrets[arrets.length - 1] !== e.target) return;
    e.preventDefault();
    moteur.entrer();
  };
  // La molette fait défiler la barre quand elle déborde.
  const defiler = (e: React.WheelEvent) => {
    if (rangee.current && Math.abs(e.deltaY) > Math.abs(e.deltaX)) rangee.current.scrollLeft += e.deltaY;
  };

  // Les deux boutons « Onglets précédents » et « Onglets suivants » : pour la souris sans
  // pavé tactile. Le clavier a les flèches, et le focus amène l'onglet à l'écran.
  const avancer = (sens: 1 | -1) => {
    const el = rangee.current;
    if (el) el.scrollBy({ left: sens * Math.max(160, el.clientWidth * 0.6), behavior: reduit() ? "auto" : "smooth" });
  };

  // L'épingle d'un onglet n'a sa place à elle que s'il est devant ou épinglé ; sinon elle
  // ne se montre qu'au survol et au focus, par-dessus la fin du titre.
  const epingleFixe = (onglet: EtatOnglet) => onglet.epinglable && (onglet.epingle || onglet.id === actif.id);

  const ongletDe = (onglet: EtatOnglet, index: number) => {
    const estChat = onglet.id === CHAT;
    const devant = onglet.id === actif.id;
    const nom = estChat ? nomDuChat(nonLus, attention) : nomDeLOnglet(onglet);
    const badge = pastille(estChat ? nonLus : onglet.pastille);
    const detail = detailSansAlerte(onglet);
    return (
      <button
        key={onglet.id}
        type="button"
        role="tab"
        id={idOnglet(onglet.id)}
        className="coque-onglet"
        data-chat={estChat || undefined}
        data-fermable={onglet.fermable || undefined}
        data-epingle={epingleFixe(onglet) || undefined}
        aria-selected={devant}
        aria-controls={onglet.etat === "vide" && devant ? idPanneau(onglet.id) : undefined}
        aria-label={nom}
        title={nom}
        tabIndex={onglet.id === arret ? 0 : -1}
        style={{ gridColumn: index + 1 }}
        onClick={() => activer(onglet.id)}
        onKeyDown={(e) => surLOnglet(e, index)}
        onFocus={() => setPointe(onglet.id)}
        onMouseEnter={() => setSurvol(onglet.id)}
      >
        <Icone nom={onglet.icone} />
        <span className="coque-titre" aria-hidden="true">
          {onglet.titre}
        </span>
        {detail && (
          <span className="coque-detail" aria-hidden="true">
            {detail}
          </span>
        )}
        {/* Ce qui ne va pas : un signe et son texte, jamais la couleur seule. */}
        {onglet.alerte && (
          <span className="coque-alerte" aria-hidden="true">
            <IconAlert size={13} />
            {onglet.alerte}
          </span>
        )}
        {estChat && attention && (
          <span className="coque-marque" aria-hidden="true">
            <IconAlert size={13} />
          </span>
        )}
        {badge && (
          <span className="coque-pastille" aria-hidden="true">
            {badge}
          </span>
        )}
      </button>
    );
  };

  // Les deux boutons d'un onglet, épingler et fermer : à côté de la liste, pas dedans. La
  // grille les pose sur la fin de leur onglet.
  const outilsDe = (onglet: EtatOnglet, index: number) => {
    if (!onglet.epinglable && !onglet.fermable) return null;
    const ici = onglet.id === arret;
    return (
      <div
        key={onglet.id}
        className="coque-outils-de"
        data-ici={ici || undefined}
        data-survol={survol === onglet.id || undefined}
        style={{ gridColumn: index + 1 }}
        onMouseEnter={() => setSurvol(onglet.id)}
      >
        {onglet.epinglable && (
          <button
            type="button"
            className="coque-outil coque-epingle"
            data-fixe={epingleFixe(onglet) || undefined}
            aria-pressed={onglet.epingle}
            aria-label={nomEpingler(onglet)}
            title={onglet.epingle ? `Désépingler l’onglet ${onglet.titre}` : nomEpingler(onglet)}
            tabIndex={ici ? 0 : -1}
            onFocus={() => setPointe(onglet.id)}
            onClick={() => moteur.epingler(onglet.id, !onglet.epingle)}
          >
            <IconPin size={13} />
          </button>
        )}
        {onglet.fermable && (
          <button
            type="button"
            className="coque-outil"
            aria-label={nomFermer(onglet)}
            title={nomFermer(onglet)}
            tabIndex={ici ? 0 : -1}
            onFocus={() => setPointe(onglet.id)}
            onClick={() => fermer(onglet)}
          >
            <IconClose size={13} />
          </button>
        )}
      </div>
    );
  };

  return (
    <>
      <div className="coque" ref={barre} data-tauri-drag-region inert={etat.pleinEcran} onKeyDown={versLaPage}>
        <div
          className="coque-rangee"
          ref={rangee}
          onWheel={defiler}
          onScroll={border}
          onMouseLeave={() => setSurvol(null)}
          data-avant={bords.avant || undefined}
          data-apres={bords.apres || undefined}
          style={{ "--colonnes": etat.onglets.length } as CSSProperties}
        >
          {/* La liste ne contient que des onglets : c'est le motif « onglets » de l'ARIA. */}
          <div className="coque-liste" role="tablist" aria-label="Onglets d’Alpaga" aria-orientation="horizontal">
            {etat.onglets.map(ongletDe)}
          </div>
          <div className="coque-outils">{etat.onglets.map(outilsDe)}</div>
        </div>
        {/* La barre déborde : deux boutons pour la souris, sans pavé tactile. */}
        {deborde && (
          <div className="coque-defilement">
            <button
              type="button"
              className="coque-outil"
              aria-label="Onglets précédents"
              title="Onglets précédents"
              tabIndex={-1}
              disabled={!bords.avant}
              onClick={() => avancer(-1)}
            >
              <span className="coque-retourne">
                <IconChevron size={12} />
              </span>
            </button>
            <button
              type="button"
              className="coque-outil"
              aria-label="Onglets suivants"
              title="Onglets suivants"
              tabIndex={-1}
              disabled={!bords.apres}
              onClick={() => avancer(1)}
            >
              <IconChevron size={12} />
            </button>
          </div>
        )}
      </div>
      {actif.id !== CHAT && actif.etat === "vide" && <Vide key={actif.id} onglet={actif} relire={relire} />}
      {simulation && aUneVue(actif) && <PageSimulee onglet={actif} simulee={simulation} />}
      <div className="coque-annonce" role="status" aria-live="polite">
        {annonce}
      </div>
    </>
  );
}

/**
 * L'état vide d'un onglet : aucune page n'est chargée. La phrase et les actions viennent du
 * moteur ; une action peut répondre par une question, à laquelle on répond par une autre.
 */
function Vide({ onglet, relire }: { onglet: EtatOnglet; relire: () => void }) {
  const [suite, setSuite] = useState<Suite>(SANS_SUITE);
  const [erreur, setErreur] = useState<string | null>(null);
  const [occupe, setOccupe] = useState(false);
  const question = useRef<HTMLDivElement>(null);
  // Ce que l'état vide propose change sans geste (de quoi s'ouvrir arrive, ou disparaît) : relu
  // au moteur toutes les 4 secondes tant qu'il est affiché. Aucune demande au réseau.
  useEffect(() => {
    const minuterie = window.setInterval(relire, 4000);
    return () => window.clearInterval(minuterie);
  }, [relire]);
  // La question posée avant d'aller plus loin prend le focus, une fois.
  useEffect(() => {
    if (suite.phrase) question.current?.focus();
  }, [suite.phrase]);
  const agir = (action: string) => {
    setErreur(null);
    setSuite(SANS_SUITE);
    setOccupe(true);
    moteur
      .agir(onglet.id, action, sombre())
      .then(setSuite, (e) => setErreur(String(e)))
      .finally(() => setOccupe(false));
  };
  const proposees = onglet.vide?.actions ?? [];
  return (
    <div
      className="coque-panneau"
      role="tabpanel"
      id={idPanneau(onglet.id)}
      aria-labelledby={idOnglet(onglet.id)}
      tabIndex={0}
    >
      <div className="coque-vide">
        <span className="coque-vide-icone" aria-hidden="true">
          <Icone nom={onglet.icone} />
        </span>
        <p className="coque-vide-phrase">{onglet.vide?.phrase}</p>
        {suite.phrase ? (
          // Une question avant d'aller plus loin : elle prend le focus, Échap l'annule.
          <div
            className="coque-vide-question"
            role="group"
            aria-label="Avant de continuer"
            tabIndex={-1}
            ref={question}
            onKeyDown={(e) => {
              if (e.key !== "Escape") return;
              e.stopPropagation();
              setSuite(SANS_SUITE);
              document.getElementById(idPanneau(onglet.id))?.focus();
            }}
          >
            <p role="alert">{suite.phrase}</p>
            <div className="coque-vide-actions">
              {suite.actions.map((action, index) => (
                <button
                  key={action.id}
                  type="button"
                  className={`btn${index === 0 ? " btn-primary" : ""}`}
                  disabled={occupe}
                  onClick={() => agir(action.id)}
                >
                  {action.libelle}
                </button>
              ))}
            </div>
          </div>
        ) : (
          <>
            {/* Toujours en place, pour que le lecteur d’écran annonce l’erreur. */}
            <p className="coque-vide-suite" role="alert">
              {erreur ?? onglet.echec}
            </p>
            {/* Les actions proposées ont toutes le même poids. */}
            {proposees.length > 0 && (
              <div className="coque-vide-actions">
                {proposees.map((action) => (
                  <button
                    key={action.id}
                    type="button"
                    className="btn btn-primary"
                    disabled={occupe}
                    onClick={() => agir(action.id)}
                  >
                    {action.libelle}
                  </button>
                ))}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}

/**
 * Simulation dans le navigateur : la place de la page d'un onglet, que le moteur pose dans
 * l'app. Elle fait ce que la vraie page fait pour la barre : finir d'elle-même, et rendre le focus
 * à la barre par Tab et Maj+Tab.
 */
function PageSimulee({ onglet, simulee }: { onglet: EtatOnglet; simulee: Simulation }) {
  return (
    <div className="coque-simulation">
      <p>Page de l’onglet {onglet.titre} (simulation)</p>
      <button
        type="button"
        className="btn"
        onClick={() => simulee.finir(onglet.id)}
        onKeyDown={(e) => {
          if (e.key !== "Tab") return;
          e.preventDefault();
          simulee.rendre(e.shiftKey ? "debut" : "fin");
        }}
      >
        Arrêter dans la page
      </button>
    </div>
  );
}
