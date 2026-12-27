export function creerRelecture(relire: () => void): {
  regarder(oui: boolean): void;
  partie(demandee: boolean): void;
  finie(reussie: boolean): boolean;
  suspendre(): void;
};
