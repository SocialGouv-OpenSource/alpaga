// La page : ce qu'elle montre de l'appel. Tout texte venu d'ailleurs passe par `textContent`.

import { Track, type Participant, type TrackPublication } from "livekit-client";
import type { MatrixRTCSession } from "matrix-js-sdk/lib/matrixrtc/index";
import type { Call, Phase } from "./call";
import type { Discard } from "./keys";
import { withoutTrailingSlashes, type Settings } from "./settings";

const BUTTONS = ["join", "microphone", "camera", "sound", "leave"] as const;

export function say(phase: Phase): string {
  switch (phase.name) {
    case "loading":
      return "Chargement…";
    case "ready":
      return "Vous n’êtes pas encore dans l’appel.";
    case "joining":
      return "Connexion à l’appel…";
    case "inside":
      return "Vous êtes dans l’appel";
    case "reconnecting":
      return "Reconnexion…";
    case "left":
      return "Vous avez quitté l’appel.";
    case "over":
      return "L’appel est terminé. Vous pouvez fermer l’onglet.";
    case "lost":
      return `${phase.why} Vous n’êtes plus dans l’appel.`;
    case "refused":
      return `${phase.why} Vous n’êtes pas dans l’appel.`;
  }
}

/** Le titre et la précision du milieu de l'écran, hors de l'appel. */
function centre(phase: Phase): [title: string, why: string] {
  switch (phase.name) {
    case "ready":
      return ["Rejoindre l’appel", ""];
    case "left":
      return ["Vous avez quitté l’appel.", ""];
    case "over":
      return ["L’appel est terminé.", "Vous pouvez fermer l’onglet."];
    case "lost":
      return ["Vous n’êtes plus dans l’appel.", phase.why];
    case "refused":
      return ["Vous n’êtes pas dans l’appel.", phase.why];
    default:
      return ["", ""];
  }
}

/** Ce que les cases de l'entrée annoncent. */
function hint(microphone: boolean, camera: boolean): string {
  if (microphone && camera) return "Les autres vous entendront et vous verront dès que vous aurez rejoint.";
  if (microphone) {
    return "Les autres vous entendront dès que vous aurez rejoint. La caméra reste éteinte tant que vous ne l’ouvrez pas.";
  }
  if (camera) return "Les autres vous verront dès que vous aurez rejoint. Le micro reste éteint tant que vous ne l’ouvrez pas.";
  return "Votre micro et votre caméra restent éteints tant que vous ne les ouvrez pas.";
}

const people = (count: number) => `${count} personne${count > 1 ? "s" : ""}`;

/** Un écran partagé et son son : ils vont dans la vignette de l'écran, pas dans celle de la personne. */
const ofScreen = (publication: TrackPublication) =>
  publication.source === Track.Source.ScreenShare || publication.source === Track.Source.ScreenShareAudio;

/** Ce participant partage un écran, qu'on le montre ou non. */
const sharing = (participant: Participant) =>
  [...participant.trackPublications.values()].some((one) => one.source === Track.Source.ScreenShare && !one.isMuted);

interface Shown {
  participants: () => MatrixRTCSession["memberships"];
  nameOf: (user: string) => string | undefined;
  settings: Settings;
  service: string;
  knows: (identity: string) => boolean;
  /** Pourquoi le moteur a écarté la clé de cet appareil, s'il l'a fait. */
  discarded: (user: string, device: string) => Discard | undefined;
  /** Le nom du canal, quand on le sait. */
  room: () => string | undefined;
}

/** Ce qu'une vignette montre d'un participant. */
interface Tile {
  name: string;
  initials: string;
  /** Pourquoi on ne le voit ni ne l'entend. */
  message?: string;
  masked?: boolean;
  microphone?: boolean;
  camera?: boolean;
  speaking?: boolean;
}

