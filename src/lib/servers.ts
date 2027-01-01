// Serveurs Tchap des agents publics (source : configuration publique de tchap.gouv.fr).

export interface TchapServer {
  name: string;
  url: string;
}

export const TCHAP_SERVERS: TchapServer[] = [
  { name: "Social", url: "https://matrix.agent.social.tchap.gouv.fr" },
  { name: "Agents", url: "https://matrix.agent.tchap.gouv.fr" },
  { name: "Agriculture", url: "https://matrix.agent.agriculture.tchap.gouv.fr" },
  { name: "Collectivités", url: "https://matrix.agent.collectivites.tchap.gouv.fr" },
  { name: "Culture", url: "https://matrix.agent.culture.tchap.gouv.fr" },
  { name: "Développement durable", url: "https://matrix.agent.dev-durable.tchap.gouv.fr" },
  { name: "Diplomatie", url: "https://matrix.agent.diplomatie.tchap.gouv.fr" },
  { name: "DINUM", url: "https://matrix.agent.dinum.tchap.gouv.fr" },
  { name: "Éducation", url: "https://matrix.agent.education.tchap.gouv.fr" },
  { name: "Éducation 2", url: "https://matrix.agent.education2.tchap.gouv.fr" },
  { name: "Élysée", url: "https://matrix.agent.elysee.tchap.gouv.fr" },
  { name: "Externes", url: "https://matrix.agent.externe.tchap.gouv.fr" },
  { name: "Finances", url: "https://matrix.agent.finances.tchap.gouv.fr" },
  { name: "Intérieur", url: "https://matrix.agent.interieur.tchap.gouv.fr" },
  { name: "Intérieur 2", url: "https://matrix.agent.interieur2.tchap.gouv.fr" },
  { name: "Intradef", url: "https://matrix.agent.intradef.tchap.gouv.fr" },
  { name: "Justice", url: "https://matrix.agent.justice.tchap.gouv.fr" },
  { name: "Premier ministre", url: "https://matrix.agent.pm.tchap.gouv.fr" },
  { name: "SSI", url: "https://matrix.agent.ssi.tchap.gouv.fr" },
];

export const DEFAULT_SERVER = TCHAP_SERVERS[0].url;

/**
 * Serveur dont les forums restent entre ses agents : le moteur les y crée fermés aux autres
 * serveurs, pour toujours, comme le client officiel (`CLOSED_FORUMS`, `matrix/creation.rs`, #1750).
 */
export const CLOSED_FORUMS = "agent.intradef.tchap.gouv.fr";

/** Le nom du serveur de cette personne, si ses forums lui sont réservés ; sinon rien. */
export const closedForumsOf = (userId: string): string | undefined =>
  userId.slice(userId.indexOf(":") + 1) === CLOSED_FORUMS
    ? TCHAP_SERVERS.find((server) => server.url === `https://matrix.${CLOSED_FORUMS}`)?.name
    : undefined;
