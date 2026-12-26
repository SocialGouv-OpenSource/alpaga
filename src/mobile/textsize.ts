// Taille du texte du système (#953, #1003, RGAA 10.4, WCAG 1.4.4) : la page suit le réglage
// du téléphone, comme les apps natives. `-webkit-text-size-adjust` grossit tout le texte de la
// page, sans toucher aux marges ni aux icônes ; mobile.css en exempte ce qui est dessiné dans
// une case de taille fixe.
// - iPhone : WebKit donne la taille choisie (Dynamic Type) par `font: -apple-system-body`,
//   17 px par défaut, 23 px au plus grand des tailles ordinaires, 53 px au plus grand des
//   tailles d'accessibilité.
// - Android : MainActivity donne l'échelle de police (`window.AlpagaAndroid.fontScale`), et
//   règle la WebView pour que ce soit la page, et non elle, qui grossisse le texte.

/** Taille du corps de texte d'iOS au réglage par défaut. */
const DEFAULT_BODY = 17;
/** Au-delà de 200 %, la mise en page du téléphone ne tient plus ; c'est ce que demande le RGAA. */
const MAX_SCALE = 2;
const MIN_SCALE = 0.8;

/** Échelle gardée entre 80 % et 200 % ; 1 si on ne la connaît pas. */
export function clampScale(scale: number): number {
  if (!Number.isFinite(scale) || scale <= 0) return 1;
  return Math.min(MAX_SCALE, Math.max(MIN_SCALE, scale));
}

/** Échelle du texte pour un corps de texte d'iOS de `body` px ; 1 si on ne sait pas. */
export const textScale = (body: number): number => clampScale(body / DEFAULT_BODY);

/** Ce qui lit l'échelle du système sur ce téléphone, ou `null` s'il n'y a rien à suivre. */
function scaleReader(): (() => number) | null {
  const bridge = (window as { AlpagaAndroid?: { fontScale?(): number } }).AlpagaAndroid;
  if (bridge?.fontScale) return () => clampScale(bridge.fontScale?.() ?? 1);
  // Pas sous un automate d'essai (navigator.webdriver) : WebKit sur Mac donne la taille du
  // Mac, pas celle d'iOS.
  const ios = /iPhone|iPod/.test(navigator.userAgent);
  if (!ios || navigator.webdriver || !CSS.supports("font", "-apple-system-body")) return null;
  const probe = document.createElement("span");
  probe.setAttribute("aria-hidden", "true");
  probe.style.cssText = "position:absolute;visibility:hidden;pointer-events:none;font:-apple-system-body";
  document.body.append(probe);
  return () => textScale(parseFloat(getComputedStyle(probe).fontSize));
}

/**
 * Applique la taille du texte du système, puis la suit : retour dans l'app après un
 * passage dans les Réglages, rotation, ou changement signalé par Android.
 */
export function followSystemTextSize(): void {
  const read = scaleReader();
  if (!read) return;
  const root = document.documentElement;
  const apply = () => {
    const scale = read();
    root.style.setProperty("-webkit-text-size-adjust", `${Math.round(scale * 100)}%`);
    // Grand texte (130 % et plus) : quelques rangées de choix passent en colonne (mobile.css).
    root.dataset.textScale = scale >= 1.3 ? "large" : "normal";
  };
  apply();
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") apply();
  });
  window.addEventListener("resize", apply);
  window.addEventListener("alpaga-police", apply);
}
