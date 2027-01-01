// Fenêtre de confirmation de l'adresse du service de synthèse (#1033), à part
// de la fenêtre principale. Elle lit ce qui attend auprès du moteur, montre
// l'adresse, fait saisir la clé du service, et renvoie la décision de l'agent
// avec le jeton de l'enregistrement montré : une décision prise sur un
// affichage périmé est refusée. La clé ne passe jamais par la fenêtre
// principale. Seule cette fenêtre a le droit d'appeler ces deux commandes
// (src-tauri/capabilities/digest-confirm.json). L'adresse, saisie ailleurs,
// n'est jamais interprétée comme du HTML : elle passe par textContent.
import "@fontsource-variable/inter";
import "./confirmer-adresse.css";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

type PendingAddress = { baseUrl: string; confirmed: string | null; token: string };

/**
 * Temps de lecture avant qu'une décision compte : la fenêtre principale peut
 * rouvrir cette fenêtre au moment d'un clic visé ailleurs. Réarmé quand elle
 * revient au premier plan, change de taille ou de zoom.
 */
export const ARM_MS = 1000;

const body = document.getElementById("confirm-body") as HTMLElement;
const status = document.getElementById("confirm-status") as HTMLElement;

let armedAt = Number.POSITIVE_INFINITY;
let armTimer: ReturnType<typeof setTimeout> | undefined;

function decisionButtons() {
  return [...body.querySelectorAll<HTMLButtonElement>("button[data-decision]")];
}

/** Les boutons de décision ne répondent qu'après le temps de lecture. */
function arm() {
  armedAt = performance.now() + ARM_MS;
  for (const node of decisionButtons()) node.setAttribute("aria-disabled", "true");
  clearTimeout(armTimer);
  armTimer = setTimeout(() => {
    for (const node of decisionButtons()) node.removeAttribute("aria-disabled");
  }, ARM_MS);
}

