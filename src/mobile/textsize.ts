// Taille du texte du système, sur iPhone (#953, RGAA 10.4, WCAG 1.4.4) : la page suit le
// réglage « Taille du texte » (Dynamic Type), comme les apps natives. WebKit donne la taille
// choisie par `font: -apple-system-body` (17 px par défaut, 23 px au plus grand des tailles
// ordinaires, 53 px au plus grand des tailles d'accessibilité), et `-webkit-text-size-adjust`
// grossit alors tout le texte de la page, sans toucher aux marges ni aux icônes.
// Android a son propre réglage (textZoom de la WebView), posé par MainActivity.

/** Taille du corps de texte d'iOS au réglage par défaut. */
const DEFAULT_BODY = 17;
/** Au-delà de 200 %, la mise en page du téléphone ne tient plus ; c'est ce que demande le RGAA. */
const MAX_SCALE = 2;
const MIN_SCALE = 0.8;

/** Échelle du texte pour un corps de texte du système de `body` px ; 1 si on ne sait pas. */
export function textScale(body: number): number {
  if (!Number.isFinite(body) || body <= 0) return 1;
  return Math.min(MAX_SCALE, Math.max(MIN_SCALE, body / DEFAULT_BODY));
}

/**
 * Applique la taille du texte du système, puis la suit : retour dans l'app après un
 * passage dans les Réglages, rotation. Seulement sur iPhone, et pas sous un automate
 * d'essai (navigator.webdriver) : WebKit sur Mac donne la taille du Mac, pas celle d'iOS.
 */
export function followSystemTextSize(): void {
  const ios = /iPhone|iPod/.test(navigator.userAgent);
  if (!ios || navigator.webdriver || !CSS.supports("font", "-apple-system-body")) return;
  const probe = document.createElement("span");
  probe.setAttribute("aria-hidden", "true");
  probe.style.cssText = "position:absolute;visibility:hidden;pointer-events:none;font:-apple-system-body";
  document.body.append(probe);
  const root = document.documentElement;
  const apply = () => {
    const scale = textScale(parseFloat(getComputedStyle(probe).fontSize));
    root.style.setProperty("-webkit-text-size-adjust", `${Math.round(scale * 100)}%`);
    // Grand texte (130 % et plus) : quelques rangées de choix passent en colonne (mobile.css).
    root.dataset.textScale = scale >= 1.3 ? "large" : "normal";
  };
  apply();
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") apply();
  });
  window.addEventListener("resize", apply);
}
