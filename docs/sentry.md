# Rapports d'erreur : le serveur Sentry

Cette page dit où arrivent les rapports d'erreur d'Alpaga, qui les lit, et quoi faire d'une alerte.

**Aujourd'hui, aucune version d'Alpaga n'envoie de rapport.** L'envoi se construit dans #1690. Il reste éteint pour les agents tant que l'avis sur les données personnelles n'est pas rendu et que le responsable du projet n'a pas décidé de l'allumer.

## Où regarder

Le serveur est celui de la Fabrique des ministères sociaux : <https://sentry.fabrique.social.gouv.fr>.

| Projet | Apps |
| --- | --- |
| `alpaga-bureau` | Mac, Windows, Linux |
| `alpaga-telephone` | iPhone, Android |
| `alpaga-terminal` | `alpaga-tui` |

Un projet par famille d'app, pas par système ni par équipe : les apps d'une famille ont le même code, et une même erreur y ferait sinon plusieurs entrées. Le système se choisit avec le filtre `os.name`.

Chaque rapport porte un environnement :

- `essai` : les rapports fabriqués et les versions de travail ;
- `production` : les versions publiées. Il apparaîtra au premier rapport.

## Qui a accès

L'équipe `alpaga` de Sentry, et les propriétaires de l'organisation, qui voient tous les projets. Un responsable du projet ajoute quelqu'un à l'équipe ; une demande d'accès d'un compte inconnu se refuse.

L'adresse d'envoi d'un projet (son DSN) ne s'écrit ni dans le dépôt, ni dans un ticket, ni dans une PR.

## Ce qu'un rapport contient

Une liste fermée : le type de l'erreur, sa place dans notre code, la version d'Alpaga, le système et sa version, l'architecture, l'heure.

Tout le reste est une anomalie, même s'il paraît anodin : un message d'erreur libre, un nom de fichier ou un dossier du poste, une adresse web, un identifiant. Voir « Une donnée personnelle est arrivée ».

## Réglages du serveur

Le tri se fait dans le moteur, avant l'envoi. Le serveur n'est qu'un second filet. Les trois projets ont les mêmes réglages :

- l'adresse IP n'est pas gardée ;
- les adresses e-mail, les identifiants Matrix et le nom d'utilisateur contenu dans un chemin sont retirés des textes, des étiquettes et des chemins de fichiers ;
- la personne (`user`) et le nom du poste (`server_name`) sont vidés.

**Le champ `transaction` n'est pas nettoyé** par ce serveur, malgré la règle : le moteur ne doit jamais le remplir. Vérifié le 30/12/2026 avec un rapport fabriqué, aux identifiants fictifs.

Un réglage modifié met quelques minutes à s'appliquer. Le vérifier avec un nouveau rapport dans `essai`.

La durée de conservation ne se règle pas par projet : elle vaut pour tout le serveur. Les 30 jours voulus sont à demander à l'équipe qui le tient, avant l'allumage pour les agents.

## Alertes

Une alerte par projet, « Erreur nouvelle, revenue ou en hausse ». Elle écrit à l'équipe `alpaga` quand :

- une erreur apparaît pour la première fois ;
- une erreur marquée comme résolue revient ;
- une même erreur dépasse 50 rapports en une heure. Ce seuil est à revoir après la première version qui envoie des rapports.

Pour une même erreur, un message toutes les trois heures au plus.

## Quoi faire d'une alerte

1. **Lire le rapport** : le type, la place dans le code, les versions et les systèmes touchés, le nombre de rapports.
2. **Regarder l'environnement.** Dans `essai`, c'est en général un essai : rien à faire s'il est attendu.
3. **Chercher un ticket existant**, ouvert ou fermé, sur le même type d'erreur et la même place dans le code.
4. **Sinon, créer le ticket**, un par défaut. Il est public : y écrire avec ses mots le type, la place dans le code, les versions, les systèmes et le nombre de rapports. Ne rien coller d'un rapport.
5. **Prévenir tout de suite** l'équipe principale si l'app plante au lancement ou si beaucoup de postes sont touchés.
6. **Une fois le correctif fusionné**, marquer l'erreur comme résolue dans la prochaine version. Si elle revient, Sentry prévient de nouveau.

Un défaut de sécurité ne va pas dans un ticket public : `SECURITY.md` dit comment le signaler.

## Une donnée personnelle est arrivée

1. **Couper la réception** du projet : dans ses réglages, « Client Keys (DSN) », désactiver la clé. Les apps continuent de marcher ; leurs rapports sont refusés.
2. **Prévenir en privé** un responsable du dépôt. Dire quel projet et quel champ, sans recopier la donnée.
3. **Effacer** les rapports en cause : c'est le responsable du projet qui le décide.
4. **Corriger le filtre du moteur**, avec un essai qui échoue sans la correction.
5. **Rouvrir la réception avec une nouvelle clé**, donnée à la seule version corrigée. L'ancienne clé reste coupée : les versions fautives déjà installées continuent de s'en servir.

## Le passage quotidien

Une fois par jour, et le jour de chaque version publiée :

- les erreurs nouvelles, et celles qui reviennent après un correctif ;
- le nombre de rapports, comparé à la veille et à la version précédente ;
- le contenu de quelques rapports, champ par champ : rien hors de la liste fermée.
