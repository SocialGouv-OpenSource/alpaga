# Passerelle de notifications push d'Alpaga

Sur iPhone, iOS met Alpaga en pause quelques secondes après qu'on le quitte :
l'app ne reçoit plus rien du serveur Tchap. Pour prévenir quand même, l'iPhone
s'abonne auprès d'Apple (APNs) et Alpaga déclare ce jeton au serveur Tchap
(un « pusher » Matrix). À chaque message qui concerne la personne, le serveur
appelle cette passerelle, qui réveille le téléphone par Apple.

```
Serveur Tchap ──POST /_matrix/push/v1/notify──▶ Passerelle (Cloudflare Worker) ──HTTP/2──▶ APNs ──▶ iPhone
```

Les abonnements sont au format `event_id_only` : la passerelle ne reçoit que
les identifiants du salon et du message et le nombre de non-lus, jamais le
texte ni l'auteur. La notification dit donc « Nouveau message ».

Elle tourne sur l'offre gratuite de Cloudflare Workers (sans carte bancaire,
100 000 appels par jour), à l'adresse `https://alpaga-push.alpaga.workers.dev`.
Le Worker déployé joint bien APNs en HTTP/2 (vérifié le 13 décembre 2026).

## Déployer

Une fois, avec un compte Cloudflare (gratuit) :

1. Créer une clé APNs dans le compte développeur Apple de l'équipe
   (Certificates, Identifiers & Profiles, Keys, « + », cocher Apple Push
   Notification service). Télécharger le fichier `AuthKey_XXXXXXXXXX.p8`
   (une seule fois possible) et le garder hors du dépôt.
2. Reporter son identifiant (Key ID) dans `wrangler.toml`, `APNS_KEY_ID`.
3. Depuis ce dossier :

   ```bash
   npm install
   npx wrangler login
   npx wrangler secret put APNS_KEY < /chemin/vers/AuthKey_XXXXXXXXXX.p8
   npx wrangler deploy
   ```

4. `wrangler deploy` affiche l'adresse du Worker,
   `https://alpaga-push.<compte>.workers.dev`. La reporter, suivie de
   `/_matrix/push/v1/notify`, dans `GATEWAY_URL` de `src-tauri/src/push.rs`.

Suivre les envois en direct : `npx wrangler tail`.

## Applications servies

| Identifiant du pusher            | Serveur d'Apple   | Builds                     |
| -------------------------------- | ----------------- | -------------------------- |
| `fr.gouv.social.alpaga.ios`      | production        | TestFlight et App Store    |
| `fr.gouv.social.alpaga.ios.dev`  | bac à sable       | app installée depuis Xcode |

## Réponses au serveur

- Jeton refusé par Apple (appareil désinstallé, jeton invalide) : il est
  renvoyé dans `rejected`, et le serveur supprime l'abonnement. De même pour
  un appareil invalide (app inconnue, jeton mal formé), sans appel à Apple.
- Abonnement au format complet, qui enverrait le texte ou l'auteur : tous ses
  appareils sont renvoyés dans `rejected`, sans rien envoyer à Apple, et le
  serveur supprime l'abonnement.
- Notification mal formée (identifiants, nombre de non-lus) ou de plus de
  5 appareils : réponse 400. Corps de plus de 8 Kio : réponse 413.
- Apple injoignable ou saturé : réponse 502, le serveur réessaie plus tard.
