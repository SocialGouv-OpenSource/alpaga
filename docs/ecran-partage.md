# Le PARC sur un écran partagé

Cette page dit comment installer Le PARC sur le PC Windows d'un écran posé dans une salle, que tout le monde voit. Le PARC est réservé : sans les fichiers décrits ici, l'app n'en montre rien.

Tous les noms et toutes les valeurs des exemples sont inventés.

## Avant de commencer

**Le compte Tchap du PC est sur l'écran.** Le PARC est un onglet d'Alpaga, à côté du chat. Les conversations du compte connecté sont donc à un clic, et ses notifications s'affichent par-dessus le mur. Prenez un compte réservé à cet écran, sans conversation. N'y connectez pas le compte d'une personne.

Il faut un compte connecté : sans lui, l'app ne lit pas Grist.

À préparer :

- **un compte Tchap réservé à l'écran** ;
- **un compte Grist réservé**, qui a accès à ce seul document, en lecture seule. La clé d'un compte a tous les droits de ce compte ;
- **l'accord de qui gère le PC.** L'app n'est pas signée pour Windows : SmartScreen avertit à l'installation. Elle s'installe sans droits d'administrateur ;
- **les fichiers de réglages**, remplis à l'avance (voir plus bas).

## Les gestes, dans l'ordre

