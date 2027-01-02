# Alpaga Essai : lire un salon Matrix hors de Tchap

« Alpaga Essai » est une seconde application, pour les équipes qui développent Alpaga. Elle ouvre un compte Matrix qui n’est pas sur Tchap. Elle a ses propres données : votre Alpaga habituel reste connecté à Tchap, et les deux peuvent être ouvertes ensemble.

Il vous faut l’adresse du serveur, votre compte sur ce serveur et sa clé de récupération. S’il est neuf, ouvrez-le d’abord dans Element et activez-y la récupération : Alpaga ne crée pas la clé.

## Installer

1. Sur la [page des versions](https://github.com/SocialGouv-OpenSource/alpaga/releases), ouvrez la plus récente dont le titre est « Alpaga Essai » suivi d’un numéro.
2. Téléchargez le fichier de votre ordinateur : `.dmg` pour un Mac à puce Apple, `-setup.exe` pour Windows, `.deb` ou `.AppImage` pour Linux.
3. Installez-la comme Alpaga, sans retirer Alpaga. Sur Mac, glissez « Alpaga Essai » dans Applications.

Depuis la version 0.4.31-essai.2, l’application propose elle-même les versions d’essai suivantes, comme Alpaga. Si vous avez la 0.4.31-essai.1, ou un paquet `.deb` sous Linux, recommencez ces trois étapes : vos données restent.

## Se connecter

1. Sous « Votre compte n’est pas sur Tchap ? », choisissez « Autre serveur ».
2. Remplissez « Adresse du serveur » (par exemple `https://matrix.exemple.fr`).
3. Connectez-vous de l’une de ces deux façons :
   - **Avec un mot de passe.** Remplissez « Identifiant » et « Mot de passe », puis « Se connecter ». N’utilisez pas ici le mot de passe de votre compte Tchap.
   - **Par le navigateur**, si votre compte n’a pas de mot de passe. Choisissez « Se connecter par le navigateur », terminez sur la page du serveur, puis acceptez d’ouvrir Alpaga Essai.

Si le serveur ne propose pas l’une de ces façons, l’écran le dit : essayez l’autre.

## Vérifier la session

L’écran « Vérifiez cette session » s’affiche. Sans cette étape, les anciens messages chiffrés restent illisibles. Deux façons de faire :

- **Avec la clé.** Choisissez « Saisir ma clé de récupération », collez-la, puis « Vérifier cette session ».
- **Avec Element.** Ouvrez Element sur un appareil déjà vérifié. Dans Alpaga Essai, choisissez « Vérifier avec un autre appareil », acceptez la demande dans Element, comparez les emojis, puis confirmez des deux côtés (« Ils correspondent » dans Alpaga Essai). La demande peut aussi partir d’Element : Alpaga Essai l’affiche alors, avec « Accepter » et « Refuser ».

Si vous avez choisi « Plus tard », « Vérifier cette session » reste dans le menu de votre compte.

## Images et fichiers reçus

Sur Tchap, un antivirus analyse chaque fichier avant qu’il n’arrive. Un autre serveur n’en a pas : la carte du fichier dit « Fichier non analysé par un antivirus », et rien ne se télécharge avant votre clic. Une image se montre avec « Afficher », un fichier s’enregistre avec « Télécharger ». Ne le faites que si vous savez qui vous l’envoie, et pourquoi.

## Ce qui ne marche pas encore

- **Téléphone** : « Autre serveur » n’existe que sur ordinateur.

Une gêne, un message illisible ? Ouvrez un [ticket](https://github.com/SocialGouv-OpenSource/alpaga/issues), sans y écrire l’adresse du serveur ni un nom de compte.
