/**
 * Le système demande de réduire les animations (RGAA 13.8). La règle de `styles.css` ne couvre
 * que le CSS : un défilement ou une animation lancés en JavaScript lisent ce réglage ici.
 */
export const reducedMotion = (): boolean => window.matchMedia("(prefers-reduced-motion: reduce)").matches;
