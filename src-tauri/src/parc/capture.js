// Le son du micro, en petits blocs mono, vers `ecoute.js`. Rien n'est gardé.
class Capture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.bloc = new Float32Array(1024);
    this.place = 0;
  }
  process(entrees) {
    for (const valeur of entrees[0]?.[0] ?? []) {
      this.bloc[this.place++] = valeur;
      if (this.place < this.bloc.length) continue;
      this.port.postMessage(this.bloc, [this.bloc.buffer]);
      this.bloc = new Float32Array(1024);
      this.place = 0;
    }
    return true;
  }
}
registerProcessor("capture-parc", Capture);
