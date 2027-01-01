# Rapports d’erreur : la page pour décider

Cette page sert au responsable du projet à décider d’allumer, ou non, les rapports d’erreur pour les agents (#1690, #1700). Elle décrit le code de `main` (#1702, #1703).

**Aujourd’hui, aucune version publiée n’envoie de rapport** : sans l’adresse du serveur à la construction, rien n’est relevé, écrit ni envoyé.

## Ce que cela apporte

Quand Alpaga plante ou échoue chez un agent, l’équipe ne le sait que s’il l’écrit. Un rapport dit quoi, où dans le code, sur quelle version et sur quel système.

## Ce qui part

Une liste fermée, fixée par le type `Report` de `src-tauri/src/rapports.rs` :

| Champ | Exemple ou forme |
| --- | --- |
| Type de l’erreur, un code écrit par nous | `panic`, `localStore`, `roomList`, `webviewCrash` (Android : la page a planté), `page.render.TypeError` |
| Place dans le code livré : fichier, ligne, colonne | `src-tauri/src/matrix.rs`, ou un paquet public avec sa version. Rien si la place n’est pas reconnue |
| Version d’Alpaga | `0.4.32` |
| Système et sa version | `macos 26.2.0`, sans nom de distribution sous Linux |
| Architecture | `arm64`, `x64` ou autre |
| Date et heure | sans les minutes ni les secondes |

Le format du serveur ajoute un identifiant tiré au hasard pour chaque rapport, le niveau (`fatal` ou `error`), `platform: other`, une empreinte qui range les rapports (le type, le fichier, la ligne et, pour une erreur de la page, la colonne, déjà listés), la clé publique du projet et l’en-tête `Alpaga/<version>`. Le serveur voit l’adresse IP du poste, comme tout serveur : il est réglé pour ne pas la garder.

## Ce qui ne part jamais

Texte d’un message, nom, adresse e-mail, identifiant Matrix, nom de salon ou de fichier, nom du poste, dossier personnel, adresse web, jeton, clé, journal `alpaga.log`, capture d’écran, mesure d’usage. Le message d’une panique ou d’une erreur de la page n’est jamais lu. Aucun numéro ne relie deux rapports d’un même poste.

**Une limite à connaître.** Peu d’agents sont sous Linux : le système, sa version, l’architecture et l’heure réunis peuvent y désigner un petit groupe, voire un seul poste.

## Où, qui, combien de temps

- **Hébergement** : le serveur Sentry de la Fabrique des ministères sociaux, jamais le service américain. Le lieu exact de la machine reste à confirmer.
- **Qui lit** : l’équipe `alpaga` de Sentry et les propriétaires de l’organisation (voir [sentry.md](sentry.md)).
- **Durée sur le serveur** : pas encore réglée. Elle vaut pour tout le serveur ; 30 jours sont à demander à l’équipe qui le tient.
- **Sur le poste** : un rapport en attente s’efface une fois parti, ou après 30 jours. Le dernier parti reste, sous « Voir le dernier rapport envoyé », dans la fenêtre « Rapports d’erreur ». Couper l’envoi efface tout ; seul un envoi déjà en route va au bout, 30 secondes au plus. 20 envois par jour au plus.

## Le choix par défaut proposé

**Rien ne part tant que l’agent n’a pas accepté.** C’est ce que fait le code (`WITHOUT_ANSWER`).

- Pour : l’agent décide avant le premier envoi, et rien n’est à rattraper s’il refuse.
- Contre : peu d’agents accepteront sans qu’on le leur demande, et les plantages rares échapperont à l’équipe.

L’autre choix, envoyer sauf refus, se fait en changeant cette seule valeur. L’écran (#1695) sait dire les deux.

## Avant d’allumer

| Condition | Ticket |
| --- | --- |
| La preuve qu’aucune donnée personnelle ne sort, écrite par une autre personne que l’auteur du filtre | #1699 |
| L’agent est informé, voit ce qui part et peut couper | #1695 |
| Le serveur est prêt, durée de conservation comprise | #1691 |
| Cette page à jour, avec le lieu d’hébergement | #1700 |

À l’allumage, dans la même version : [donnees-personnelles.md](donnees-personnelles.md) ne dit plus « aucun rapport d’erreur », et le [guide](guide.md) décrit le réglage.
