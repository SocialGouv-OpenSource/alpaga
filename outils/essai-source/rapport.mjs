// Parcours d'essai (branche jetable), sur Mac : pourquoi une app s'est arrêtée d'elle-même, d'après le
// rapport que macOS écrit alors (`.ips` : une ligne d'en-tête, puis le rapport, les deux en JSON).

/** Le rapport, ou `null` s'il n'est pas entier : macOS peut être en train de l'écrire. */
export function ouvrir(texte) {
  try {
    const fin = texte.indexOf("\n");
    return { ...JSON.parse(texte.slice(0, fin)), ...JSON.parse(texte.slice(fin + 1)) };
  } catch {
    return null;
  }
}

/** La raison, puis les premières lignes du fil fautif : ce qu'il faut pour chercher la cause. */
export function raconter(rapport, combien = 25) {
  const { exception: e = {}, termination: t = {}, usedImages = [], threads = [], asi = {} } = rapport;
  const pile = (cadres = []) =>
    cadres.slice(0, combien).map(({ symbol, symbolLocation, imageIndex, imageOffset }, rang) => {
      const image = usedImages[imageIndex]?.name ?? "?";
      return `  ${rang} ${image} ${symbol ? `${symbol} + ${symbolLocation ?? 0}` : `+ ${imageOffset}`}`;
    });
  const fautif = threads[rapport.faultingThread] ?? threads.find(({ triggered }) => triggered);
  const lignes = [
    `exception : ${[e.type, e.signal, e.subtype, e.message].filter(Boolean).join(", ") || "aucune"}`,
    `fin : ${[t.namespace, t.code !== undefined && `code ${t.code}`, t.indicator, t.byProc && `par ${t.byProc}`, ...(t.reasons ?? []), ...(t.details ?? [])].filter(Boolean).join(", ") || "non dite"}`,
    ...Object.entries(asi).map(([image, dits]) => `${image} dit : ${[dits].flat().join(" ; ")}`),
  ];
  if (rapport.lastExceptionBacktrace) lignes.push("levée par :", ...pile(rapport.lastExceptionBacktrace));
  lignes.push(`fil fautif ${rapport.faultingThread ?? "?"}${fautif?.queue ? ` (${fautif.queue})` : ""} :`, ...pile(fautif?.frames));
  return lignes;
}
