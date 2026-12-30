// Le serveur vidéo du banc, à la place de `src/page-appel/media.ts` dans la page construite pour lui.
//
// Il rend ce que la page attend d'une salle LiveKit, et fait passer le son et l'image droit d'une
// page à l'autre (des cadres d'une même fenêtre). Le chiffrement est le vrai : le trousseau et les
// clés de la page, et le fil de chiffrement de LiveKit, posés sur chaque piste. La connexion au
// serveur vidéo, elle, n'est pas essayée ici.

import { RoomEvent, Track, type BaseKeyProvider } from "livekit-client";
import { encryptedRoom, fetchSeat } from "../../src/page-appel/media";
import { gathered, measure, screenPicture, source, spoil, wake, type Cryptor, type Kind } from "./sonde";

export { fetchSeat };

interface Publication {
  source: Track.Source;
  isMuted: boolean;
  isEncrypted: boolean;
  track: { sid: string; source: Track.Source; attach(): HTMLMediaElement; detach(element: HTMLMediaElement): void; mute?(): Promise<void>; unmute?(): Promise<void>; stop?(): void };
}

/** Une piste d'un autre cadre, vue d'ici. */
function shown(sid: string, source: Track.Source, track: MediaStreamTrack): Publication["track"] {
  return {
    sid,
    source,
    attach() {
      const element = document.createElement(track.kind === "video" ? "video" : "audio");
      element.autoplay = true;
      element.muted = track.kind === "video";
      if (element instanceof HTMLVideoElement) element.playsInline = true;
      element.srcObject = new MediaStream([track]);
      void element.play().catch(() => undefined);
      return element;
    },
    detach(element) {
      element.srcObject = null;
    },
  };
}

/** Jusqu'à cette heure, le serveur vidéo est injoignable pour ce cadre. */
let unreachable = 0;

/** Les envois d'un cadre à l'autre, dans l'ordre où la connexion les porte. */
const SLOTS = ["audio", "video", "screen"] as const;
type Slot = (typeof SLOTS)[number];

/** La fenêtre du banc, où les salles se trouvent. */
const hub = () => ((window.top as unknown as { salles?: Map<string, BenchRoom> }).salles ??= new Map());

class BenchRoom {
  readonly canPlaybackAudio = true;
  private readonly listeners = new Map<string, ((...args: unknown[]) => void)[]>();
  private readonly links = new Map<string, { pc: RTCPeerConnection; received: Partial<Record<Slot, RTCRtpReceiver>> }>();
  private readonly tracks: Partial<Record<Slot, MediaStreamTrack>> = {};
  /** Ce que ce cadre a vu échouer au déchiffrement. */
  readonly errors: string[] = [];
  /** Les participants dont ce cadre reçoit les pistes annoncées en clair. */
  private readonly bare = new Set<string>();
  readonly localParticipant;

  constructor(
    private readonly keys: BaseKeyProvider,
    private readonly cryptor: Cryptor,
    private readonly setIdentity: (identity: string) => void,
  ) {
    cryptor.on("encryptionError", (error) => this.errors.push(error.message));
    const room = this;
    this.localParticipant = {
      identity: "",
      isLocal: true,
      trackPublications: new Map<string, Publication>(),
      createTracks: (asked: { audio?: boolean }) => {
        const kind: Kind = asked.audio ? "audio" : "video";
        return Promise.resolve([{ kind, mute: () => room.publish(kind, false), unmute: () => room.publish(kind, true), stop() {} }]);
      },
      publishTrack: (track: { kind: Kind }) => room.publish(track.kind, true),
      getTrackPublication: (source: Track.Source) => [...this.localParticipant.trackPublications.values()].find((one) => one.source === source),
    };
  }

  /** Le serveur vidéo nous perd : la page doit y revenir, quand il répond de nouveau. */
  async drop(ms: number): Promise<void> {
    unreachable = Date.now() + ms;
    await this.disconnect();
  }

