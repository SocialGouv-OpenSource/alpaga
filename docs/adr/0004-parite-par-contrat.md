# 0004. La parité entre le cloud et le poste tient par contrat

- **Date** : 2026-12-24, consignée le 2026-12-25
- **Statut** : accepté
- **Équipe** : synthèse
- **Équipes engagées** : synthèse, onglets
- **Tickets et PR** : #1018, #1323, #1325, #1326, #1327

## Contexte

Le cloud, ici, est le mode cloud d'iterion, où chaque exécution d'un workflow tourne dans une image OCI qui apporte ses outils. Alpaga ne s'en sert pas aujourd'hui, mais un workflow écrit et essayé là doit pouvoir tourner sur le poste d'un agent. Sur le poste, Alpaga lance iterion dans le bac de processus du système ([0003](0003-iterion-dans-le-bac-du-systeme.md)) : il n'y a pas d'image, seulement le système de l'hôte.

Fixer les versions des outils ne suffit pas : un workflow écrit pour un conteneur Linux trouve sur le poste un autre shell, d'autres chemins, parfois un autre système. Aujourd'hui, iterion lance sans bac, sur l'hôte, un `sandbox: auto` qui ne trouve pas de moteur de conteneurs, et seul l'événement `sandbox_skipped` le signale.

## Décision

La parité tient par contrat, pas par l'environnement :

- un workflow sans outils, comme la Synthèse, tourne à l'identique partout, dans le bac de processus sur le poste : même binaire épinglé, même workflow, même modèle ;
- un workflow avec outils exige son image. Sur le poste, pour l'instant, il est refusé, sous Windows, sous macOS ou sous Linux, jamais lancé sur l'hôte en mode dégradé. Le cas d'un poste qui a un moteur de conteneurs est proposé à part (#1327).

Le refus arrive à l'appelant par une phrase fixe du moteur, jamais par la sortie d'iterion, comme le veut déjà `docs/modele-de-menaces.md` pour tout texte rendu à la page.

## Conséquences

- Sur le poste d'un agent, une intégration ne peut compter que sur un workflow sans outils.
- Dans Alpaga, un workflow avec outils est refusé avant son lancement, et un `sandbox: auto` ne tourne jamais sur l'hôte (#1326).
- Faire tourner un workflow avec outils sur le poste demandera d'accepter la proposition #1327, et un moteur de conteneurs que, sur les PC des ministères, seul le service informatique peut installer.

## Options écartées

- **Lancer le workflow sur l'hôte en mode dégradé**, ce que fait `sandbox: auto` aujourd'hui : le même workflow donnerait un autre résultat selon le poste, sans que l'appelant le sache.
- **Lancer iterion hors du bac dès maintenant quand le poste a un moteur de conteneurs** : cela rouvre la limite E5 pour des workflows qu'Alpaga n'aura pas écrits, sans prototype ni besoin aujourd'hui. Proposé à part (#1327).
- **devbox pour la parité** : il passe par WSL2 sous Windows et installe Nix en mode multi-utilisateur sous macOS, deux installations qui demandent un administrateur ; il fige des outils, pas un système ni des droits.
- **La même image partout, dans une machine virtuelle** : elle exige un administrateur sur les postes visés.
