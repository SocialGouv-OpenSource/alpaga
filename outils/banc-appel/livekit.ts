// La page avec son vrai `media.ts`, face à un vrai serveur LiveKit lancé par le banc : ici on ne
// fait que regarder la salle qu'elle ouvre.

import { Room, RoomEvent, Track, type BaseKeyProvider, type RemoteTrack } from "livekit-client";
import { fetchSeat, joinRoom as realJoin } from "../../src/page-appel/media";
import { isTint, measure, middle, screenPicture, source, spoil } from "./sonde";
import FramesWorker from "./trames?worker";

export { fetchSeat };

/** Le son et la caméra reçus d'un participant, par leurs récepteurs : l'écran se regarde dans la page. */
const receivers = (room: Room, identity: string) =>
  [...(room.getParticipantByIdentity(identity)?.trackPublications.values() ?? [])]
    .filter(({ source }) => source === Track.Source.Camera || source === Track.Source.Microphone)
    .map((publication) => (publication.track as RemoteTrack | undefined)?.receiver);

export async function joinRoom(keyProvider: BaseKeyProvider, seat: { url: string; jwt: string }, broken: () => void): Promise<Room> {
  const room = await realJoin(keyProvider, seat, broken).catch((error: Error) => {
    // La page ne dit pas pourquoi une connexion échoue : le banc le garde.
    ((window as unknown as { rates?: string[] }).rates ??= []).push(`${error.name} ${error.message}`);
    throw error;
  });
  const errors: string[] = [];
  room.on(RoomEvent.EncryptionError, (error) => errors.push(error.message));
  let shared: MediaStreamTrack[] = [];
  /** Partage un écran et son son, ou arrête : la page ne le fait pas elle-même. */
  const share = async (on: boolean) => {
    if (!on) {
      for (const track of shared) await room.localParticipant.unpublishTrack(track);
      return;
    }
    shared = [screenPicture(), source("audio")];
    await room.localParticipant.publishTrack(shared[0], { source: Track.Source.ScreenShare });
    await room.localParticipant.publishTrack(shared[1], { source: Track.Source.ScreenShareAudio });
  };
  (window as unknown as { banc: unknown }).banc = {
    share,
    localParticipant: room.localParticipant,
    errors,
    state: () => room.state,
    received: (identity: string) => measure(receivers(room, identity)),
    spoil: (identity: string) => spoil(keyProvider, identity),
  };
  return room;
}

/** Une salle sans chiffrement. */
async function plain(url: string, jwt: string): Promise<Room> {
  const room = new Room();
  await room.connect(url, jwt);
  return room;
}

/**
 * Un quatrième dans la salle, sans aucune clé : ce que le serveur vidéo, ou qui le tient, peut lire.
 * Pour chaque autre participant : les paquets reçus, si l'image est lisible, et combien de ses
 * trames de son sont chiffrées ou non.
 */
async function spy(url: string, jwt: string, witnessJwt: string, tints: Record<string, string>) {
  const witness = await plain(url, witnessJwt);
  await witness.localParticipant.publishTrack(source("video"));
  await witness.localParticipant.publishTrack(source("audio"));
  const room = await plain(url, jwt);
  const reader = new FramesWorker();
  const frames = new Map<string, { sealed: number; bare: number }>();
  reader.onmessage = ({ data: { name, ...count } }) => frames.set(name, count);
  const read = new Set<RTCRtpReceiver>();
  const videos = new Map<string, HTMLVideoElement>();
  const wait = () => new Promise((done) => setTimeout(done, 1_000));
  const seen: { identity: string; packets: number; clear: boolean; sound?: { sealed: number; bare: number } }[] = [];
  for (let second = 0; second < 6; second++) {
    for (const participant of room.remoteParticipants.values()) {
      for (const publication of participant.audioTrackPublications.values()) {
        const receiver = (publication.track as RemoteTrack | undefined)?.receiver;
        if (!receiver || read.has(receiver)) continue;
        receiver.transform = new RTCRtpScriptTransform(reader, { name: participant.identity });
        read.add(receiver);
      }
      for (const publication of participant.videoTrackPublications.values()) {
        if (!publication.track || videos.has(participant.identity)) continue;
        const video = publication.track.attach() as HTMLVideoElement;
        video.muted = true;
        document.body.append(video);
        videos.set(participant.identity, video);
      }
    }
    await wait();
  }
  for (const participant of room.remoteParticipants.values()) {
    const { packets } = await measure(receivers(room, participant.identity));
    const video = videos.get(participant.identity);
    const colour = video && middle(video);
    seen.push({ identity: participant.identity, packets, clear: !!colour && isTint(colour, tints[participant.identity]), sound: frames.get(participant.identity) });
  }
  videos.forEach((video) => video.remove());
  reader.terminate();
  await room.disconnect();
  await witness.disconnect();
  return seen;
}
(window as unknown as { espion: typeof spy }).espion = spy;
