#!/bin/bash
# Synapse jetable pour l'essai de bout en bout (#489) : un vrai serveur Matrix, cinq comptes
# créés à chaque lancement, la synchronisation simplifiée (MSC4186) que l'app utilise.
#
# Usage : outils/synapse-essai.sh demarrer <fichier d'environnement>
#         outils/synapse-essai.sh arreter
# Le fichier d'environnement (sourçable) donne : ALPAGA_ESSAI_SERVEUR, ALPAGA_ESSAI_UTILISATEUR_A
# à _E (alice et bob ; carole et david pour la clé de récupération et la vérification entre
# sessions, #845 ; emile pour le profil qu'une version laisse à la suivante, #910),
# ALPAGA_ESSAI_MOT_DE_PASSE. Les comptes n'existent que le temps du
# lancement ; le serveur ne parle qu'à localhost et n'envoie rien dehors (pas de statistiques,
# pas de fédération).
# Prérequis : docker. Sur un runner de GitHub, rien d'autre.
set -euo pipefail

# Version épinglée par son condensat (v1.167.1) : une mise à jour de Synapse est un choix.
IMAGE=matrixdotorg/synapse@sha256:7349ce7195d8154b9aa1ba683cbae695d94b8eae172819bd3b372b94f2eb0550
NOM=alpaga-synapse-essai
PORT=8008
SERVEUR="http://localhost:$PORT"

arreter() { docker rm -f "$NOM" >/dev/null 2>&1 || true; }

case "${1:-}" in
  arreter) arreter; exit 0 ;;
  demarrer) ;;
  *) echo "Usage : $0 demarrer <fichier d'environnement> | arreter" >&2; exit 2 ;;
esac
SORTIE=${2:?il faut un fichier denvironnement}

arreter
DONNEES=$(mktemp -d)
chmod 777 "$DONNEES" # le conteneur écrit avec son propre utilisateur
docker run --rm -e SYNAPSE_SERVER_NAME=localhost -e SYNAPSE_REPORT_STATS=no \
  -v "$DONNEES:/data" "$IMAGE" generate >/dev/null
sudo chmod -R a+rwX "$DONNEES" # fichiers créés par le conteneur, sous son utilisateur
SECRET=$(openssl rand -hex 16)
echo "registration_shared_secret: \"$SECRET\"" >> "$DONNEES/homeserver.yaml"
cat >> "$DONNEES/homeserver.yaml" <<'YAML'
enable_registration: false
federation_domain_whitelist: []
suppress_key_server_warning: true
# Pas de limite : l essai enchaîne les requêtes.
rc_message: {per_second: 1000, burst_count: 1000}
rc_login:
  address: {per_second: 1000, burst_count: 1000}
  account: {per_second: 1000, burst_count: 1000}
  failed_attempts: {per_second: 1000, burst_count: 1000}
rc_registration: {per_second: 1000, burst_count: 1000}
rc_room_creation: {per_second: 1000, burst_count: 1000}
rc_joins:
  local: {per_second: 1000, burst_count: 1000}
# Synapse ne publie aucun salon dans l annuaire sans cette règle ; un forum y va (#1750).
room_list_publication_rules: [{action: allow}]
experimental_features:
  msc3575_enabled: true
  msc4186_enabled: true
YAML
sudo chmod -R a+rwX "$DONNEES"

docker run -d --name "$NOM" -p "127.0.0.1:$PORT:8008" -v "$DONNEES:/data" "$IMAGE" >/dev/null
for _ in $(seq 1 60); do
  curl -fsS "$SERVEUR/_matrix/client/versions" >/dev/null 2>&1 && break
  sleep 2
done
curl -fsS "$SERVEUR/_matrix/client/versions" >/dev/null || { docker logs "$NOM" | tail -30; echo "Synapse ne démarre pas" >&2; exit 1; }

MOT_DE_PASSE=$(openssl rand -hex 12)
for u in alice bob carole david emile; do
  docker exec "$NOM" register_new_matrix_user -c /data/homeserver.yaml -u "$u" -p "$MOT_DE_PASSE" --no-admin "http://localhost:8008" >/dev/null
done

# La synchronisation simplifiée doit répondre : sans elle, l'app ne marche pas.
jeton=$(curl -fsS -X POST "$SERVEUR/_matrix/client/v3/login" -H 'Content-Type: application/json' \
  -d "{\"type\":\"m.login.password\",\"identifier\":{\"type\":\"m.id.user\",\"user\":\"alice\"},\"password\":\"$MOT_DE_PASSE\"}" |
  python3 -c 'import json,sys; print(json.load(sys.stdin)["access_token"])')
curl -fsS -X POST "$SERVEUR/_matrix/client/unstable/org.matrix.simplified_msc3575/sync?timeout=0" \
  -H "Authorization: Bearer $jeton" -H 'Content-Type: application/json' \
  -d '{"lists":{"salons":{"ranges":[[0,9]],"required_state":[],"timeline_limit":1}}}' >/dev/null ||
  { docker logs "$NOM" | tail -30; echo "La synchronisation simplifiée (MSC4186) ne répond pas" >&2; exit 1; }

cat > "$SORTIE" <<ENV
export ALPAGA_ESSAI_SERVEUR=$SERVEUR
export ALPAGA_ESSAI_UTILISATEUR_A=alice
export ALPAGA_ESSAI_UTILISATEUR_B=bob
export ALPAGA_ESSAI_UTILISATEUR_C=carole
export ALPAGA_ESSAI_UTILISATEUR_D=david
export ALPAGA_ESSAI_UTILISATEUR_E=emile
export ALPAGA_ESSAI_MOT_DE_PASSE=$MOT_DE_PASSE
ENV
echo "Synapse prêt sur $SERVEUR : comptes alice, bob, carole, david et emile, synchronisation simplifiée disponible"