export class Screen {
  private readonly tiles = new Map<string, HTMLLIElement>();
  /** Les écrans partagés, à part : un écran n'est pas une personne. */
  private readonly screens = new Map<string, HTMLLIElement>();
  /** Qui partage, parmi les écrans déjà montrés, pour n'annoncer que le début et la fin. */
  private readonly shares = new Map<string, string>();
  /** La piste que joue chaque élément, pour l'en détacher. */
  private readonly playing = new WeakMap<HTMLMediaElement, { detach(element: HTMLMediaElement): unknown }>();
  /** Qui était là au dernier affichage, pour annoncer les arrivées et les départs. */
  private here?: Map<string, string>;

  constructor(
    private readonly page: Document,
    private readonly call: Call,
    private readonly shown: Shown,
  ) {
    this.button("join").onclick = () =>
      void call.join({ microphone: this.box("with-microphone").checked, camera: this.box("with-camera").checked });
    this.button("leave").onclick = () => void call.end();
    this.button("microphone").onclick = () => void call.toggle("microphone");
    this.button("camera").onclick = () => void call.toggle("camera");
    this.button("sound").onclick = () => this.startSound();
    this.box("with-microphone").onchange = this.box("with-camera").onchange = () => this.render();
    // Un clic débloque le son que le navigateur retient.
    page.addEventListener("click", () => this.startSound());
  }

  render(): void {
    const { phase, room, sending, problem } = this.call;
    const inCall = phase.name === "inside" || phase.name === "reconnecting";
    const parted = phase.name === "left" || phase.name === "lost" || phase.name === "refused";
    const others = this.others().length;
    // Sans personne dans l'appel, on n'y retourne pas : ce serait en lancer un autre.
    const nobody = parted && others === 0;
    const again = parted && !nobody;
    // Parti d'un appel que plus personne ne tient, il est terminé.
    const told: Phase = nobody && phase.name === "left" ? { name: "over" } : phase;
    const channel = this.shown.room();
    this.text("heading", channel ? `Appel de groupe · #${channel}` : "Appel de groupe");
    this.text("status", say(told));
    // Hors de l'appel, le milieu de l'écran dit déjà la même chose.
    this.page.getElementById("status")!.classList.toggle("cache", parted || told.name === "over");
    this.text("problem", problem);
    const visible: Record<(typeof BUTTONS)[number], boolean> = {
      join: phase.name === "ready" || again,
      microphone: inCall,
      camera: inCall,
      sound: inCall && !!room && !room.canPlaybackAudio,
      leave: inCall || phase.name === "joining",
    };
    const focused = this.page.activeElement;
    for (const id of BUTTONS) this.button(id).hidden = !visible[id];
    this.page.getElementById("controls")!.hidden = !visible.leave;
    this.page.getElementById("muted-sound")!.hidden = !visible.sound;
    this.page.getElementById("network")!.hidden = phase.name !== "reconnecting";
    this.button("join").textContent = again ? "Rejoindre à nouveau" : "Rejoindre";
    this.device("microphone", sending.microphone, "Couper le micro", "Ouvrir le micro");
    this.device("camera", sending.camera, "Couper la caméra", "Ouvrir la caméra");
    this.renderCentre(told, visible.join, others);
    // Un bouton qui disparaît emporte le clavier avec lui : il passe au premier qui reste.
    if (focused instanceof HTMLButtonElement && focused.hidden) {
      const next = BUTTONS.find((id) => visible[id]);
      if (next) this.button(next).focus();
    }
    const shared = this.renderTiles(inCall || phase.name === "joining");
    this.text("head-count", inCall ? ` · ${people(this.tiles.size)}` : "");
    this.announce(inCall, shared);
  }

  private renderCentre(phase: Phase, joinable: boolean, others: number): void {
    const [title, why] = centre(phase);
    this.page.getElementById("center")!.hidden = !title;
    this.text("title", title);
    const count = others ? `${people(others)} ${others > 1 ? "sont" : "est"} dans l’appel.` : "";
    this.text("why", phase.name === "ready" ? count : why);
    this.page.getElementById("entry")!.hidden = !joinable;
    this.text("hint", joinable ? hint(this.box("with-microphone").checked, this.box("with-camera").checked) : "");
  }

