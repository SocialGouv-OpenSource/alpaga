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
- Notification mal formée (identifiants, nombre de non-lus), sans appareil ou
  de plus de 5 appareils : réponse 400. Corps de plus de 8 Kio : réponse 413.
  Corps annoncé autrement qu'en JSON (`content-type`) : réponse 415, sans le
  lire.
- Plus de 30 notifications en une minute pour un même appareil : les
  suivantes sont abandonnées sans appel à Apple, et le serveur reçoit une
  réponse normale. Elles ne disent que « Nouveau message », et la suivante
  passera.
- Apple injoignable ou saturé : réponse 502, le serveur réessaie plus tard.

## Appels abusifs

L'adresse de la passerelle figure dans le code de l'app, qui est public :
n'importe qui peut l'appeler. Les refus ci-dessus se font tous sans appel à
Apple. Le journal ne garde ni le contenu d'un appel refusé ni le jeton d'un
appareil.

La limite par appareil (`[[ratelimits]]` de `wrangler.toml`) est
approximative, et comptée à part dans chaque centre de Cloudflare. Il n'y a
pas de limite par adresse IP : les appels légitimes viennent tous des
quelques serveurs Tchap.

Limite : un appel refusé par le Worker compte quand même dans le quota gratuit
de Cloudflare (100 000 requêtes par jour). Ces refus protègent Apple et les
téléphones, pas le quota. Seule une règle placée avant le Worker, dans le
compte Cloudflare, protège le quota (#169).

Tests des refus : `npm test`, avec Node 22.18 ou plus récent, sans dépendance.
