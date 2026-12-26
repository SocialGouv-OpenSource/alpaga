// Windows et Linux : la taille du texte de la fenêtre principale au clavier
// (Ctrl + = − 0) et à la molette (Ctrl). Injecté par `lib.rs` ; la commande
// `window_zoom` (`zoom.rs`) ne règle que la fenêtre qui l'appelle.
(() => {
  const regler = (step) => window.__TAURI_INTERNALS__.invoke("window_zoom", { step });

  // La touche « 0 » se lit aussi à sa place sur le clavier : sur un AZERTY, elle
  // donne « à » sans Maj (#1395). Jamais avec Alt : sous Windows, AltGr compte
  // comme Ctrl + Alt, et AltGr + à tape « @ ».
  const cran = ({ key, code }) =>
    key === "-" ? -1 : key === "=" || key === "+" ? 1 : key === "0" || code === "Digit0" ? 0 : null;
  let zeroVu = false;
  window.addEventListener("keydown", (event) => {
    if (event.code === "Digit0") zeroVu = true;
    if (!event.ctrlKey || event.altKey) return;
    const step = cran(event);
    if (step !== null) regler(step);
  });
  // Windows peut garder Ctrl + Maj + 0 pour lui, et ne laisser à la page que la
  // touche relâchée.
  window.addEventListener("keyup", (event) => {
    if (event.code !== "Digit0") return;
    if (!zeroVu && event.ctrlKey && !event.altKey) regler(0);
    zeroVu = false;
  });

  // Un cran de souris (120) change la taille d'un cran ; les petits mouvements
  // d'une molette fine ou d'un pavé tactile s'additionnent jusque-là (#1395). Un
  // changement de sens ou une pause repart de zéro.
  const CRAN = 120;
  const PAUSE = 500;
  // Pincer le pavé tactile arrive aussi en molette avec Ctrl, mais chaque petit
  // événement s'y dit d'un cran entier : seul son `deltaY` compte (100 × le
  // logarithme de l'agrandissement, donc 13 environ d'une taille à la suivante).
  const PETIT = 30;
  const CRAN_PINCE = 13;
  let cumul = 0;
  let dernier = 0;
  window.addEventListener("wheel", (event) => {
    if (!event.ctrlKey) return;
    event.preventDefault();
    const pince = Math.abs(event.wheelDeltaY) >= CRAN && Math.abs(event.deltaY) < PETIT;
    const part = pince ? -event.deltaY / CRAN_PINCE : event.wheelDeltaY / CRAN;
    if (part * cumul < 0 || event.timeStamp - dernier > PAUSE) cumul = 0;
    dernier = event.timeStamp;
    cumul += part;
    // Au millième près : douze douzièmes font un cran.
    for (; Math.abs(cumul) > 0.999; cumul -= Math.sign(cumul)) regler(Math.sign(cumul));
  }, { passive: false });
})();
