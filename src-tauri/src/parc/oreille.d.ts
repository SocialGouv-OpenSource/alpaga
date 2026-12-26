import type { Produit } from "./commandes.js";
export const PROCHES: number;
export function sonore(texte: string): string;
export function merite(texte: string): boolean;
export function creerProches(produits: Produit[]): (texte: string) => number[];
