// Le format des trames de son reçues, lues telles qu'elles arrivent : ce fil ne déchiffre rien. Une
// trame chiffrée de LiveKit finit par la longueur de son vecteur (12) puis l'indice de sa clé (0 à 15).

type Transformed = { readable: ReadableStream; writable: WritableStream; options: { name: string } };

(self as unknown as { onrtctransform: (event: { transformer: Transformed }) => void }).onrtctransform = ({ transformer }) => {
  const count = { sealed: 0, bare: 0 };
  void transformer.readable
    .pipeThrough(
      new TransformStream<{ data: ArrayBuffer }>({
        transform(frame, controller) {
          const bytes = new Uint8Array(frame.data);
          count[bytes.length > 14 && bytes.at(-2) === 12 && bytes.at(-1)! < 16 ? "sealed" : "bare"]++;
          self.postMessage({ name: transformer.options.name, ...count });
          controller.enqueue(frame);
        },
      }),
    )
    .pipeTo(transformer.writable);
};
