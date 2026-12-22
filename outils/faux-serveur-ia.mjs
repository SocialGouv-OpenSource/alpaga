#!/usr/bin/env node
// Faux serveur local du prototype « Résumer les non-lus » : il imite le contrat
// « chat completions » (réponse au fil de l'eau), sans aucun modèle. Il sert à
// essayer la version d'essai sans clé, et à montrer ce qui sort de l'app : il
// affiche tout ce qu'il reçoit.
//
//   node outils/faux-serveur-ia.mjs            écoute sur 127.0.0.1:8787
//   node outils/faux-serveur-ia.mjs --lent     un mot toutes les 120 ms
//   node outils/faux-serveur-ia.mjs --panne    répond par une erreur 500
//
// Dans la version d'essai : Réglages du résumé par IA → fournisseur « Faux
// serveur local ». Sa « réponse » n'est pas un résumé : ce sont les points
// attendus de la conversation, lus dans src/lib/ia-conversations.json.

import { createServer } from "node:http";
import { readFileSync } from "node:fs";

const PORT = 8787;
const lent = process.argv.includes("--lent");
const panne = process.argv.includes("--panne");
const corpus = JSON.parse(readFileSync(new URL("../src/lib/ia-conversations.json", import.meta.url), "utf8"));

/** La conversation fictive dont un message non lu figure dans le texte reçu. */
function reconnaitre(texte) {
  return [...corpus.conversations, ...(corpus.horsEvaluation ?? [])].find((c) =>
    c.messages.slice(c.nonLusDepuis).some((m) => texte.includes(m.texte.split("\n")[0])),
  );
}

function liste(points) {
  return points?.length ? points.map((p) => `- ${p}`).join("\n") : "Aucune";
}

function reponse(conversation) {
  if (!conversation) {
    return "[Simulation : aucun modèle n’a été appelé.]\nCe texte ne vient pas d’une conversation fictive connue du faux serveur.";
  }
  const a = conversation.attendus ?? {};
  return [
    "[Simulation : aucun modèle n’a été appelé. Voici les points attendus de cette conversation fictive.]",
    `En bref : ${conversation.sujet}.`,
    `Décisions :\n${liste(a.decisions)}`,
    `Questions pour vous :\n${liste(a.questions)}`,
    `Échéances :\n${liste(a.echeances)}`,
  ].join("\n\n");
}

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const serveur = createServer(async (req, res) => {
  if (req.method !== "POST" || req.url !== "/v1/chat/completions") {
    res.writeHead(404, { "Content-Type": "application/json" }).end('{"error":"adresse inconnue"}');
    return;
  }
  let corps = "";
  for await (const bloc of req) corps += bloc;
  let demande;
  try {
    demande = JSON.parse(corps);
  } catch {
    res.writeHead(400, { "Content-Type": "application/json" }).end('{"error":"JSON illisible"}');
    return;
  }
  const cle = req.headers.authorization;
  const utilisateur = demande.messages?.find((m) => m.role === "user")?.content ?? "";
  const conversation = reconnaitre(utilisateur);
  console.log("\n──────── demande reçue", new Date().toLocaleTimeString("fr-FR"), "────────");
  console.log("Modèle          :", demande.model, "· flux :", demande.stream === true ? "oui" : "non");
  // La clé n'est jamais affichée : seulement sa présence et sa longueur.
  console.log("Authorization   :", cle ? `présent (${cle.length} caractères)` : "absent");
  console.log("Octets reçus    :", Buffer.byteLength(corps));
  console.log("Conversation    :", conversation ? `${conversation.id} (#${conversation.canal})` : "inconnue");
  console.log("Messages du contrat :", (demande.messages ?? []).map((m) => `${m.role} (${m.content.length} caractères)`).join(", "));
  console.log("──── texte envoyé (rôle « user ») ────");
  console.log(utilisateur);

  if (panne) {
    res.writeHead(500, { "Content-Type": "application/json" }).end('{"error":"panne simulée"}');
    return;
  }
  res.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-cache", Connection: "keep-alive" });
  const morceau = (delta, fin = null) =>
    res.write(`data: ${JSON.stringify({ object: "chat.completion.chunk", model: demande.model, choices: [{ index: 0, delta, finish_reason: fin }] })}\n\n`);
  morceau({ role: "assistant", content: "" });
  // Mot par mot, espaces et retours à la ligne compris.
  for (const mot of reponse(conversation).match(/\s*\S+/g) ?? []) {
    if (res.destroyed) return;
    morceau({ content: mot });
    await pause(lent ? 120 : 25);
  }
  morceau({}, "stop");
  res.end("data: [DONE]\n\n");
});

serveur.listen(PORT, "127.0.0.1", () => {
  console.log(`Faux serveur d’IA : http://127.0.0.1:${PORT}/v1/chat/completions (Ctrl+C pour arrêter)`);
  console.log("Aucun modèle n’est appelé ; rien ne sort de ce poste.");
});