  async connect(): Promise<void> {
    if (Date.now() < unreachable) throw new Error("serveur vidéo injoignable");
    const read = new URLSearchParams(location.hash.replace(/^#\??/, ""));
    const identity = `${read.get("compte")}:${read.get("appareil")}`;
    this.localParticipant.identity = identity;
    this.setIdentity(identity);
    this.cryptor.setLocalParticipantCryptorEnabled(true);
    for (const other of [...hub().values()]) await this.offer(other);
    hub().set(identity, this);
    (window as unknown as { banc: BenchRoom }).banc = this;
  }

  async disconnect(): Promise<void> {
    const identity = this.localParticipant.identity;
    if (hub().get(identity) === this) hub().delete(identity);
    for (const other of hub().values()) other.forget(identity);
    for (const { pc } of this.links.values()) pc.close();
    this.links.clear();
    this.emit(RoomEvent.Disconnected);
  }

  forget(identity: string): void {
    this.links.get(identity)?.pc.close();
    this.links.delete(identity);
  }

  startAudio(): Promise<void> {
    wake();
    document.querySelectorAll("audio").forEach((element) => void element.play().catch(() => undefined));
    return Promise.resolve();
  }

  on(event: string, listener: (...args: unknown[]) => void): this {
    this.listeners.set(event, [...(this.listeners.get(event) ?? []), listener]);
    return this;
  }

  getParticipantByIdentity(identity: string) {
    const other = hub().get(identity);
    const link = this.links.get(identity);
    if (!other || !link) return undefined;
    const published = new Map<string, Publication>();
    for (const [sid, publication] of other.localParticipant.trackPublications) {
      const slot = publication.source === Track.Source.Camera ? "video" : publication.source === Track.Source.ScreenShare ? "screen" : "audio";
      const receiver = link.received[slot];
      if (!receiver) continue;
      published.set(sid, {
        source: publication.source,
        isMuted: publication.isMuted,
        isEncrypted: publication.isEncrypted && !this.bare.has(identity),
        track: shown(`${sid}-recu`, publication.source, receiver.track),
      });
    }
    return { identity, isLocal: false, trackPublications: published };
  }

  /** Annonce les pistes de ce participant en clair, ou de nouveau chiffrées. */
  announceBare(identity: string, on: boolean): void {
    this.bare[on ? "add" : "delete"](identity);
    this.emit(RoomEvent.ParticipantEncryptionStatusChanged);
  }

  /** Le son et la caméra reçus : l'écran se regarde dans la page. */
  received(identity: string) {
    const received = this.links.get(identity)?.received;
    return measure([received?.audio, received?.video]);
  }

  /** Partage un écran, ou arrête : la page ne le fait pas elle-même. */
  async share(on: boolean): Promise<void> {
    const sid = `${this.localParticipant.identity}-screen`;
    const track = (this.tracks.screen ??= screenPicture());
    if (on) {
      const which = Track.Source.ScreenShare;
      this.localParticipant.trackPublications.set(sid, { source: which, isMuted: false, isEncrypted: true, track: shown(sid, which, track) });
    } else this.localParticipant.trackPublications.delete(sid);
    for (const { pc } of this.links.values()) await pc.getTransceivers()[2].sender.replaceTrack(on ? track : null);
  }

  spoil(identity: string): Promise<void> {
    return spoil(this.keys, identity);
  }

  private emit(event: string): void {
    for (const listener of this.listeners.get(event) ?? []) listener();
  }

  private async publish(kind: Kind, on: boolean): Promise<void> {
    const track = (this.tracks[kind] ??= source(kind));
    const which = kind === "video" ? Track.Source.Camera : Track.Source.Microphone;
    const sid = `${this.localParticipant.identity}-${kind}`;
    this.localParticipant.trackPublications.set(sid, {
      source: which,
      isMuted: !on,
      isEncrypted: true,
      track: {
        ...shown(sid, which, track),
        mute: () => this.publish(kind, false),
        unmute: () => this.publish(kind, true),
        stop() {},
      },
    });
    for (const { pc } of this.links.values()) {
      const sender = pc.getTransceivers()[kind === "audio" ? 0 : 1].sender;
      await sender.replaceTrack(on ? track : null);
    }
  }

  private link(identity: string): RTCPeerConnection {
    this.forget(identity);
    const pc = new RTCPeerConnection({ encodedInsertableStreams: true } as RTCConfiguration);
    const received: Partial<Record<Slot, RTCRtpReceiver>> = {};
    pc.ontrack = ({ track, receiver, transceiver }) => {
      received[SLOTS[pc.getTransceivers().indexOf(transceiver)]] = receiver;
      void this.cryptor.handleReceiver(receiver, track.id, identity, undefined, false, true);
    };
    this.links.set(identity, { pc, received });
    return pc;
  }

  /** Pose le chiffrement et la piste sur chaque envoi, le son puis l'image. */
  private async send(pc: RTCPeerConnection): Promise<void> {
    for (const [index, transceiver] of pc.getTransceivers().entries()) {
      const kind = SLOTS[index];
      transceiver.direction = "sendrecv";
      this.cryptor.handleSender(transceiver.sender, `${this.localParticipant.identity}-${kind}-${Math.random()}`);
      const sid = `${this.localParticipant.identity}-${kind}`;
      if (this.localParticipant.trackPublications.get(sid)?.isMuted === false) {
        await transceiver.sender.replaceTrack(this.tracks[kind]!);
      }
    }
  }

  private async offer(other: BenchRoom): Promise<void> {
    // L'autre cadre : ses méthodes s'appellent d'ici, les deux étant de la même origine.
    const pc = this.link(other.localParticipant.identity);
    pc.addTransceiver("audio");
    pc.addTransceiver("video");
    pc.addTransceiver("video");
    await this.send(pc);
    await pc.setLocalDescription(await pc.createOffer());
    const sdp = await other.answer(this.localParticipant.identity, await gathered(pc));
    await pc.setRemoteDescription({ type: "answer", sdp });
  }

  async answer(identity: string, sdp: string): Promise<string> {
    const pc = this.link(identity);
    await pc.setRemoteDescription({ type: "offer", sdp });
    await this.send(pc);
    await pc.setLocalDescription(await pc.createAnswer());
    return gathered(pc);
  }
}

export async function joinRoom(keyProvider: BaseKeyProvider) {
  const { room: real } = await encryptedRoom(keyProvider);
  const inside = real as unknown as { slots: { e2eeManager: Cryptor }; localParticipant: { identity: string } };
  const room = new BenchRoom(keyProvider, inside.slots.e2eeManager, (identity) => (inside.localParticipant.identity = identity));
  await room.connect();
  return room;
}