for (const name of ["focus", "resize", "pageshow"]) window.addEventListener(name, arm);
document.addEventListener("visibilitychange", arm);
/** Le zoom change la densité de pixels ; la requête suit la nouvelle valeur. */
function watchZoom() {
  matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`).addEventListener(
    "change",
    () => {
      arm();
      watchZoom();
    },
    { once: true },
  );
}
watchZoom();

function element<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
}

function button(text: string, className: string, onClick: () => void, decision = false) {
  const node = element("button", text, className);
  node.type = "button";
  if (decision) node.dataset.decision = "";
  node.addEventListener("click", () => {
    if (decision && performance.now() < armedAt) {
      status.textContent = "Lisez l’adresse avant de décider\u00a0: les boutons répondent dans un instant.";
      return;
    }
    onClick();
  });
  return node;
}

async function close() {
  try {
    await getCurrentWindow().close();
  } catch (e) {
    status.textContent = `La fenêtre ne se ferme pas\u00a0: ${String(e)}`;
  }
}

/** Le serveur de l'adresse, port compris : c'est lui qui reçoit les messages. */
function host(url: URL | null, baseUrl: string): string {
  return url?.host ?? baseUrl;
}

function parsed(baseUrl: string): URL | null {
  try {
    return new URL(baseUrl);
  } catch {
    return null;
  }
}

/** Ce qui change par rapport à l'adresse confirmée, quand le serveur est le même. */
function change(pending: PendingAddress, url: URL | null): string | null {
  if (pending.confirmed === null) return null;
  if (pending.confirmed === pending.baseUrl) return "Adresse déjà confirmée\u00a0: seule la clé change.";
  const before = parsed(pending.confirmed);
  if (url === null || before === null || before.host !== url.host) return null;
  return `Même serveur que l’adresse confirmée, autre chemin\u00a0: ${url.pathname} au lieu de ${before.pathname}. Sur un service partagé, le chemin peut désigner le compte d’une autre personne.`;
}

function show(pending: PendingAddress | null) {
  body.replaceChildren();
  body.setAttribute("aria-busy", "false");
  if (pending === null) {
    body.append(element("p", "Aucune adresse n’attend de confirmation."));
    const actions = element("div", undefined, "confirm-actions");
    const done = button("Fermer", "confirm-button", () => void close());
    actions.append(done);
    body.append(actions);
    done.focus({ preventScroll: true });
    return;
  }
  const keyOnly = pending.confirmed === pending.baseUrl;
  const url = parsed(pending.baseUrl);
  const server = host(url, pending.baseUrl);
  body.append(
    element(
      "p",
      keyOnly
        ? "Une nouvelle clé est demandée pour le service qui écrit les synthèses. Alpaga enverra les messages des canaux choisis à cette adresse, avec la clé saisie ici."
        : "Une nouvelle adresse a été saisie pour le service qui écrit les synthèses. Une fois confirmée, Alpaga y enverra les messages des canaux choisis, avec la clé saisie ici.",
    ),
  );
  const list = element("dl", undefined, "confirm-list");
  const serverRow = element("div", undefined, "confirm-row");
  serverRow.append(element("dt", "Serveur qui recevra les messages"));
  const serverValue = element("dd");
  serverValue.append(element("strong", server, "confirm-host"));
  serverRow.append(serverValue);
  const urlRow = element("div", undefined, "confirm-row");
  urlRow.append(element("dt", "Adresse complète"));
  const urlValue = element("dd");
  urlValue.append(element("code", pending.baseUrl, "confirm-url"));
  urlRow.append(urlValue);
  list.append(serverRow, urlRow);
  body.append(list);
  const changed = change(pending, url);
  if (changed !== null) body.append(element("p", changed, "confirm-change"));
  if (pending.confirmed !== null && !keyOnly) {
    body.append(element("p", `Adresse confirmée jusqu’ici\u00a0: ${pending.confirmed}`, "confirm-previous"));
  }

  const field = element("div", undefined, "confirm-field");
  const label = element("label", "Clé du service");
  label.htmlFor = "confirm-key";
  const input = element("input", undefined, "confirm-input");
  input.id = "confirm-key";
  input.type = "password";
  input.autocomplete = "off";
  input.spellcheck = false;
  field.append(label, input);
  body.append(field);

  body.append(
    element(
      "p",
      keyOnly
        ? "Saisissez une nouvelle clé seulement si vous l’avez demandée vous-même. Sinon, gardez la clé actuelle."
        : "Confirmez seulement si vous avez saisi cette adresse vous-même et si vous reconnaissez ce serveur. Sinon, refusez-la\u00a0: elle sera oubliée.",
      "confirm-warning",
    ),
  );
  const actions = element("div", undefined, "confirm-actions");
  const refuse = button(
    keyOnly ? "Garder la clé actuelle" : "Refuser cette adresse",
    "confirm-button",
    () => void decide(pending.token, false, null),
    true,
  );
  const accept = button(
    keyOnly ? `Enregistrer la clé pour ${server}` : `Confirmer ${server}`,
    "confirm-button confirm-primary",
    () => {
      if (input.value.trim() === "") {
        status.textContent = "Saisissez la clé du service.";
        input.focus({ preventScroll: true });
        return;
      }
      void decide(pending.token, true, input.value);
    },
    true,
  );
  actions.append(refuse, accept);
  body.append(actions);
  body.append(
    element(
      "p",
      "Échap ferme la fenêtre sans décider\u00a0: l’adresse reste en attente, et ne sert pas.",
      "confirm-hint",
    ),
  );
  // Le focus sur le titre, en haut : rien ne défile, le serveur reste en vue, et
  // le lecteur d'écran lit la fenêtre dans l'ordre. Le champ de la clé suit
  // (Tab). Un champ plus bas, même avec `preventScroll`, fait défiler WebKit
  // dès que la page se remet en forme. Entrée sur le titre ne décide rien.
  document.getElementById("confirm-title")?.focus({ preventScroll: true });
  arm();
}

async function load() {
  body.setAttribute("aria-busy", "true");
  try {
    show(await invoke<PendingAddress | null>("plugin:digest-confirm|pending"));
  } catch (e) {
    body.setAttribute("aria-busy", "false");
    status.textContent = `L’adresse en attente ne se lit pas\u00a0: ${String(e)}`;
  }
}

async function decide(token: string, confirm: boolean, key: string | null) {
  for (const node of body.querySelectorAll("button")) node.disabled = true;
  // La décision est partie : fermer la fenêtre ne l'arrête plus.
  body.querySelector(".confirm-hint")?.remove();
  // Sans modèle choisi, le moteur demande ensuite au service les siens (#1670) : jusqu'à dix secondes.
  if (confirm) {
    status.textContent = "Enregistrement en cours\u00a0: il peut prendre quelques secondes. Fermer la fenêtre ne l’arrête pas.";
  }
  try {
    await invoke("plugin:digest-confirm|decide", { token, confirm, key });
    await close();
  } catch (e) {
    status.textContent = `Décision non enregistrée\u00a0: ${String(e)}`;
    // L'enregistrement a pu changer : la fenêtre montre celui d'aujourd'hui.
    await load();
  }
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") void close();
});

void load();
