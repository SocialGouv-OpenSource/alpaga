export const CADENCE: number;
export const PAUSE: number;
export const PHRASE_MAX: number;
export function convertir(blocs: Float32Array[], cadence: number): Int16Array;
export class Phrases {
  constructor(cadence: number, recevoir: (son: Int16Array) => void);
  commencee: boolean;
  pousser(bloc: Float32Array): number;
}
