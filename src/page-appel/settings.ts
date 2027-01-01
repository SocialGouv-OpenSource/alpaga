// Ce que le moteur écrit dans l'adresse de la page, après le « # » (`matrix/appel/page.rs`).

export interface Settings {
  widgetId: string;
  room: string;
  user: string;
  device: string;
}

export function readSettings(hash: string): Settings {
  const read = new URLSearchParams(hash.replace(/^#\??/, ""));
  const one = (name: string) => {
    const value = read.get(name);
    if (!value) throw new Error(`réglage absent : ${name}`);
    return value;
  };
  return { widgetId: one("widgetId"), room: one("salon"), user: one("compte"), device: one("appareil") };
}

/** Une adresse sans ses « / » finaux. Sans expression régulière : celle que porte la présence d'un
 *  autre participant peut être très longue, et on la relit sans cesse. */
export function withoutTrailingSlashes(url: string): string {
  let end = url.length;
  while (url[end - 1] === "/") end--;
  return url.slice(0, end);
}
