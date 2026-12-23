# #1159 : l'appel de groupe d'un canal (maquettes)

Première version (#1158) : **rejoindre** un appel en cours, sur Mac. Ni lancement, ni sonnerie, ni conversation directe.

## Ce que je recommande

1. **Un bandeau sous l'en-tête du canal**, pas un second bouton dans l'en-tête : « Appel de groupe en cours · 3 participants » et « Rejoindre l'appel ». La « Visio » (#840) garde sa caméra et sa place en haut à droite ; l'appel a son icône (un combiné), son nom et son bouton, qui dit « l'appel » et non « la visio ».
2. **Dans la liste des canaux** : le combiné et le nombre de participants, avant les pastilles. Il reste visible sur un canal en sourdine et ne compte pas comme un non-lu. La rangée se lit « migration-tchap, appel de groupe en cours, 3 participants ».
3. **Une fenêtre à part**, 960 × 640 (mini 640 × 480), titre « Appel de groupe · #canal » dans la barre de macOS, rien d'autre autour d'Element Call. La fermer, c'est quitter l'appel, sans confirmation.
4. **Dans la fenêtre principale pendant l'appel** : une barre « En appel » en bas de la liste (« Revenir », « Quitter »), visible depuis tout canal ; le bandeau du canal devient « Vous êtes dans l'appel » et « Revenir à l'appel ».

![Appel en cours](captures/canal-appel-en-cours-clair.jpg)
![Dans l'appel](captures/canal-dans-l-appel-clair.jpg)
![Fenêtre, refus et limites](captures/fenetre-et-limites-clair.jpg)

En sombre : [appel en cours](captures/canal-appel-en-cours-sombre.jpg), [dans l'appel](captures/canal-dans-l-appel-sombre.jpg), [fenêtre et limites](captures/fenetre-et-limites-sombre.jpg).

## Refus, limites et fin

| Cas | Ce qu'Alpaga montre |
| --- | --- |
| Micro refusé par macOS | Dans la fenêtre : « Alpaga n'a pas accès au micro », « Ouvrir les réglages », « Réessayer ». |
| Caméra refusée | On rejoint sans caméra : pas d'écran bloquant, Element Call la montre coupée. **À vérifier dans le lot #1161.** |
| L'appel ne se charge pas | « Impossible de rejoindre l'appel », la raison, « Réessayer », « Ouvrir dans Tchap web ». |
| Déjà dans un autre appel | « Quitter l'appel de #x ? », « Quitter et rejoindre », « Annuler ». |
| Plateforme sans fenêtre d'appel | Le bandeau, avec « Ouvrir dans Tchap web ». |
| Serveur sans appels de groupe | Rien tant qu'aucun appel n'est en cours ; sinon le bandeau, sans bouton, avec « Votre serveur ne permet pas de le rejoindre. » **Cas à confirmer par #1160** : je ne sais pas si ce serveur-là peut quand même rejoindre. |
| Je quitte (raccrocher, « Quitter » ou fermer la fenêtre) | La fenêtre se ferme, micro et caméra relâchés ; le bandeau revient à « Rejoindre l'appel » s'il reste du monde. |
| Les autres partent | La fenêtre reste ouverte, je suis seul dans l'appel. Quand plus personne n'y est, le signe et le bandeau disparaissent. |

## Accessibilité

- Annonces (zone `status`) : « Appel de groupe en cours dans #canal, 3 participants » à l'ouverture du canal ou quand un appel y commence, **pas à chaque arrivée** ; « Vous avez rejoint l'appel de #canal » ; « Vous avez quitté l'appel ».
- Clavier : le bouton du bandeau suit l'en-tête dans l'ordre de tabulation ; la barre « En appel » est dans la liste. Au départ de la fenêtre d'appel, le focus revient au bouton qui l'a ouverte. Les annonces et le clavier à l'intérieur de l'appel sont ceux d'Element Call : à essayer avec VoiceOver dans #1161.
- Contrastes : seulement des couleurs et des boutons que l'app utilise déjà. Le combiné n'est jamais le seul signe (nombre, texte).

## Ce que j'ai regardé ailleurs

Recherche publique rapide, sans compte : les sources disent qu'Element Web signale un appel en cours dans la liste des salons et qu'Element X a un bouton d'appel dans l'en-tête du salon. **Je n'ai pas vu leurs écrans** et n'ai pas trouvé de description officielle du bouton « Rejoindre » : les maquettes suivent le style d'Alpaga, pas une copie. Le nom « Appel de groupe » vient de #1158.

## Questions pour Adrien

| | Question | Recommandation |
| --- | --- | --- |
| 1 | Bandeau sous l'en-tête, ou bouton à côté de « Visio » ? | **Bandeau** : deux boutons d'appel voisins se confondent. |
| 2 | Plateforme sans fenêtre d'appel : ouvrir dans Tchap web, ou rien ? | **Ouvrir dans Tchap web** : savoir qu'on se réunit sans pouvoir y aller est pire. |
| 3 | Serveur sans appels de groupe, alors qu'un appel est en cours : le dire ? | **Oui**, en une phrase ; ne rien montrer le reste du temps. |
| 4 | Fermer la fenêtre d'appel : quitter sans confirmation ? | **Oui.** |

Reste hors de ce ticket, et déjà dans #1158 : la licence d'Element Call (AGPL).

## Refaire les captures

`npm run dev -- --port 1437 --strictPort`, puis `node docs/conception/1159-appels/maquettes.mjs` (mode démo, sans toucher au code de l'app).
