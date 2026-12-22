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

Les essais tournent sur le faux serveur, dans un moteur compilé sans optimisation, sur une machine de la CI partagée : seuls les écarts entre deux lancements comptent, pas les valeurs absolues. Les plafonds des essais sont larges : ils n’attrapent que les dérives grossières.

### Relevés

| Date | Lancement | Mesure |
|---|---|---|
| 21/12/2026 | 50897434378 | Relance avec 500 salons, règles d’accès gardées sur l’appareil (#733) : session rouverte en 4 173 ms, 10 tâches de fond, liste envoyée à l’interface à 4 586 ms. 13 requêtes au serveur dans les 3 premières secondes, aucune lecture de règle d’accès |
| 20/12/2026 | 50686503817 | Relance avec 500 salons : session rouverte en 5 736 ms (clé de la base dérivée comprise), 10 tâches de fond, liste envoyée à l’interface à 6 415 ms. 385 requêtes au serveur dans les 3 premières secondes, dont 365 lectures de la règle d’accès d’un salon |
| 20/12/2026 | 50681586416 | Liste de 500 salons : calcul entier 205 ms ; après #702, 5 ms sans changement et 6 ms pour un salon changé |

## Budget

Sur un Mac, avec un compte d’environ 300 salons :

- la liste des salons affichée en moins de 2 s après le lancement ;
- moins de 500 Mo en fin de journée, moteur et page ensemble.

Ce que le lancement ne fait plus, ou plus tout de suite :

| Poste | Avant | Maintenant |
|---|---|---|
| Règles d’accès Tchap | une requête par salon à chaque lancement | gardées sur l’appareil (#733) ; un salon sans règle n’est plus redemandé (#735) |
| Index de recherche | la remontée de l’historique partait avec la session | elle attend la première synchronisation, puis 30 s (#703) |
| Fils chargés dans la page | gardés jusqu’à la déconnexion | raccourcis pour les canaux quittés depuis longtemps (#731) |
| Liste des salons | recalculée en entier à chaque changement | seules les lignes des salons qui changent (#702) |

Le budget se vérifie sur un vrai Mac, par la procédure de recette plus bas : la CI ne mesure que des écarts.

## 2. Le journal des postes

Le journal de l’app (`alpaga.log` ; sur Mac, `~/Library/Logs/fr.gouv.social.alpaga/`) note chaque étape du démarrage, avec sa durée depuis le lancement et la mémoire du moteur (#705) :

```text
démarrage : trousseau lu à 40 ms (mémoire du moteur 60 Mo)
démarrage : base locale ouverte à 180 ms (mémoire du moteur 80 Mo)
démarrage : session rouverte à 412 ms (mémoire du moteur 96 Mo)
démarrage : liste des salons à 655 ms (312 salons, calculée en 48 ms, mémoire du moteur 110 Mo)
démarrage : première synchronisation à 1840 ms (mémoire du moteur 130 Mo)
```

Ensuite, toutes les 30 min : la mémoire du moteur, le nombre de salons, et le bilan des recalculs de la liste sur la période (nombre, moyenne, maximum).

La mémoire notée est celle du processus du moteur. Celle de la page (la WebView) tourne dans ses propres processus : sur Mac, « Alpaga Web Content » dans le Moniteur d’activité.

Le journal contient les identifiants des salons et des personnes : il ne se joint jamais à un ticket du dépôt. Seules les lignes « démarrage : » et « session : » se recopient, sans rien d’autre.

### Procédure de recette, sur Mac

1. Quitter Alpaga, puis le relancer.
2. Dans le journal, relever les lignes « démarrage : » de ce lancement.
3. Noter la mémoire d’« Alpaga » et d’« Alpaga Web Content » dans le Moniteur d’activité : au démarrage, après 1 h, puis en fin de journée.
4. Reporter les chiffres dans #703, avec le nombre de salons du compte.
