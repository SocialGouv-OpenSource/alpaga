# Politique de signature du code (Code signing policy)

Cette page est en anglais d’abord : la SignPath Foundation, à qui la signature des installateurs Windows est demandée, la lit. Un résumé en français suit.

## Code signing policy

**Status.** The Windows installers are not signed yet. An application to the SignPath Foundation is being prepared. Once it is accepted, the following applies to every Windows release:

> Free code signing provided by [SignPath.io](https://signpath.io), certificate by [SignPath Foundation](https://signpath.org).

**What is signed.** Only files built from the source code of this repository, by GitHub Actions, for a version tag (`v*`): the application (`alpaga.exe`), its installer (`Alpaga-Windows-x64-setup.exe`) and its MSI package (`Alpaga-Windows-x64.msi`). Other builds are never signed.

**Team roles.**

- Committers and reviewers: the [contributors](https://github.com/SocialGouv-OpenSource/alpaga/graphs/contributors) who have write access to this repository. Changes proposed by anyone else are reviewed by one of them before they are merged.
- Approver: [gary-van-woerkens](https://github.com/gary-van-woerkens), who approves each signing request by hand.

The GitHub organisation requires two-factor authentication for all its members. The same applies to SignPath accounts.

**Privacy policy.** Alpaga has no usage statistics and no crash reports. On a computer, it connects to:

- the Tchap server chosen by the user, and Tchap’s identity server, to provide the service;
- GitHub, at startup and then every six hours, to look for an update. GitHub sees the IP address of the computer and the time, never the Tchap account;
- the website of a link the user types, to show its preview.

Details, in French: [donnees-personnelles.md](donnees-personnelles.md).

**Installing and uninstalling.** The setup program installs Alpaga for the current user, without administrator rights; the MSI package installs it for the whole computer. Either way, Alpaga is removed from Windows Settings > Apps > Installed apps.

**Reporting a problem.** A security issue, or a signed file that looks wrong: see [SECURITY.md](../SECURITY.md).

## En français

- **Aujourd’hui**, les installateurs Windows ne sont pas signés. Un dossier est en préparation auprès de la SignPath Foundation, qui signe gratuitement des logiciels libres.
- **Si elle accepte**, Windows affichera « SignPath Foundation » comme éditeur. Chaque version sera approuvée à la main avant d’être signée.
- **Ne seront signés** que les fichiers construits par GitHub Actions depuis ce dépôt, pour un tag de version.
- **Sur Mac**, la signature passe par Apple, au nom de l’équipe de développement de la DNUM (voir [Construire les installateurs](../README.md#construire-les-installateurs)).
