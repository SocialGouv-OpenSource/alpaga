// Pièces jointes des messages (#143) : l’image, ou la carte du fichier. Rien
// n’est téléchargé avant le feu vert de l’antivirus de Tchap ; un fichier
// refusé garde sa carte, en rouge, sans aperçu.
import { useEffect, useState } from "react";
import { fileMeta, fileType, imageBox, imageMeta, knownVerdict, scanAttachment } from "../lib/attachments";
import { mediaScan, mediaSrc } from "../lib/store";
import type { Attachment, Message } from "../lib/types";
import { IconAlert, IconFile } from "./icons";

/** `local` : message pas encore parti, rien à analyser. */
type Scan = "scanning" | "clean" | "blocked" | "error" | "local";

function useScan(eventId: string | null): [Scan, () => void] {
  const [state, setState] = useState<Scan>(() => (eventId ? (knownVerdict(eventId) ?? "scanning") : "local"));
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (!eventId) {
      setState("local");
      return;
    }
    const known = knownVerdict(eventId);
    if (known) {
      setState(known);
      return;
    }
    let live = true;
    setState("scanning");
    scanAttachment(eventId, mediaScan).then(
      (verdict) => live && setState(verdict),
      () => live && setState("error"),
    );
    return () => {
      live = false;
    };
  }, [eventId, attempt]);
  return [state, () => setAttempt((n) => n + 1)];
}

const Scanning = () => (
  <>
    <span className="spinner spinner-xs" aria-hidden="true" />
    Analyse antivirus…
  </>
);

const Failed = ({ retry }: { retry: () => void }) => (
  <>
    Analyse antivirus impossible ·{" "}
    <button type="button" className="btn-link" onClick={retry}>
      Réessayer
    </button>
  </>
);

export function MessageAttachment({ m, attachment }: { m: Message; attachment: Attachment }) {
  const [scan, retry] = useScan(m.eventId);
  // Image illisible (format inconnu du navigateur…) : la carte du fichier.
  const [broken, setBroken] = useState(false);
  if (m.kind === "image" && m.eventId && scan !== "blocked" && !broken) {
    return <MessageImage eventId={m.eventId} attachment={attachment} scan={scan} retry={retry} onBroken={() => setBroken(true)} />;
  }
  return <FileCard attachment={attachment} scan={scan} retry={retry} />;
}

function MessageImage({
  eventId,
  attachment,
  scan,
  retry,
  onBroken,
}: {
  eventId: string;
  attachment: Attachment;
  scan: Scan;
  retry: () => void;
  onBroken: () => void;
}) {
  const box = imageBox(attachment);
  const src = scan === "clean" ? mediaSrc(eventId) : undefined;
  return (
    <div className="msg-image">
      {/* La place de l’image est gardée pendant l’analyse : rien ne saute à son arrivée. */}
      <div className="msg-image-frame" style={{ width: box.width, aspectRatio: `${box.width} / ${box.height}` }}>
        {src && <img src={src} alt={attachment.name} width={box.width} height={box.height} onError={onBroken} />}
      </div>
      <span className="msg-image-meta">
        {scan === "scanning" ? <Scanning /> : scan === "error" ? <Failed retry={retry} /> : imageMeta(attachment)}
      </span>
    </div>
  );
}

function FileCard({ attachment, scan, retry }: { attachment: Attachment; scan: Scan; retry: () => void }) {
  const blocked = scan === "blocked";
  const type = fileType(attachment.name);
  return (
    <div className={`attachment${blocked ? " blocked" : ""}`}>
      <span className="attachment-type" aria-hidden="true">
        {blocked ? <IconAlert size={20} /> : type || <IconFile size={18} />}
      </span>
      <span className="attachment-text">
        <span className="attachment-name" title={attachment.name}>
          {attachment.name}
        </span>
        <span className="attachment-meta">
          {scan === "scanning" ? (
            <Scanning />
          ) : scan === "error" ? (
            <Failed retry={retry} />
          ) : blocked ? (
            "Bloqué par l’antivirus de Tchap"
          ) : (
            fileMeta(attachment)
          )}
        </span>
      </span>
    </div>
  );
}