1. **Installer Alpaga.** Si une règle du poste refuse l'app, s'arrêter là : ne pas la contourner.
2. **Ouvrir Alpaga une fois** et se connecter avec le compte de l'écran. Dans « Notifications », décocher « Me prévenir des messages qui me concernent ». Puis choisir « Quitter Alpaga » : fermer la fenêtre ne suffit pas.
3. **Copier les fichiers de réglages** dans `%APPDATA%\fr.gouv.social.alpaga\`. Si `integrations.json` existe déjà, y ajouter seulement la clé `parc`.
4. **Rouvrir Alpaga**, puis « Apparence » (Ctrl + ,). Sous la case « Le PARC (essai) », coller la clé dans « Clé d'accès à Grist », vérifier le nom du serveur affiché dessous, puis « Enregistrer la clé ».
5. Au même endroit, cocher **« Ouvrir Alpaga à l'ouverture de session »**.
6. **« Ouvrir le PARC »**, épingler l'onglet, puis « Plein écran ».
7. Dans les réglages d'alimentation de Windows, **empêcher la mise en veille** de l'écran et du PC.

**Vérifier avant de partir :**

- la date de lecture, en bas de la page, est celle du moment ;
- aucun bandeau ne parle de démonstration ni de produits non relus ;
- le nombre de « lignes non reprises » est celui attendu, ou absent.

**Après un redémarrage**, Alpaga revient seul, mais pas le mur. Il faut trois clics : l'onglet épinglé, « Ouvrir le PARC », « Plein écran ».

**Les produits se relisent** à l'ouverture de l'onglet, toutes les cinq minutes tant qu'il est devant, et par « Actualiser ». Si une lecture échoue, l'attente s'allonge, jusqu'à trente minutes.

## Les fichiers

Trois fichiers de texte, en UTF-8. Le PARC refuse un fichier qui porte un champ inconnu, et dit à quelle ligne.

### `integrations.json`

Il allume Le PARC sur ce PC. À enregistrer en UTF-8 **sans marque d'ordre (BOM)** : avec elle, l'app ne le lit pas, et rien ne s'allume.

```json
{
  "parc": true
}
```

### `grist.json`

Il dit où sont les produits, et ce que veulent dire les valeurs de la table. Il ne porte pas la clé, qui se colle dans l'app et va dans le trousseau de Windows.

```json
{
  "serveur": "https://grist.exemple.invalid",
  "document": "documentInvente",
  "table": "Produits",
  "colonnes": {
    "nom": "Nom",
    "departement": "Departement",
    "phase": "Phase",
    "audience": "Audience",
    "alias": "Autres_noms"
  },
  "phases": {
    "En production": 0,
    "Maintenance": 1,
    "En construction": 2,
    "À arrêter": 3,
    "En étude": 4,
    "En pause": 5,
    "En transfert": 6
  },
  "audiences": {
    "Moins de 1 000": 0,
    "1 000 à 10 000": 1,
    "10 001 à 100 000": 2,
    "100 001 à 1 million": 3,
    "Plus d'un million": 4,
    "Sans objet": 5,
    "À compléter": 6
  },
  "departements": {
    "RIV": "Rivière",
    "FOR": "Forêt"
  },
  "alias": {
    "Bigorneau": ["BG", "Bigorno"]
  },
  "titre": "Le PARC",
  "entete": "Produits inventés",
  "source": "Table des produits"
}
```

- **`serveur`** : l'adresse en `https`, avec le chemin de l'organisation s'il y en a un. La clé ne sera envoyée qu'à lui.
- **`document` et `table`** : leurs identifiants dans Grist, pas leurs titres.
- **`colonnes`** : l'identifiant de chaque colonne. `alias` peut manquer ; sinon, une liste, ou un texte séparé par des « ; ».
- **`phases` et `audiences`** : à gauche, le texte exact de la table ; à droite, le rang que la page affiche. Une ligne dont une des quatre premières colonnes est vide, ou dont la valeur n'est pas dans la liste, n'est pas reprise.
- **`departements`** et **`alias`** peuvent manquer. Le premier donne un autre nom à un département, le second d'autres noms à un produit. Un sigle d'une ou deux lettres ne se retrouve que s'il est un nom ou un alias entier.
- **`titre`, `entete`, `source`** : les textes affichés par la page. Les deux derniers peuvent manquer.

| Rang | Phase affichée | Audience affichée, par an |
|---|---|---|
| 0 | Amélioration continue | Moins de 1 000 |
| 1 | Maintien en condition opérationnelle | 1 000 à 10 000 |
| 2 | En développement | 10 001 à 100 000 |
| 3 | Décommissionnement demandé | 100 001 à 1 million |
| 4 | En cadrage | Plus d'un million |
| 5 | En sommeil | Non applicable |
| 6 | En cours de transfert | Non renseigné |

### `voix.json`

**Aucune version publiée d'Alpaga ne porte la voix** (#1264) : ce fichier n'y a aucun effet. Il ne sert qu'à une app construite avec la fonction Cargo `voix`.

La voix a besoin d'un modèle, posé à la main sur le PC. Le fichier dit où il est, et porte l'empreinte SHA-256 de chacun de ses fichiers. Un fichier changé, en plus ou en moins, et le modèle n'est pas chargé.

```json
{
  "modele": "C:\\Alpaga\\modele-inventé",
  "empreintes": {
    "config.json": "0000000000000000000000000000000000000000000000000000000000000001",
    "model.bin": "0000000000000000000000000000000000000000000000000000000000000002",
    "tokenizer.json": "0000000000000000000000000000000000000000000000000000000000000003",
    "vocabulary.txt": "0000000000000000000000000000000000000000000000000000000000000004"
  },
  "indices": ["Bigorneau", "Belvédère"]
}
```

- **`modele`** : le dossier. Dans ce fichier, chaque `\` s'écrit deux fois.
- **`empreintes`** : celles de l'exemple sont inventées. Sous PowerShell, `Get-FileHash -Algorithm SHA256 *` les donne pour tout le dossier.
- **`indices`** : quelques noms de produits fréquents, pour aider le modèle à les écrire.

Le son ne quitte pas le PC. L'écoute se coupe après trois minutes sans ordre compris, et quand la session se verrouille.

## Si quelque chose ne marche pas

| Ce qu'on voit | Ce qu'il faut regarder |
|---|---|
| Aucune case « Le PARC (essai) » | `integrations.json` : son dossier, son nom, et qu'il est sans marque d'ordre. Alpaga doit avoir été quitté, pas seulement fermé |
| Le bandeau « Données de démonstration » | La raison est écrite à côté : le plus souvent, la clé manque, ou rien n'a encore été lu |
| « Produits non relus » | La raison est écrite à côté. Les produits d'avant restent affichés, avec leur date |
| Le chat se connecte, mais pas Grist | Le proxy : réglé par protocole ou par un script de configuration, il fait échouer la lecture. Un proxy unique (« hôte:port ») marche |
| Des produits manquent | Le nombre de lignes non reprises, en bas de la page, puis `phases` et `audiences` dans `grist.json` |

## Retirer Le PARC de ce PC

1. Dans « Apparence », « Supprimer la clé et les données lues », puis décocher la case « Le PARC (essai) ».
2. Se déconnecter d'Alpaga, puis le quitter.
3. Effacer `integrations.json`, `grist.json` et `voix.json` du dossier de réglages, et le dossier du modèle s'il y en a un.
4. Révoquer la clé dans Grist.
