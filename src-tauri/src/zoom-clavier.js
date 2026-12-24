// Windows et Linux : la taille du texte de la fenêtre principale au clavier
// (Ctrl + = − 0) et à la molette (Ctrl). Injecté par `lib.rs` ; la commande
// `window_zoom` (`zoom.rs`) ne règle que la fenêtre qui l'appelle.
window.addEventListener("keydown", (event) => {
  if (!event.ctrlKey) return;
  const step = event.key === "-" ? -1 : event.key === "=" || event.key === "+" ? 1 : event.key === "0" ? 0 : null;
  if (step !== null) window.__TAURI_INTERNALS__.invoke("window_zoom", { step });
});
window.addEventListener("wheel", (event) => {
  if (!event.ctrlKey) return;
  event.preventDefault();
  window.__TAURI_INTERNALS__.invoke("window_zoom", { step: event.deltaY < 0 ? 1 : -1 });
}, { passive: false });
