// Mac : ⌘ Maj = (« + ») et le « + » du pavé numérique agrandissent le texte, comme
// ⌘ = (#1395). Le menu Présentation (`app_menu.rs`) garde ⌘ =, ⌘ − et ⌘ 0 : ils ne
// se lisent pas ici, sinon la taille changerait deux fois.
window.addEventListener("keydown", (event) => {
  if (!event.metaKey || event.ctrlKey || event.altKey) return;
  if (event.key === "+" || (event.key === "=" && event.shiftKey)) {
    window.__TAURI_INTERNALS__.invoke("window_zoom", { step: 1 });
  }
});
