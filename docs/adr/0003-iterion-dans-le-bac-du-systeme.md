# 0003. iterion tourne dans le bac de processus du système

- **Date** : 2026-12-23, consignée le 2026-12-25
- **Statut** : proposé
- **Équipe** : synthèse
- **Équipes engagées** : synthèse, onglets
- **Tickets et PR** : #1018, #1310, #1315, #1316, #1323, #1325

## Contexte

Alpaga lance iterion, le moteur de ses workflows d'IA, pour la Synthèse (#1021). Rien ne le confine : c'est la limite E5 de `docs/modele-de-menaces.md`. Le mode sandbox d'iterion, retenu d'abord, met un nœud dans un conteneur Docker ou Podman, mais le lanceur, qui lit les messages, reste sur le poste.

L'app doit tourner sur les PC Windows sécurisés des ministères, sans droits d'administrateur. Sur ces postes, aucun bac à machine virtuelle ne tourne : Docker et Podman passent par WSL2 ou Hyper-V, Microsandbox exige Windows Hypervisor Platform, Windows Sandbox aussi. Tous demandent un administrateur. Seuls les bacs de processus du système s'en passent.

## Décision

Alpaga lance iterion dans le bac de processus du système : AppContainer sous Windows, Seatbelt (`sandbox-exec`) sous macOS, Landlock sous Linux. Tout le processus iterion y est, lanceur compris. Si le bac ne peut pas être posé, Alpaga refuse de lancer iterion et le dit.

Une exception : un workflow avec outils, sur un poste qui a un moteur de conteneurs, tourne dans son conteneur, et iterion est alors lancé hors du bac de processus ([0004](0004-parite-par-contrat.md)).

## Conséquences

- Aucun droit d'administrateur, ni démon, ni image à télécharger : Docker et Podman ne sont plus exigés.
- Trois implémentations, une par système, à tenir dans Alpaga.
- L'isolation est plus faible qu'une machine virtuelle, car le noyau est partagé. Le réseau se règle par capacité sous Windows et par port sous macOS et Linux, pas par adresse.
- Dans l'exception du conteneur, le lanceur d'iterion n'est pas confiné : la limite E5 reste vraie pour lui.
- Apple déclare `sandbox-exec` déprécié : un essai dans la CI macOS doit rougir le jour où il disparaît (#1315).
- La décision tient sous réserve des prototypes #1310, #1315 et #1316. Si l'un la renverse, un nouvel ADR la remplace.

## Options écartées

- **Un bac Microsandbox dans iterion** : il exige Windows Hypervisor Platform, donc un administrateur ; le projet est en bêta et demande cgo.
- **Un bac de processus dans iterion** : tout mode actif d'iterion suppose une image OCI, un `sh` et un invité Linux ; il faudrait changer le contrat du moteur.
- **Docker ou Podman seuls** : la Synthèse ne tournerait pas sur les postes sans droits d'administrateur.
