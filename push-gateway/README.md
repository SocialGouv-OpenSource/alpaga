# Passerelle de notifications push d'Alpaga

Sur iPhone, iOS met Alpaga en pause quelques secondes après qu'on le quitte :
l'app ne reçoit plus rien du serveur Tchap. Pour prévenir quand même, l'iPhone
s'abonne auprès d'Apple (APNs) et Alpaga déclare ce jeton au serveur Tchap
(un « pusher » Matrix). À chaque message qui concerne la personne, le serveur
appelle cette passerelle, qui réveille le téléphone par Apple. Sur Android,
c'est le même principe avec Google (Firebase Cloud Messaging, FCM).

```
Serveur Tchap ──POST /_matrix/push/v1/notify──▶ Passerelle (Cloudflare Worker) ─┬─HTTP/2──▶ APNs ──▶ iPhone
                                                                                └─────────▶ FCM ───▶ Android
```

Les abonnements sont au format `event_id_only` : la passerelle ne reçoit que
les identifiants du salon et du message et le nombre de non-lus, jamais le
texte ni l'auteur. La notification dit donc « Nouveau message ».

Elle tourne sur l'offre gratuite de Cloudflare Workers (sans carte bancaire,
100 000 appels par jour), à l'adresse `https://alpaga-push.alpaga.workers.dev`.
FCM est gratuit lui aussi (formule Spark de Firebase, sans carte bancaire).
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

### Android (FCM)

Une fois, avec le projet Firebase de l'app (formule Spark) :

1. Dans la console Firebase, Paramètres du projet, Comptes de service :
   « Générer une nouvelle clé privée ». Le fichier JSON téléchargé est un
   secret : le garder hors du dépôt.
2. Depuis ce dossier :

   ```bash
   npx wrangler secret put FCM_SERVICE_ACCOUNT < /chemin/vers/compte-de-service.json
   ```

   Le secret sert aussitôt, sans redéployer. Le fichier peut ensuite être
   supprimé : une nouvelle clé se génère au besoin.

L'API Firebase Cloud Messaging (V1) doit être activée dans le projet ; elle
l'est d'office dans un projet récent. Sans ce secret, la passerelle ignore les
notifications pour Android et le signale dans son journal.

## Applications servies

| Identifiant du pusher            | Envoi               | Builds                     |
| -------------------------------- | ------------------- | -------------------------- |
| `fr.gouv.social.alpaga.ios`      | Apple, production   | TestFlight et App Store    |
| `fr.gouv.social.alpaga.ios.dev`  | Apple, bac à sable  | app installée depuis Xcode |
| `fr.gouv.social.alpaga.android`  | Google (FCM)        | toutes les versions        |

Pour Android, la passerelle envoie un message de données, sans texte à
afficher : `room_id`, `event_id` et `unread` (nombre de non-lus), en chaînes.
L'app écrit elle-même la notification, et pourra y mettre l'auteur et le texte.
Il est prioritaire pour un message, normal pour un simple changement du nombre
de non-lus.

## Réponses au serveur

- Jeton refusé par Apple ou Google (app désinstallée, jeton invalide ou d'un
  autre projet) : il est renvoyé dans `rejected`, et le serveur supprime
  l'abonnement.
- Apple ou Google injoignable ou saturé : réponse 502, le serveur réessaie
  plus tard.
- Clé du compte de service absente ou refusée par Google : les notifications
  pour Android sont ignorées et les abonnements gardés ; le journal le signale.

## Essai

`npm test` (Node 23.6 ou plus) : la passerelle face à de faux serveurs d'Apple
et de Google, avec des clés créées pour l'essai. Rien ne sort sur le réseau.
