# 0004. La parité entre le cloud et le poste tient par contrat

- **Date** : 2026-12-24, consignée le 2026-12-25
- **Statut** : proposé
- **Équipe** : synthèse
- **Équipes engagées** : synthèse, onglets
- **Tickets et PR** : #1018, #1323, #1325, #1326

## Contexte

Le cloud, ici, est le mode cloud d'iterion, où chaque exécution d'un workflow tourne dans une image OCI qui apporte ses outils. Alpaga ne s'en sert pas aujourd'hui, mais un workflow écrit et essayé là doit pouvoir tourner sur le poste d'un agent. Sur le poste, Alpaga lance iterion dans le bac de processus du système ([0003](0003-iterion-dans-le-bac-du-systeme.md)) : il n'y a pas d'image, seulement le système de l'hôte.

Fixer les versions des outils ne suffit pas : un workflow écrit pour un conteneur Linux trouve sur le poste un autre shell, d'autres chemins, parfois un autre système. Aujourd'hui, iterion lance sans bac, sur l'hôte, un `sandbox: auto` qui ne trouve pas de moteur de conteneurs, et seul l'événement `sandbox_skipped` le signale.

## Décision

La parité tient par contrat, pas par l'environnement :

- un workflow sans outils, comme la Synthèse, tourne à l'identique partout, dans le bac de processus sur le poste : même binaire épinglé, même workflow, même modèle ;
- un workflow avec outils exige son image. Sur un poste qui a un moteur de conteneurs (Docker ou Podman), il tourne dans son conteneur, et iterion est lancé hors du bac de processus. Sur un poste qui n'en a pas, sous Windows, sous macOS ou sous Linux, il est refusé, jamais lancé sur l'hôte en mode dégradé.

Le refus arrive à l'appelant par une phrase fixe du moteur, jamais par la sortie d'iterion, comme le veut déjà `docs/modele-de-menaces.md` pour tout texte rendu à la page.

## Conséquences

- Sur le poste d'un agent sans moteur de conteneurs, une intégration ne peut compter que sur un workflow sans outils.
- Avec un moteur de conteneurs, le lanceur d'iterion n'est pas confiné : la limite E5 reste vraie pour lui dans ce cas.
- Dans Alpaga, un `sandbox: auto` qui ne trouve pas de moteur de conteneurs devient un refus (#1326).
- Sur les PC des ministères sans droits d'administrateur, il n'y a pas de moteur de conteneurs : un workflow avec outils y est refusé, sauf si le service informatique en installe un.

## Options écartées

- **Lancer le workflow sur l'hôte en mode dégradé**, ce que fait `sandbox: auto` aujourd'hui : le même workflow donnerait un autre résultat selon le poste, sans que l'appelant le sache.
- **Refuser tout workflow avec outils sur le poste, même avec un moteur de conteneurs** : les outils doivent marcher là où le poste fournit l'image. Le prix est un lanceur non confiné dans ce cas.
- **devbox pour la parité** : il passe par WSL2 sous Windows et installe Nix en mode multi-utilisateur sous macOS, deux installations qui demandent un administrateur ; il fige des outils, pas un système ni des droits.
- **La même image partout, dans une machine virtuelle** : elle exige un administrateur sur les postes visés.
