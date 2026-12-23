// Fenêtre de confirmation de l'adresse du service de synthèse (#1033), à part
// de la fenêtre principale. Elle lit l'adresse en attente auprès du moteur et
// renvoie la décision de l'agent avec l'adresse qu'elle a montrée. Seule cette
// fenêtre a le droit d'appeler ces deux commandes
// (src-tauri/capabilities/digest-confirm.json). L'adresse, saisie ailleurs,
// n'est jamais interprétée comme du HTML : elle passe par textContent.
import "@fontsource-variable/inter";
import "./confirmer-adresse.css";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

type PendingAddress = { baseUrl: string; confirmed: string | null };

const body = document.getElementById("confirm-body") as HTMLElement;
const status = document.getElementById("confirm-status") as HTMLElement;

function element<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
}

function button(text: string, className: string, onClick: () => void) {
  const node = element("button", text, className);
  node.type = "button";
  node.addEventListener("click", onClick);
  return node;
}

async function close() {
  try {
    await getCurrentWindow().close();
  } catch (e) {
    status.textContent = `La fenêtre ne se ferme pas\u00a0: ${String(e)}`;
  }
}

/** Le serveur de l'adresse, mis en avant : un nom voisin se repère mieux. */
function host(baseUrl: string): string {
  try {
    return new URL(baseUrl).host;
  } catch {
    return baseUrl;
  }
}

function address(label: string, value: string | null) {
  const row = element("div", undefined, "confirm-row");
  row.append(element("dt", label));
  const dd = element("dd");
  if (value === null) {
    dd.textContent = "Aucune";
  } else {
    dd.append(element("strong", host(value), "confirm-host"), element("code", value, "confirm-url"));
  }
  row.append(dd);
  return row;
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
    done.focus();
    return;
  }
  body.append(
    element(
      "p",
      "Une nouvelle adresse a été saisie pour le service qui écrit les synthèses. Une fois confirmée, Alpaga y enverra les messages des canaux choisis, avec la clé saisie.",
    ),
  );
  const list = element("dl", undefined, "confirm-list");
  list.append(address("Adresse à confirmer", pending.baseUrl), address("Adresse confirmée jusqu’ici", pending.confirmed));
  body.append(list);
  body.append(
    element(
      "p",
      "Confirmez seulement si vous avez saisi cette adresse vous-même et si vous la reconnaissez. Sinon, refusez-la\u00a0: elle sera oubliée, avec sa clé.",
      "confirm-warning",
    ),
  );
  const actions = element("div", undefined, "confirm-actions");
  const refuse = button("Refuser cette adresse", "confirm-button", () => void decide(pending.baseUrl, false));
  const accept = button("Confirmer cette adresse", "confirm-button confirm-primary", () =>
    void decide(pending.baseUrl, true),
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
  // Refuser d'abord : une touche Entrée pressée trop tôt ne confirme rien.
  refuse.focus();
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

async function decide(baseUrl: string, confirm: boolean) {
  for (const node of body.querySelectorAll("button")) node.disabled = true;
  try {
    await invoke("plugin:digest-confirm|decide", { baseUrl, confirm });
    await close();
  } catch (e) {
    status.textContent = `Décision non enregistrée\u00a0: ${String(e)}`;
    // L'adresse en attente a pu changer : la fenêtre montre celle d'aujourd'hui.
    await load();
  }
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") void close();
});

void load();
