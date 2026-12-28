# Le PARC sur un écran partagé

Cette page dit comment installer Le PARC sur le PC Windows d'un écran posé dans une salle, que tout le monde voit. Le PARC est réservé : sans les fichiers décrits ici, l'app n'en montre rien.

Tous les noms et toutes les valeurs des exemples sont inventés.

## Avant de commencer

**N'ouvrez pas de compte Tchap sur ce PC.** Le PARC est un onglet d'Alpaga, à côté du chat : les conversations d'un compte connecté seraient à un clic, et ses notifications s'afficheraient par-dessus le mur. `"sans_compte": true`, dans `grist.json`, permet au poste de garder lui-même la clé Grist, sans compte. Le mode démo d'Alpaga sert alors à la saisir.

- **Toute personne qui ouvre la session Windows voit les produits**, sans se connecter à Alpaga.
- **Si un compte se connecte**, la clé et les données lues s'effacent. Il faut saisir la clé de nouveau.

**S'il faut quand même un compte**, prenez-en un réservé à cet écran, sans conversation, jamais celui d'une personne. Laissez alors `sans_compte` à `false`. À l'étape 4, connectez-vous au lieu de choisir « Mode démo », et décochez « Me prévenir des messages qui me concernent » dans « Notifications ».

À préparer :

- **un compte Grist réservé**, qui a accès à ce seul document, en lecture seule. La clé d'un compte a tous les droits de ce compte ;
- **l'accord de qui gère le PC.** L'app n'est pas signée pour Windows : SmartScreen avertit à l'installation. Elle s'installe sans droits d'administrateur ;
- **les fichiers de réglages**, remplis à l'avance (voir plus bas).

## Les gestes, dans l'ordre

