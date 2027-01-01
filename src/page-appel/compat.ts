// Deux fonctions que matrix-js-sdk appelle et que WebKit n'a que depuis Safari 17.4, alors que
// l'app accepte macOS 13.0. Écrites ici, et posées seulement quand elles manquent. À importer
// avant les bibliothèques.

const promises = Promise as unknown as { withResolvers?: unknown };
promises.withResolvers ??= function <T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((keep, fail) => {
    resolve = keep;
    reject = fail;
  });
  return { promise, resolve, reject };
};

const signals = AbortSignal as unknown as { any?: unknown };
// Ici un abandon qui ne vient jamais laisse son écoute sur chaque signal, ce que la fonction du
// navigateur évite. La page n'en fait pas assez pour que cela compte.
signals.any ??= (sources: Iterable<AbortSignal>) => {
  const controller = new AbortController();
  const list = [...sources];
  const aborted = list.find((source) => source.aborted);
  if (aborted) controller.abort(aborted.reason);
  else {
    for (const source of list) {
      source.addEventListener("abort", () => controller.abort(source.reason), { once: true, signal: controller.signal });
    }
  }
  return controller.signal;
};

export {};
