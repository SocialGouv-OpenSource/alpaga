// Le peu que les essais prennent de Node, sans ajouter @types/node aux dépendances.
declare const process: {
  readonly env: Record<string, string | undefined>;
  readonly platform: string;
  cwd(): string;
};

declare module "node:fs" {
  export function appendFileSync(chemin: string, texte: string): void;
}
