# 0008. La voix du PARC tourne sur le poste, derrière une fonction Cargo éteinte

- **Date** : 2026-12-24, consignée le 2026-12-26
- **Statut** : accepté
- **Équipe** : onglets
- **Équipes engagées** : onglets, chat
- **Tickets et PR** : #1264, #1273, #1275, #1284, #1285, #1318

## Contexte

Le PARC peut servir sur un grand écran, dans une salle, où l'on n'a pas de clavier. Commander à la voix y serait utile. Mais ce micro entend aussi les conversations autour.

Reconnaître la parole demande un moteur de calcul en C++ et un modèle de plusieurs centaines de Mo. L'app est la même pour tous les agents, et la plupart n'ouvriront jamais Le PARC.

## Décision

**Le son ne quitte pas le poste.** Il va de la page au moteur d'Alpaga, qui le lit avec un modèle Whisper posé sur le poste. Ni le son ni le texte ne sont écrits, et le journal ne porte que des durées et des tailles.

**Tout est derrière la fonction Cargo `voix`, éteinte.** Sans elle, l'app n'a ni le bouton, ni le droit au micro pour cette page, ni la bibliothèque C++ (`ct2rs-sys`). Aucun build publié ne la porte. L'allumer dans un build livré est une autre décision, celle du responsable du projet.

**Le modèle se pose à la main.** L'app ne le télécharge pas. `voix.json`, dans le dossier de réglages du poste, porte l'empreinte SHA-256 de chacun de ses fichiers. Un fichier changé, en plus, en moins ou sans empreinte, et le modèle n'est pas chargé.

**La coque ouvre et coupe le micro, pas la page.** Si elle n'a pas la preuve que la coupure a pris, elle ferme la page.

## Conséquences

- Le code entre dans `main` sans alourdir l'app des agents, ni lui donner de dépendance en C++.
- Un code éteint peut se casser sans bruit. Sa partie en Rust passe donc dans les essais ordinaires, avec un modèle factice, et `voix.yml` compile la vraie bibliothèque quand ce code change, puis une fois par semaine.
- Qui installe un poste pose le modèle et ses empreintes lui-même. Elles gardent d'une erreur ou d'un fichier abîmé, pas de quelqu'un qui peut écrire sur ce poste.
- L'équipe du chat a accepté `ct2rs-sys` dans ces termes : optionnelle, éteinte, version épinglée (#1284). Une montée de version se relit comme celle d'une dépendance native.
- Les licences de la bibliothèque et du modèle sont permissives, et leurs textes se livrent avec le modèle. Changer de moteur de calcul demande de refaire cette vérification.
- Sous Windows, la bibliothèque doit être compilée optimisée : sinon, une phrase attend plusieurs fois plus longtemps. Un build Windows avec `voix` doit le vérifier.
- **Avant de l'allumer**, il reste :
  - à prouver dans une vraie app, sur Mac, qu'un micro coupé ne se rouvre pas (#1285) ;
  - à prévenir les personnes présentes dans la salle, et à montrer sur l'écran quand le micro écoute. Le son ne quitte pas le poste, mais ce micro entend des gens qui n'ont rien demandé.

## Options écartées

- **Un service distant** : les conversations de la salle partiraient sur un serveur, et il faudrait une clé de plus.
- **La reconnaissance du navigateur** : elle peut envoyer le son à un tiers, sans passer par la politique de la page. La coque la coupe partout.
- **La reconnaissance de Windows** : d'après sa documentation, l'interface récente est réservée aux apps empaquetées, ce que notre installateur ne fait pas. L'ancienne n'a pas été essayée. Aucune ne vaut sur Mac.
- **Whisper dans la page, en WebAssembly** : estimé deux à quatre fois plus lent, avec le même modèle à fournir.
- **Un serveur Python livré avec l'app** : environ 200 Mo de plus, et un programme à surveiller.
- **Télécharger le modèle depuis l'app** : un téléchargement de plus à sécuriser, pour une fonction qu'un seul type de poste emploie.
