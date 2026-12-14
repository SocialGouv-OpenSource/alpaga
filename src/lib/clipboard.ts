// Presse-papiers : API moderne d’abord, sélection et « copier » en repli
// (webview sans droit d’écriture, ancienne version de WebView2…).

/** Copie un texte simple. */
export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    return;
  } catch {
    // repli ci-dessous
  }
  // Le champ caché prend le focus le temps de la copie : il le rend ensuite à qui l'avait,
  // sans quoi il tomberait sur la page (#386).
  const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.append(area);
  area.select();
  const ok = document.execCommand("copy");
  area.remove();
  if (before?.isConnected && before !== document.body) before.focus({ preventScroll: true });
  if (!ok) throw new Error("La copie a échoué : sélectionnez le texte et copiez-le à la main.");
}

/**
 * Copie un contenu mis en forme (HTML) avec sa version texte, pour le coller
 * dans une messagerie. En repli, copie le nœud affiché comme le ferait un
 * copier-coller à la main.
 */
export async function copyRich(html: string, text: string, shown: HTMLElement | null): Promise<void> {
  try {
    await navigator.clipboard.write([
      new ClipboardItem({
        "text/html": new Blob([html], { type: "text/html" }),
        "text/plain": new Blob([text], { type: "text/plain" }),
      }),
    ]);
    return;
  } catch {
    // repli ci-dessous
  }
  const selection = window.getSelection();
  if (!shown || !selection) throw new Error("La copie a échoué.");
  const range = document.createRange();
  range.selectNodeContents(shown);
  selection.removeAllRanges();
  selection.addRange(range);
  const ok = document.execCommand("copy");
  selection.removeAllRanges();
  if (!ok) throw new Error("La copie a échoué : sélectionnez l’aperçu et copiez-le à la main.");
}
