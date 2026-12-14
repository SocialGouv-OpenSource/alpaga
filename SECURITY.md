# Sécurité d’Alpaga

## Signaler une faille

N’ouvrez pas de ticket public pour une faille de sécurité. Signalez-la en privé, avec le signalement de GitHub :
1. ouvrez l’onglet **Security** du dépôt ;
2. cliquez sur **Report a vulnerability**.

Le formulaire est aussi à [cette adresse](https://github.com/SocialGouv-OpenSource/alpaga/security/advisories/new). Seuls les responsables du dépôt voient votre signalement.

Dans la mesure du possible, indiquez :
- la version d’Alpaga (menu du compte > « À propos d’Alpaga ») et le système : Mac, Windows, iPhone ou Android ;
- les étapes pour reproduire le problème ;
- ce que la faille permet, constaté ou supposé.

N’y mettez ni vrai message, ni nom de collègue, ni jeton de session. Des données fictives suffisent : le mode démo, sur l’écran de connexion, en fournit.

## Ce qui relève de ce dépôt

- L’application Alpaga, pour le bureau et pour le téléphone.
- La passerelle des notifications push d’Alpaga.
- Les workflows qui construisent les installateurs.

Ne relèvent pas de ce dépôt :
- **Tchap lui-même** (ses serveurs et ses applications officielles) : signalez la faille à l’équipe de Tchap.
- **Une dépendance** (matrix-rust-sdk, Tauri…) : signalez la faille à son projet. Dites-nous aussi si elle touche Alpaga.

## Versions prises en charge

Alpaga est en test. Seule la dernière version publiée reçoit des correctifs de sécurité.

## Après un signalement

1. Nous accusons réception dans l’avis privé que crée votre signalement. La suite des échanges s’y passe aussi.
2. Nous corrigeons la faille, puis publions une nouvelle version.
3. L’avis est rendu public après la correction. Vous y êtes cité si vous le souhaitez.

D’ici là, merci de ne pas rendre la faille publique.

## Pour en savoir plus

- [Modèle de menaces](docs/modele-de-menaces.md) : ce qu’Alpaga protège, contre qui, et comment.
- [Constats des revues de sécurité](docs/securite.md).
- [Données personnelles](docs/donnees-personnelles.md) : ce qu’Alpaga traite, où, et qui le voit.

## In English

To report a security vulnerability, please do not open a public issue. Use GitHub’s private vulnerability reporting: open the **Security** tab, then click **Report a vulnerability**. Only the latest release receives security fixes.
