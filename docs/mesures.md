# Mesures du démarrage et de la mémoire (#703)

Combien de temps Alpaga met à démarrer, et combien de mémoire il occupe : deux sources, à refaire à chaque changement qui touche le démarrage, la liste des salons ou ce que la page garde.

## 1. Les essais de la CI

Ils tournent à chaque lancement de « Vérifications ». Chacun écrit une ligne « Mesure », en annotation du job : sur la page du lancement, dans le résumé, ou par l’API :

```bash
gh api repos/SocialGouv-OpenSource/alpaga/check-runs/<identifiant du job>/annotations --jq '.[]|select(.title=="Mesure")|.message'
```

En local, la ligne s’écrit dans la sortie de l’essai :

```bash
cargo test --manifest-path src-tauri/Cargo.toml relance_avec_500_salons_mesuree -- --nocapture
```

| Essai | Ce qu’il mesure |
|---|---|
| `rooms_tests::liste_de_500_salons_mesuree` (#702) | Le calcul de la liste de 500 salons : le premier, un calcul entier, puis un recalcul sans changement et un recalcul après le changement d’un seul salon |
| `rooms_tests::relance_avec_500_salons_mesuree` (#703) | La relance de l’app sur une base de 500 salons : session rouverte, tâches de fond lancées, liste envoyée à l’interface, et les requêtes au serveur des 3 premières secondes, par chemin |

Les deux essais prennent 500 salons. `ALPAGA_SALONS` en choisit un autre nombre, pour comparer des tailles :

```bash
ALPAGA_SALONS=1000 cargo test --manifest-path src-tauri/Cargo.toml relance_avec_500_salons_mesuree -- --nocapture
```

Les essais tournent sur le faux serveur, dans un moteur compilé sans optimisation, sur une machine de la CI partagée : seuls les écarts entre deux lancements comptent, pas les valeurs absolues. Les plafonds des essais sont larges : ils n’attrapent que les dérives grossières.

### Relevés

| Date | Lancement | Mesure |
|---|---|---|
| 21/12/2026 | 50897434378 | Relance avec 500 salons, règles d’accès gardées sur l’appareil (#733) : session rouverte en 4 173 ms, 10 tâches de fond, liste envoyée à l’interface à 4 586 ms. 13 requêtes au serveur dans les 3 premières secondes, aucune lecture de règle d’accès |
| 20/12/2026 | 50686503817 | Relance avec 500 salons : session rouverte en 5 736 ms (clé de la base dérivée comprise), 10 tâches de fond, liste envoyée à l’interface à 6 415 ms. 385 requêtes au serveur dans les 3 premières secondes, dont 365 lectures de la règle d’accès d’un salon |
| 20/12/2026 | 50681586416 | Liste de 500 salons : calcul entier 205 ms ; après #702, 5 ms sans changement et 6 ms pour un salon changé |

### Selon le nombre de salons

Relevé du 23/12/2026, sur un Mac, moteur compilé avec les optimisations, faux serveur, médiane de trois passages.

| Salons | Session rouverte | Liste envoyée à l’interface | Premier calcul de la liste | Recalcul, un salon changé |
|---|---|---|---|---|
| 125 | 131 ms | 397 ms | 2 ms | moins de 1 ms |
| 300 | 115 ms | 379 ms | 14 ms | moins de 1 ms |
| 500 | 124 ms | 397 ms | 10 ms | moins de 1 ms |
| 1 000 | 126 ms | 406 ms | 19 ms | moins de 1 ms |

Le nombre de salons, à lui seul, ne ralentit pas la relance. Ces salons sont vides, sans message ni membre : un vrai salon coûte plus cher, et ces durées sont donc un minimum.

Dans cet essai, le nombre de requêtes ne dit rien de l’app : le faux serveur répond une erreur sans JSON aux lectures de la règle d’accès, que le moteur prend pour un pare-feu et redemande trois fois, à un rythme raccourci pour les essais.

## Budget

Sur un Mac, avec un compte d’environ 300 salons :

- la liste des salons affichée en moins de 2 s après le lancement ;
- moins de 500 Mo en fin de journée, pour toute l’app : le moteur et les processus de la page.

La mémoire se compte comme dans la colonne « Mémoire » du Moniteur d’activité : c’est le chiffre que voit l’agent. Il est plus grand que la mémoire résidente (RSS) que donnent `ps` et d’autres outils : les deux ne se comparent pas.

Ce que le lancement ne fait plus, ou plus tout de suite :

| Poste | Avant | Maintenant |
|---|---|---|
| Règles d’accès Tchap | une requête par salon à chaque lancement | gardées sur l’appareil (#733) ; un salon sans règle n’est plus redemandé (#735) |
| Index de recherche | la remontée de l’historique partait avec la session | elle attend la première synchronisation, puis 30 s (#703) |
| Fils chargés dans la page | gardés jusqu’à la déconnexion | raccourcis pour les canaux quittés depuis longtemps (#731) |
| Liste des salons | recalculée en entier à chaque changement | seules les lignes des salons qui changent (#702) |

Le budget se vérifie sur un vrai Mac, par la procédure de recette plus bas : la CI ne mesure que des écarts.

## Où va la mémoire de la page

Relevé du 23/12/2026, sans contenu réel : la démo dans Chromium pour le tas, des messages fabriqués pour le poids des canaux, un Mac.

| Ce qui est mesuré | Résultat |
|---|---|
| 120 canaux quittés, raccourcis à 50 messages (#731) | 8 Mo |
| Les mêmes gardés entiers, à 500 messages, comme avant #731 | 70 Mo |
| Tas de la page, démo ouverte | 4 Mo |
| Tas après 144 visites de canaux | 6 Mo, soit environ 8 Ko par visite |

Les canaux gardés ne pèsent donc presque plus rien, et la page ne fuit pas d’une visite à l’autre. Les libérer tout à fait ferait gagner au plus 8 Mo, et perdre leur affichage immédiat au retour, les suggestions de mentions et la recherche dans les messages chargés. Le reste de la mémoire de la page est à WebKit : images décodées, code compilé, couches d’affichage. Le bilan du journal, plus bas, dit quel processus grossit au fil de la journée : c’est lui qu’il faut lire avant de choisir quoi réduire.

### Un long canal remonté (#1489)

Relevés du 27/12/2026, sur un Mac de GitHub : la page seule dans WebKit, sans le moteur, avec des données fictives et un canal de mille messages. Médiane de six passages par version, lancement 52065489506, sauf la première ligne : un chiffre par passage, deux passages par version, lancements 52038872355 et 52045901371.

| Ce qui est mesuré | Avant | Canal rouvert sur ses 50 derniers messages (#1502) | Et seules les lignes changées redessinées (#1496) |
|---|---|---|---|
| Arrivée d’un message, mille messages affichés | 145 et 91 ms | pas mesuré | 26 et 17 ms, sans #1502 |
| Retour dans le canal après une minute | 1 373 ms | 197 ms | 180 ms |
| Mémoire au plus haut pendant ces retours | 255 Mo | 222 Mo | 222 Mo |
| Mémoire au plus haut, première remontée comprise | 575 Mo | 560 Mo | 450 Mo |

Une ligne de la conversation ne se redessine que si ses entrées changent : un texte qui dépend de l’heure doit donc lui arriver en entrée (`MessageItem`, dans `src/components/Messages.tsx`). Sans #1502, #1496 faisait monter la mémoire quand le même canal était remonté plusieurs fois de suite (805 Mo contre 671) ; avec elle, cette hausse ne se retrouve pas, sans qu’on sache pourquoi.

## 2. Le journal des postes

Le journal de l’app (`alpaga.log` ; sur Mac, `~/Library/Logs/fr.gouv.social.alpaga/`) note chaque étape du démarrage, avec sa durée depuis le lancement et la mémoire du moteur (#705) :

```text
démarrage : trousseau lu à 40 ms (mémoire du moteur 60 Mo)
démarrage : base locale ouverte à 180 ms (mémoire du moteur 80 Mo)
démarrage : session rouverte à 412 ms (mémoire du moteur 96 Mo)
démarrage : liste des salons à 655 ms (312 salons, calculée en 48 ms, mémoire du moteur 110 Mo)
démarrage : première synchronisation à 1840 ms (mémoire du moteur 130 Mo)
```

Ensuite, toutes les 30 min : la mémoire, le nombre de salons, la taille des bases, et le bilan des recalculs de la liste sur la période (nombre, moyenne, maximum). Sur Mac, la mémoire est celle de toute l’app, comme dans le Moniteur d’activité, avec sa répartition :

```text
session : mémoire 420 Mo (moteur 180, page 190, graphismes 45, réseau 5), 312 salons dans la liste, bases …
```

La page tourne dans les processus de WebKit : « Alpaga Web Content » dans le Moniteur d’activité est « page » ici. Les étapes du démarrage ne notent que le moteur. Sous Linux, le bilan ne compte que lui, en mémoire résidente ; sous Windows, rien n’est lu encore.

Jusqu’à la 0.4.18, le journal du Mac notait la mémoire résidente du moteur seul : ces relevés ne se comparent pas aux nouveaux.

Le journal contient les identifiants des salons et des personnes : il ne se joint jamais à un ticket du dépôt. Les lignes « démarrage : » et « session : » n’en contiennent pas, mais décrivent l’usage d’une personne : elles non plus ne se publient pas.

### Procédure de recette, sur Mac

1. Quitter Alpaga, puis le relancer.
2. Dans le journal, relever les lignes « démarrage : » de ce lancement.
3. Relever les lignes « session : » : après 1 h, puis en fin de journée.
4. Comparer au budget. Ces chiffres décrivent l’usage d’une personne : ils ne se publient ni dans un ticket, ni dans une PR. Seul le constat s’écrit dans #703 : budget tenu ou non, et le poste à réduire.
