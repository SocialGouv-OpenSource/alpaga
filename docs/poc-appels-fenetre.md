# POC : l'appel Tchap dans une fenêtre à part

Note de passation, 23 décembre 2026, pour la branche `gary/appels-poc-fenetre`. Prototype à lire, pas à fusionner.

> **Défaut à ne pas reprendre tel quel.** Ici, la page d'appel peut joindre **n'importe quel serveur** en `https:` et `wss:` (fonction `csp` de `src-tauri/src/appel.rs`). La version en onglet, sur `gary/appels-poc`, limite la page à **trois adresses**, lues avant de l'ouvrir : le service de jetons, et le serveur LiveKit en wss et en https.

## En bref

- **Alpaga a retenu l'onglet, pas la fenêtre à part** (décision du 23 décembre). Cette branche reste utile pour ce qu'elle a appris en vrai ; le travail se reprend depuis `gary/appels-poc`.
- Quand un appel de groupe est en cours dans un canal, « Rejoindre l'appel » ouvre Element Call dans sa propre fenêtre, avec le micro et la caméra.
- **C'est le seul des deux prototypes qu'un humain a lancé** : le 21 décembre, sur Mac. La connexion à l'appel a réussi, mais la personne était seule dans l'appel.
- Le code le plus abouti est sur **`gary/appels-poc`**, où l'appel s'ouvre dans un onglet. Sa note, `docs/poc-appels.md`, dit par où reprendre, et couvre la licence et le découpage en PR.
- Le plan des appels : [#1158](https://github.com/SocialGouv-OpenSource/alpaga/issues/1158).

## Les commits

1. **Le prototype**, celui qui a été lancé.
2. **Rejoindre seulement, jamais lancer.** Au premier essai, un bouton de secours a ouvert la page sans appel en cours : Element Call a lancé un appel et prévenu le salon. Le bouton est retiré et le moteur refuse ce cas. **Cette correction n'a pas été relancée à la main.**
3. Cette note.

## Où lire

| Fichier | Ce qu'il fait |
|---|---|
| `src-tauri/src/appel.rs` | La fenêtre, le service des fichiers, la politique de contenu, le micro et la caméra, la fermeture |
| `src-tauri/src/appel-pont.js` | Le pont entre la page et le moteur |
| `src-tauri/src/matrix/appel.rs` | L'état de l'appel, le pilote de widget du SDK, les droits donnés à la page |
| `src-tauri/src/lib.rs` | `appel_guard` : une seule commande du moteur ouverte à la fenêtre d'appel |
| `src-tauri/src/media.rs` | `alpaga-media://` fermé à la fenêtre d'appel |
| `src/components/Appel.tsx` | Le bouton dans l'en-tête du canal |

## Ce qui a marché le 21 décembre

- La page servie par `alpaga-appel://localhost` est un contexte sûr dans WebKit : micro, caméra et WebRTC y sont.
- Les droits demandés par Element Call 0.30.2 ont tous été accordés par le filtre.
- Le service de jetons a accepté Alpaga, et le serveur LiveKit a répondu. Ce serveur n'est pas sous `tchap.gouv.fr`.
- La page a tenté une commande d'un greffon de Tauri : elle a été refusée.

**Pas vu** : un autre participant, son image, son son, ni le chiffrement à plusieurs.

## Autres défauts, corrigés sur `gary/appels-poc`

- **Aucun réglage** : le bouton paraît pour tout le monde dès qu'un appel est en cours.
- **Quitter l'app pendant un appel** ne retire pas la présence de la personne dans l'appel.
- **Un participant relié à un autre service d'appel** n'est pas signalé.
- **La base est ancienne** : `main` du 21 décembre (`d9d1be6e`), avec matrix-sdk 0.20.0, qui a des failles connues, corrigées en 0.20.1. À lire ici, à écrire sur `main`.

Reste vrai dans les deux branches : l'état de l'appel est relu toutes les quatre secondes, au lieu d'être suivi.

## Construire sur Mac

```bash
npm ci
bash outils/essai-appel.sh
```

Le script télécharge Element Call depuis npm, vérifie son empreinte, et construit « Alpaga Essai Appel », une app à part qui ne touche pas à celle qui est installée. L'ouvrir depuis le Finder. Elle compte comme un nouvel appareil du compte : se déconnecter à la fin. Son journal contient des identifiants : ne pas le joindre à un ticket.

## Licence

Element Call est sous AGPL-3.0, ou sous licence commerciale d'Element ; Alpaga est sous MIT. La question de les distribuer ensemble est ouverte. Rien n'a été distribué, et aucun fichier d'Element Call n'est dans cette branche.