  private device(id: "microphone" | "camera", open: boolean, cut: string, reopen: string): void {
    const button = this.button(id);
    button.classList.toggle("coupe", !open);
    const label = button.querySelector("span")!;
    const said = open ? cut : reopen;
    if (label.textContent !== said) label.textContent = said;
  }

  /** Les autres présences de l'appel, vues du salon. */
  private others() {
    const { user, device } = this.shown.settings;
    return this.shown.participants().filter((member) => !(member.userId === user && member.deviceId === device));
  }

  private nameOf(user: string): string {
    return this.shown.nameOf(user) ?? "Participant";
  }

  /** Les arrivées, les départs et les partages d'écran, pour le lecteur d'écran. Pas la prise de parole. */
  private announce(inCall: boolean, shared: string[]): void {
    if (!inCall) {
      this.here = undefined;
      this.shares.clear();
      return;
    }
    const now = new Map(this.others().map((member) => [`${member.userId} ${member.deviceId}`, this.nameOf(member.userId!)]));
    const said: string[] = [];
    // La première liste est celle qu'on trouve en entrant.
    if (this.here) {
      const before = this.here;
      said.push(
        ...[...now].filter(([key]) => !before.has(key)).map(([, name]) => `${name} a rejoint l’appel.`),
        ...[...before].filter(([key]) => !now.has(key)).map(([, name]) => `${name} a quitté l’appel.`),
      );
    }
    this.here = now;
    said.push(...shared);
    if (said.length) this.text("announce", said.join(" "));
  }

  /**
   * Un écran montré pour la première fois commence à être partagé. Il cesse quand sa piste
   * disparaît, et non quand on le cache : la vignette de la personne dit alors pourquoi.
   */
  private announced(shown: Map<string, string>, published: Set<string>): string[] {
    const said: string[] = [];
    for (const [identity, name] of shown) {
      if (!this.shares.has(identity)) said.push(`${name} partage son écran.`);
      this.shares.set(identity, name);
    }
    for (const [identity, name] of this.shares) {
      if (published.has(identity)) continue;
      said.push(`${name} ne partage plus son écran.`);
      this.shares.delete(identity);
    }
    return said;
  }

