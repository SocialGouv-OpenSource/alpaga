// Fichiers joints de la zone de saisie (#146) : leurs cartes, et la zone où
// on les dépose, sur la conversation.

import { useRef, useState, type CSSProperties, type DragEvent, type ReactNode } from "react";
import { attachmentName, fileMeta, fileType } from "../lib/attachments";
import { attachFiles, removeComposerFile, useStore, type ComposerFile } from "../lib/store";
import { fileName, formatMib } from "../lib/uploads";
import { IconAlert, IconClose, IconFile, IconUpload } from "./icons";

/** Cartes des fichiers joints, en tête de la zone de saisie. */
export function ComposerFiles({ draftKey, onRemoved }: { draftKey: string; onRemoved: () => void }) {
  const files = useStore((s) => s.composerFiles[draftKey]);
  if (!files?.length) return null;
  return (
    <div className="composer-files" role="list" aria-label="Fichiers joints">
      {files.map((f) => (
        <FileChip
          key={f.id}
          f={f}
          onRemove={() => {
            removeComposerFile(draftKey, f.id);
            onRemoved();
          }}
        />
      ))}
    </div>
  );
}

function FileChip({ f, onRemove }: { f: ComposerFile; onRemove: () => void }) {
  // Le nom tel qu’il partira : sans caractère de contrôle ni invisible (#371).
  const name = attachmentName(fileName(f.file));
  const error = f.state === "error";
  const attachment = { name, size: f.file.size, mimetype: f.file.type || null, width: f.width, height: f.height };
  return (
    <div className={error ? "composer-file error" : "composer-file"} role="listitem" title={f.errorTitle ?? undefined}>
      {error ? (
        <span className="attachment-type">
          <IconAlert size={20} />
        </span>
      ) : f.preview ? (
        <img src={f.preview} alt="" />
      ) : (
        <span className="attachment-type">{fileType(name) || <IconFile size={20} />}</span>
      )}
      <span className="attachment-text">
        <span className="attachment-name">{name}</span>
        <span className="attachment-meta">
          {f.state === "sending" ? `Envoi… ${f.percent} %` : (f.error ?? fileMeta(attachment))}
        </span>
      </span>
      <button
        type="button"
        className="icon-btn"
        aria-label={`Retirer ${name}`}
        title="Retirer"
        disabled={f.state === "sending"}
        onClick={onRemove}
      >
        <IconClose size={14} />
      </button>
      {f.state === "sending" && (
        <span className="composer-file-progress" style={{ "--progress": `${f.percent}%` } as CSSProperties} />
      )}
    </div>
  );
}

const carriesFiles = (e: DragEvent) => e.dataTransfer.types.includes("Files");

/** La conversation et sa zone de saisie : un fichier qu’on y dépose s’y joint. */
export function DropTarget({ draftKey, place, children }: { draftKey: string; place: ReactNode; children: ReactNode }) {
  const [over, setOver] = useState(false);
  // dragenter et dragleave arrivent aussi des éléments survolés à l’intérieur.
  const depth = useRef(0);
  const limit = useStore((s) => s.uploadLimit);
  return (
    <div
      className="drop-target"
      onDragEnter={(e) => {
        if (!carriesFiles(e)) return;
        e.preventDefault();
        depth.current += 1;
        setOver(true);
      }}
      onDragOver={(e) => {
        if (!carriesFiles(e)) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "copy";
      }}
      onDragLeave={(e) => {
        if (!carriesFiles(e)) return;
        depth.current = Math.max(0, depth.current - 1);
        if (!depth.current) setOver(false);
      }}
      onDrop={(e) => {
        if (!carriesFiles(e)) return;
        e.preventDefault();
        depth.current = 0;
        setOver(false);
        void attachFiles(draftKey, [...e.dataTransfer.files]);
      }}
    >
      {children}
      {over && (
        <div className="drop-zone" aria-hidden="true">
          <IconUpload size={28} />
          Déposez les fichiers pour les envoyer dans {place}
          {limit !== null && <small>{formatMib(limit)} au plus par fichier</small>}
        </div>
      )}
    </div>
  );
}
