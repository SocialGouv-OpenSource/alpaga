# 0004. La parité entre le cloud et le poste tient par contrat

- **Date** : 2026-12-24, consignée le 2026-12-25
- **Statut** : proposé
- **Équipe** : synthèse
- **Équipes engagées** : synthèse, onglets
- **Tickets et PR** : #1018, #1323, #1325

## Contexte

Un même workflow d'iterion doit pouvoir tourner dans le cloud et sur le poste d'un agent. Dans le cloud, il tourne dans une image OCI, qui apporte ses outils. Sur le poste, Alpaga lance iterion dans le bac de processus du système ([0003](0003-iterion-dans-le-bac-du-systeme.md)) : il n'y a pas d'image, seulement le système de l'hôte.

Fixer les versions des outils ne suffit pas : un workflow écrit pour un conteneur Linux trouve sur le poste un autre shell, d'autres chemins, parfois un autre système. Aujourd'hui, iterion lance sans bac, sur l'hôte, un `sandbox: auto` qui ne trouve pas de moteur de conteneurs, et seul l'événement `sandbox_skipped` le signale.

## Décision

La parité tient par contrat, pas par l'environnement :

- un workflow sans outils, comme la Synthèse, tourne à l'identique partout : même binaire épinglé, même workflow, même modèle ;
- un workflow avec outils exige son image. Sur un poste qui ne peut pas la fournir, sous Windows, sous macOS ou sous Linux, il est refusé, jamais lancé sur l'hôte en mode dégradé.

Le refus arrive à l'appelant avec sa raison, comme celui du bac, pour qu'il puisse l'afficher.

## Conséquences

- Sur le poste d'un agent, une intégration ne peut compter que sur un workflow sans outils.
- Dans Alpaga, un `sandbox: auto` qui ne trouve pas de moteur de conteneurs devient un refus. Le mécanisme reste à trouver dans iterion.
- Faire tourner un workflow avec outils sur un poste demande un moteur de conteneurs ou une machine virtuelle ; sur les PC des ministères, c'est au service informatique d'activer Windows Hypervisor Platform ou WSL2.

## Options écartées

- **Lancer le workflow sur l'hôte en mode dégradé**, ce que fait `sandbox: auto` aujourd'hui : le même workflow donnerait un autre résultat selon le poste, sans que l'appelant le sache.
- **devbox pour la parité** : il passe par WSL2 sous Windows et installe Nix en mode multi-utilisateur sous macOS, deux installations qui demandent un administrateur ; il fige des outils, pas un système ni des droits.
- **La même image partout, dans une machine virtuelle** : elle exige un administrateur sur les postes visés.
