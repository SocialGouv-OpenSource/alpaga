export interface Produit {
  nom: string;
  departement: string;
  phase: number;
  audience: number;
  alias?: string[];
}
export type Commande =
  | { action: "mur" | "retour" | "silence" | "vide" | "inconnu" }
  | { action: "bouger"; sens: 1 | -1 }
  | { action: "choisir"; n: number }
  | { action: "groupe"; ids: number[]; titre: string; departement?: string; confirmer?: boolean; partiel?: boolean };
export const PHASES: string[];
export const AUDIENCES: string[];
export function normaliser(texte: string): string;
export function departementsDe(produits: Produit[]): string[];
export function creerCommandes(produits: Produit[]): (texte: string, options?: { dicte?: boolean }) => Commande;