  /** Rend ce qu'il y a à annoncer des partages d'écran. */
  private renderTiles(inCall: boolean): string[] {
    const room = inCall ? this.call.room : undefined;
    const present = new Set<string>();
    const screens = new Set<string>();
    const shown = new Map<string, string>();
    const published = new Set<string>();
    let mine: string | undefined;
    if (room?.localParticipant.identity) {
      const local = room.localParticipant;
      mine = local.identity;
      present.add(mine);
      const { user, device } = this.shown.settings;
      this.tile(mine, { name: "Vous", initials: "VO", ...this.media(local, user, device) }, local);
    }
    for (const member of inCall ? this.others() : []) {
      const identities = member.backendIdentities;
      const participant = identities.map((id) => room?.getParticipantByIdentity(id)).find(Boolean);
      const identity = participant?.identity ?? identities[0] ?? `${member.userId}:${member.deviceId}`;
      present.add(identity);
      const transport = member.getTransport() as { livekit_service_url?: string } | undefined;
      const service = transport?.livekit_service_url && withoutTrailingSlashes(transport.livekit_service_url);
      const name = this.nameOf(member.userId!);
      const initials = name.replace(/^@/, "").split(/\s+/).slice(0, 2).map((word) => [...word][0] ?? "").join("").toUpperCase();
      let tile: Tile = { name, initials };
      const known = this.shown.knows(identity);
      const why = this.shown.discarded(member.userId!, member.deviceId!);
      if (service !== undefined && service !== withoutTrailingSlashes(this.shown.service)) {
        tile.message = "Sur un autre serveur vidéo\u00a0: vous ne pouvez ni vous voir ni vous entendre.";
      } else if (participant && unencrypted(participant)) {
        // Avant les clés : aucune n'y changerait rien.
        tile = { ...tile, ...this.media(participant, member.userId!, member.deviceId!) };
      } else if (why && !known) {
        const cause =
          why === "non_verifie"
            ? `l’appareil ${member.deviceId} du compte ${member.userId} n’est pas vérifié`
            : "sa clé de chiffrement a été écartée";
        tile = { ...tile, message: `Son et image masqués\u00a0: ${cause}.`, masked: true };
      } else if (!participant) tile.message = "Connexion…";
      else if (!known) tile.message = "En attente de sa clé de chiffrement…";
      else {
        tile = { ...tile, ...this.media(participant, member.userId!, member.deviceId!) };
        // La clé connue l'emporte : rien n'est coupé, le message peut venir d'un autre appareil.
        if (why) tile.message = "Une clé de chiffrement à son nom a été écartée\u00a0: son image et son son peuvent s’être arrêtés.";
      }
      // Rien ne se joue d'un participant dont on dit ne rien voir ni entendre.
      this.tile(identity, tile, tile.masked ? undefined : participant, mine);
      if (!participant || !sharing(participant)) continue;
      published.add(identity);
      // L'écran, lui, attend la clé : sans elle, il n'a pas même de vignette.
      if (tile.masked || !known || unencrypted(participant)) continue;
      for (const key of this.screenTiles(identity, name, participant)) {
        screens.add(key);
        shown.set(identity, name);
      }
    }
    this.prune(this.tiles, present);
    this.prune(this.screens, screens);
    const list = this.page.getElementById("participants")!;
    const count = this.tiles.size;
    list.dataset.n = count <= 2 ? String(count) : count <= 4 ? "4" : "12";
    // Sans salle, pendant une reconnexion, on ne sait rien des partages.
    return room ? this.announced(shown, published) : [];
  }

  /** Une vignette par écran que ce participant partage ; le son va à la première. */
  private screenTiles(identity: string, name: string, participant: Participant): string[] {
    const publications = [...participant.trackPublications.values()].filter(ofScreen);
    const videos = publications.filter((one) => one.source === Track.Source.ScreenShare && one.track && !one.isMuted);
    const sounds = publications.filter((one) => one.source === Track.Source.ScreenShareAudio);
    return videos.map((video, index) => {
      const key = `${identity} ${video.track!.sid}`;
      const wanted = index ? [video] : [video, ...sounds];
      let tile = this.screens.get(key);
      if (!tile) {
        tile = this.make("screens");
        tile.classList.add("ecran");
        this.screens.set(key, tile);
      }
      this.write(tile, { name: `Écran de ${name}`, initials: "" });
      this.attach(tile, participant, wanted);
      return key;
    });
  }

  private prune(tiles: Map<string, HTMLLIElement>, present: Set<string>): void {
    for (const [key, tile] of tiles) {
      if (present.has(key)) continue;
      tile.querySelectorAll<HTMLMediaElement>("video, audio").forEach((element) => this.drop(element));
      tile.remove();
      tiles.delete(key);
    }
  }

  /** Le son et l'image d'un participant. */
  private media(participant: Participant, user: string, device: string): Partial<Tile> {
    if (unencrypted(participant)) {
      return {
        message: `Son et image masqués\u00a0: l’appareil ${device} du compte ${user} les envoie sans chiffrement.`,
        masked: true,
      };
    }
    const open = (source: Track.Source) =>
      [...participant.trackPublications.values()].some((publication) => publication.source === source && !publication.isMuted);
    return {
      microphone: open(Track.Source.Microphone),
      camera: open(Track.Source.Camera),
      speaking: participant.isSpeaking,
    };
  }