1. **Installer Alpaga.** Si une règle du poste refuse l'app, s'arrêter là : ne pas la contourner.
2. **Ouvrir Alpaga une fois**, puis choisir « Quitter Alpaga » : fermer la fenêtre ne suffit pas.
3. **Copier les fichiers de réglages** dans `%APPDATA%\fr.gouv.social.alpaga\`. Si `integrations.json` existe déjà, y ajouter seulement les clés `parc` et `parc_au_lancement`.
4. **Rouvrir Alpaga**, choisir « Mode démo », puis « Apparence » (Ctrl + ,). Sous la case « Le PARC (essai) », une phrase dit que la clé sera gardée par ce poste, sans compte. Coller la clé dans « Clé d'accès à Grist », vérifier le nom du serveur affiché dessous, puis « Enregistrer la clé ».
5. Au même endroit, cocher **« Ouvrir Alpaga à l'ouverture de session »**.
6. **« Ouvrir le PARC »**, épingler l'onglet, puis « Plein écran ».
7. Dans les réglages d'alimentation de Windows, **empêcher la mise en veille** de l'écran et du PC.

**Vérifier avant de partir :**

- la date de lecture, en bas de la page, est celle du moment ;
- aucun bandeau ne parle de démonstration ni de produits non relus ;
- le nombre de « lignes non reprises » est celui attendu, ou absent.

**Après un redémarrage**, le mur revient seul en plein écran si `integrations.json` porte `"parc_au_lancement": true`, et si la case de l'étape 5 est cochée. Windows doit aussi ouvrir la session de lui-même, ou quelqu'un le faire.

- **Il ne s'ouvre que si aucun compte n'est connecté** dans Alpaga. Avec un compte, ou si Alpaga ne sait pas (trousseau illisible, par exemple), il reste fermé. Si un compte se connecte ensuite, le chat repasse devant.
- **Une fois par lancement.** Échap sort du plein écran. Le mur sorti ou fermé ne revient qu'au lancement suivant.
- **Si sa page ne s'ouvre pas**, Alpaga montre sa fenêtre ordinaire et la raison. Dans tous les cas, le journal d'Alpaga (`alpaga.log`) dit pourquoi, à la ligne « demandé au lancement ».
- **Après plusieurs ouvertures mal finies**, Alpaga pose une question et attend. Tant que personne n'y répond, la salle voit cette question, pas le mur. « Ouvrir quand même » le fait revenir.
- **Sans cette clé**, Alpaga revient fenêtre fermée. Il faut ouvrir sa fenêtre depuis son icône, dans la barre des tâches, puis trois clics : l'onglet épinglé, « Ouvrir le PARC », « Plein écran ». L'onglet s'ouvre depuis l'écran de connexion, sans passer par le mode démo.

**Les produits se relisent seuls** toutes les cinq minutes, tant que la page est à l'écran. Après un échec, l'attente s'allonge, jusqu'à trente minutes. Le mur garde alors la dernière lecture, avec sa date. « Actualiser » relit tout de suite. Sur un Mac au trousseau verrouillé, la page ne relit plus d'elle-même, pour ne pas refaire la demande du système. Si la fenêtre du système est affichée, c'est à elle qu'il faut répondre : dans notre essai, rouvrir le trousseau autrement ne l'a pas fermée. Au bout d'une minute sans réponse, la page affiche « la réponse n'est pas venue ». Sans cette fenêtre, déverrouillez le trousseau, puis choisissez « Actualiser ».

## Les fichiers

Trois fichiers de texte, en UTF-8. Le PARC refuse un fichier qui porte un champ inconnu, et dit à quelle ligne.

### `integrations.json`

Il allume Le PARC sur ce PC, et peut l'ouvrir en plein écran à chaque lancement d'Alpaga.

```json
{
  "parc": true,
  "parc_au_lancement": true
}
```

`parc_au_lancement` est facultatif, et n'a pas de case dans les réglages. Il ne se lit qu'au lancement. Une valeur autre que `true` ou `false` éteint tout le fichier.

### `grist.json`

Il dit où sont les produits, et ce que veulent dire les valeurs de la table. Il ne porte pas la clé, qui se colle dans l'app et va dans le trousseau de Windows.

```json
{
  "serveur": "https://grist.exemple.invalid",
  "document": "documentInvente",
  "table": "Produits",
  "sans_compte": true,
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
- **`sans_compte`** : `true`, le poste garde la clé lui-même, et elle ne sert que si aucun compte n'est connecté. `false`, ou absent : la clé est au compte connecté, et sa déconnexion l'efface. Une version d'Alpaga qui ne connaît pas ce champ refuse le fichier.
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

**Aucune version publiée d'Alpaga ne porte la voix** (#1264) : ce fichier n'y a aucun effet. Il ne sert qu'à une app construite avec la fonction Cargo `voix`, comme « Alpaga Essai Voix ». Celle-ci a son propre dossier de réglages, `%APPDATA%\fr.gouv.social.alpaga.essai-voix\` : tous les fichiers de cette page y vont.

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
- **`entree`** : facultatif. Les secondes de son données au modèle, complétées par du silence : `30`, ou `13` pour qu'un ordre soit lu à peu près deux fois plus vite. À 13, une phrase sort plus souvent mal lue. Quand la page en doute, elle la fait relire à 30. Un ordre mal lu mais plausible n'est pas relu, et s'exécute tel quel.

Le son ne quitte pas le PC. L'écoute se coupe après trois minutes sans ordre compris, et quand la session se verrouille.

Trente secondes avant cette coupure, la page prévient, une fois, et montre le bouton « Continuer l'écoute ». Un ordre compris, un nom que la page fait relire ou ce bouton font repartir les trois minutes. Une conversation à côté du micro, non. Au bout de trente minutes, l'écoute se coupe dans tous les cas.

L'aide ouverte porte les deux mêmes boutons, « Micro ouvert, couper » et « Continuer l'écoute », avant ses exemples : ils s'atteignent au clavier sans la fermer.

#### Prévenir les personnes de la salle

Ce micro entend des personnes qui n'ont rien demandé. Avant d'ouvrir la voix dans une salle, deux gestes :

1. **Vérifier que le micro ouvert se voit.** Ouvrir le micro, puis aller au fond de la salle : « Micro ouvert, couper » doit se lire de là, sur le mur, sur une fiche et avec l'aide ouverte. Le bouton grandit avec la hauteur de la page ; ses capitales font environ 40 px sur un écran de 1080.
2. **Poser une affiche à côté de l'écran**, avec ce texte. L'aide de la page le porte aussi.

> Quand l'écran affiche « Micro ouvert », il écoute toute la salle pour suivre des ordres.
>
> Le son est lu sur cet ordinateur : il n'est ni enregistré ni envoyé. Seul un ordre compris peut s'afficher à l'écran.
>
> Pour couper, utilisez le bouton « Micro ouvert, couper ».

**Ce texte est une proposition.** La personne qui répond de la salle le valide avant qu'il soit affiché. Ses limites sont dans `docs/securite.md`, « Quand une page écoute ».

## Si quelque chose ne marche pas

| Ce qu'on voit | Ce qu'il faut regarder |
|---|---|
| Aucune case « Le PARC (essai) » | `integrations.json` : son dossier, son nom (le Bloc-notes peut ajouter `.txt`), et son contenu. Alpaga doit avoir été quitté, pas seulement fermé |
| Le mur ne revient pas après un redémarrage | `parc_au_lancement` dans `integrations.json`, la case « Ouvrir Alpaga à l'ouverture de session », et qu'aucun compte n'est connecté |
| Le bandeau « Données de démonstration » | La raison est écrite à côté : le plus souvent, la clé manque, ou rien n'a encore été lu |
| La clé est refusée en mode démo | Le plus souvent, `sans_compte` n'est pas à `true` dans `grist.json`. Si une connexion vient d'être annulée ou refusée : quitter Alpaga, le rouvrir, puis la saisir de nouveau |
| Pas de champ pour la clé, seulement « Supprimer la clé et les données lues » | Si les réglages disent que tout n'est pas encore effacé, voir la ligne plus bas. Sinon, ne pas supprimer la clé tout de suite : elle est peut-être bonne. Suivre la liste sous ce tableau |
| La clé ne sert plus après une connexion annulée ou refusée | Quitter Alpaga, puis le rouvrir. Si un compte s'est ouvert, la clé est effacée : la saisir de nouveau |
| « Une clé est encore gardée sur ce poste, mais elle ne peut pas servir » | Dans les réglages, choisir « Supprimer la clé et les données lues », puis saisir la clé de nouveau |
| « Ce que ce poste gardait n'a pas encore pu être effacé en entier », dans les réglages, ou « n'est pas encore effacé en entier », sur la page | Ne pas quitter Alpaga. Déverrouiller le trousseau s'il ne l'est pas, puis choisir « Supprimer la clé et les données lues » dans les réglages. Saisir ensuite la clé de nouveau |
| « Produits non relus » | La raison est écrite à côté. Les produits d'avant restent affichés, avec leur date |
| « Le serveur est injoignable », alors qu'internet marche | Le proxy : réglé par protocole ou par un script de configuration, il fait échouer la lecture. Un proxy unique (« hôte:port ») marche |
| Des produits manquent | Le nombre de lignes non reprises, en bas de la page, puis `phases` et `audiences` dans `grist.json` |

**Pas de champ pour la clé** : une faute de réglage montre le même écran qu'une clé à remplacer. Regarder dans l'ordre :

1. Les réglages ne disent pas que tout n'est pas encore effacé. S'ils le disent, ne pas quitter Alpaga, et suivre la ligne du tableau.
2. La case « Le PARC (essai) » est cochée.
3. Le fichier s'appelle bien `grist.json` : le Bloc-notes peut ajouter `.txt`, et la page ne le signale pas.
4. La page ne signale de défaut ni dans la configuration de ce poste, ni dans l'adresse du serveur.
5. `sans_compte` est à `true` dans `grist.json`.
6. Quitter Alpaga, puis le rouvrir : une connexion annulée suffit à montrer cet écran.

Si le champ manque encore, choisir « Supprimer la clé et les données lues », puis saisir la clé de nouveau.

## Retirer Le PARC de ce PC

1. En mode démo, ou avec le compte s'il y en a un, ouvrir « Apparence », choisir « Supprimer la clé et les données lues », puis décocher la case « Le PARC (essai) ».
2. Se déconnecter s'il y a un compte, puis quitter Alpaga.
3. Effacer `integrations.json`, `grist.json` et `voix.json` du dossier de réglages, et le dossier du modèle s'il y en a un.
4. Révoquer la clé dans Grist.
