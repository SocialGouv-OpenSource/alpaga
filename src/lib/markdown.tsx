// Rendu Markdown minimal et sûr : on construit des éléments React, jamais de HTML brut.

import { Fragment, type MouseEvent, type ReactNode } from "react";
import { openExternal } from "./links";

const INLINE =
  /(`[^`\n]+`)|(\*\*[^*\n]+\*\*)|((?<![\w*])\*[^*\n]+\*(?![\w*]))|((?<![\w])_[^_\n]+_(?![\w]))|(https?:\/\/[^\s<>()]+[^\s<>().,;:!?'"»])/g;

const LIST_ITEM = /^\s*[-*•]\s+/;

function onLinkClick(event: MouseEvent<HTMLAnchorElement>) {
  event.preventDefault();
  openExternal(event.currentTarget.href);
}

function inline(text: string, key: string): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let index = 0;
  for (const match of text.matchAll(INLINE)) {
    const start = match.index ?? 0;
    if (start > last) out.push(text.slice(last, start));
    const token = match[0];
    const k = `${key}-${index++}`;
    if (match[1]) out.push(<code key={k}>{token.slice(1, -1)}</code>);
    else if (match[2]) out.push(<strong key={k}>{token.slice(2, -2)}</strong>);
    else if (match[3] || match[4]) out.push(<em key={k}>{token.slice(1, -1)}</em>);
    else
      out.push(
        <a key={k} href={token} onClick={onLinkClick} rel="noreferrer noopener">
          {token}
        </a>,
      );
    last = start + token.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

export function Markdown({ text }: { text: string }) {
  const lines = text.split("\n");
  const blocks: ReactNode[] = [];
  let i = 0;
  let key = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (line.startsWith("```")) {
      const code: string[] = [];
      i++;
      while (i < lines.length && !lines[i].startsWith("```")) code.push(lines[i++]);
      i++;
      blocks.push(
        <pre key={key++}>
          <code>{code.join("\n")}</code>
        </pre>,
      );
    } else if (LIST_ITEM.test(line)) {
      const items: string[] = [];
      while (i < lines.length && LIST_ITEM.test(lines[i])) items.push(lines[i++].replace(LIST_ITEM, ""));
      const k = key++;
      blocks.push(
        <ul key={k}>
          {items.map((item, j) => (
            <li key={j}>{inline(item, `${k}-${j}`)}</li>
          ))}
        </ul>,
      );
    } else if (line.startsWith(">")) {
      const quote: string[] = [];
      while (i < lines.length && lines[i].startsWith(">")) quote.push(lines[i++].replace(/^>\s?/, ""));
      const k = key++;
      blocks.push(
        <blockquote key={k}>
          {quote.map((q, j) => (
            <Fragment key={j}>
              {j > 0 && <br />}
              {inline(q, `${k}-${j}`)}
            </Fragment>
          ))}
        </blockquote>,
      );
    } else if (line.trim() === "") {
      i++;
    } else {
      const paragraph: string[] = [];
      while (
        i < lines.length &&
        lines[i].trim() !== "" &&
        !lines[i].startsWith("```") &&
        !LIST_ITEM.test(lines[i]) &&
        !lines[i].startsWith(">")
      )
        paragraph.push(lines[i++]);
      const k = key++;
      blocks.push(
        <p key={k}>
          {paragraph.map((p, j) => (
            <Fragment key={j}>
              {j > 0 && <br />}
              {inline(p, `${k}-${j}`)}
            </Fragment>
          ))}
        </p>,
      );
    }
  }
  return <div className="md">{blocks}</div>;
}