  /** `mine` : notre vignette, qui reste la dernière. */
  private tile(identity: string, shown: Tile, participant?: Participant, mine?: string): void {
    let tile = this.tiles.get(identity);
    if (!tile) {
      tile = this.make("participants", mine ? this.tiles.get(mine) : undefined);
      this.tiles.set(identity, tile);
    }
    this.write(tile, shown);
    const publications = [...(participant?.trackPublications.values() ?? [])];
    this.attach(tile, participant, publications.filter((one) => !ofScreen(one)));
  }

  private make(list: "participants" | "screens", before?: HTMLLIElement): HTMLLIElement {
    const model = this.page.querySelector<HTMLTemplateElement>("#tile")!;
    const tile = model.content.firstElementChild!.cloneNode(true) as HTMLLIElement;
    this.page.getElementById(list)!.insertBefore(tile, before ?? null);
    return tile;
  }

  private write(tile: HTMLElement, shown: Tile): void {
    const write = (selector: string, said: string) => {
      const element = tile.querySelector(selector)!;
      if (element.textContent !== said) element.textContent = said;
    };
    const cut = [shown.microphone === false ? "micro coupé" : "", shown.camera === false ? "caméra coupée" : ""];
    write(".rond", shown.initials);
    write(".message", shown.message ?? "");
    write("b", shown.name);
    // Le nom et l'état, pour le lecteur d'écran : le reste de la vignette lui est caché.
    write(".dit", [shown.name, ...cut, shown.speaking ? "parle" : "", shown.message ?? ""].filter(Boolean).join(", "));
    tile.querySelector(".coupe.micro")!.toggleAttribute("hidden", shown.microphone !== false);
    tile.querySelector(".coupe.camera")!.toggleAttribute("hidden", shown.camera !== false);
    tile.classList.toggle("parle", !!shown.speaking);
    tile.classList.toggle("masque", !!shown.masked);
  }

  /** Une piste en clair n'est jamais montrée ni jouée. */
  private attach(tile: HTMLElement, participant: Participant | undefined, publications: TrackPublication[]): void {
    const wanted =
      participant && !unencrypted(participant)
        ? publications.flatMap((publication) => (publication.track && !publication.isMuted ? [publication.track] : []))
        : [];
    const elements = [...tile.querySelectorAll<HTMLMediaElement>("video, audio")];
    for (const element of elements) {
      if (!wanted.some((track) => track.sid === element.dataset.track)) this.drop(element);
    }
    for (const track of wanted) {
      // Notre propre son ne se rejoue pas.
      if (participant!.isLocal && track.source === Track.Source.Microphone) continue;
      if (elements.some((element) => element.dataset.track === track.sid)) continue;
      const element = track.attach();
      element.dataset.track = track.sid ?? "";
      this.playing.set(element, track);
      if (participant!.isLocal) element.muted = true;
      tile.prepend(element);
    }
    tile.classList.toggle("video", !!tile.querySelector("video"));
  }

  /**
   * Retiré de la page sans être détaché, un élément resterait à sa piste, que « startAudio »
   * relance à chaque clic : un son masqué reprendrait.
   */
  private drop(element: HTMLMediaElement): void {
    this.playing.get(element)?.detach(element);
    element.remove();
  }

  private startSound(): void {
    void this.call.room?.startAudio().catch(() => undefined);
  }

  private button(id: (typeof BUTTONS)[number]): HTMLButtonElement {
    return this.page.getElementById(id) as HTMLButtonElement;
  }

  private box(id: "with-microphone" | "with-camera"): HTMLInputElement {
    return this.page.getElementById(id) as HTMLInputElement;
  }

  private text(id: string, said: string): void {
    const element = this.page.getElementById(id)!;
    // Réécrit, un texte serait annoncé à nouveau.
    if (element.textContent !== said) element.textContent = said;
  }
}

function unencrypted(participant: Participant): boolean {
  return [...participant.trackPublications.values()].some((publication) => !publication.isEncrypted);
}
