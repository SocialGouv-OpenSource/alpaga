# Rapports d'erreur : le serveur Sentry

Cette page dit où arrivent les rapports d'erreur d'Alpaga, qui les lit, et quoi faire d'une alerte.

**Aujourd'hui, aucune version d'Alpaga n'envoie de rapport.** L'envoi se construit dans #1690. Il reste éteint pour les agents tant que le responsable du projet n'a pas décidé de l'allumer.

## Où regarder

Le serveur est celui de la Fabrique des ministères sociaux : <https://sentry.fabrique.social.gouv.fr>.

| Projet | Apps |
| --- | --- |
| `alpaga-bureau` | Mac, Windows, Linux |
| `alpaga-telephone` | iPhone, Android |
| `alpaga-terminal` | `alpaga-tui` |
| `alpaga-essai` | les versions d'essai de toutes les apps, et les rapports fabriqués |

Les versions publiées ont un projet par famille d'app, pas par système ni par équipe : les apps d'une famille ont le même code, et une même erreur y ferait sinon plusieurs entrées. Le système se choisit avec le filtre `os.name`.

Un rapport ne dit pas s'il vient d'une version d'essai : c'est l'adresse d'envoi, choisie à la construction, qui le range dans `alpaga-essai`. Les filtres d'environnement de Sentry ne servent donc pas. Les rapports de type « Essai… » dans les trois autres projets datent de l'installation.

## Qui a accès

L'équipe `alpaga` de Sentry, et les propriétaires de l'organisation, qui voient tous les projets. Un responsable du projet ajoute quelqu'un à l'équipe ; une demande d'accès d'un compte inconnu se refuse.

L'adresse d'envoi d'un projet (son DSN) ne s'écrit ni dans le dépôt, ni dans un ticket, ni dans une PR.

## Donner l'adresse à une version

L'adresse entre dans l'app au moment de la construire. Sans elle, l'app est exactement la même qu'avant : rien n'est relevé, et aucun réglage ne se montre. `outils/adresse-rapports.sh` la pose et refuse une adresse mal écrite ou un autre serveur, sans jamais l'afficher. Après la compilation, il vérifie qu'elle est bien dans l'app.

Quatre secrets, dans l'environnement GitHub « versions », que seuls les tags `v*` atteignent. Une PR ou un build à la demande n'a jamais d'adresse.

| Secret | Adresse du projet | Versions |
| --- | --- | --- |
| `RAPPORTS_ADRESSE_ESSAI` | `alpaga-essai` | « Alpaga Essai » |
| `RAPPORTS_ADRESSE_BUREAU` | `alpaga-bureau` | Mac, Windows, Linux |
| `RAPPORTS_ADRESSE_TELEPHONE` | `alpaga-telephone` | Android, et l'iPhone quand la CI le construit |
| `RAPPORTS_ADRESSE_TERMINAL` | `alpaga-terminal` | `alpaga-tui` |

**Les créer est la décision du responsable du projet, et de lui seul**, une fois remplies les conditions de [rapports-d-erreur.md](rapports-d-erreur.md), « Avant d'allumer ». Chacun se crée à part, et pas avant que le code qui s'en sert soit dans `main` :

- bureau et téléphone : après l'écran où l'agent voit ce qui part et peut couper (#1695). Avant lui, l'agent n'aurait aucun réglage à l'écran ;
- terminal : après #1697. Avant lui, `alpaga-tui` ne se sert pas de l'adresse : elle manquerait dans l'app, et la vérification arrêterait la version ;
- essai : il ne change rien pour les agents, c'est par lui que l'on commence.

L'adresse se copie dans Sentry, « Client Keys (DSN) », puis se colle quand la commande la demande :

```bash
gh secret set RAPPORTS_ADRESSE_ESSAI --env versions -R SocialGouv-OpenSource/alpaga
```

`RAPPORTS_ADRESSE_TELEPHONE` allume Android, mais aussi l'iPhone dès que la CI le construit. Ne pas le créer avant la déclaration de confidentialité de l'iPhone, décrite plus bas (« Avant d'allumer l'envoi sur iPhone »).

Pour éteindre : supprimer le secret. Les versions déjà installées gardent leur adresse ; pour elles, désactiver la clé dans Sentry.

Une adresse d'envoi n'est pas secrète au sens strict : qui a l'app peut l'y lire, et elle ne permet que d'envoyer. Un secret plutôt qu'une variable, pour que GitHub la masque dans les journaux.

**L'iPhone construit depuis un Mac** n'a pas d'adresse : ce Mac ne lit pas les secrets de GitHub. Il faudrait que le responsable la pose lui-même dans le dossier de construction, avec le même script, avant de construire.

## Ce qu'un rapport contient

Une liste fermée : le type de l'erreur, sa place dans notre code, la version d'Alpaga, le système et sa version, l'architecture, l'heure.

Tout le reste est une anomalie, même s'il paraît anodin : un message d'erreur libre, un nom de fichier ou un dossier du poste, une adresse web, un identifiant. Voir « Une donnée personnelle est arrivée ».

## Au téléphone

Le moteur est le même que sur ordinateur : une panique écrit son rapport dans le dossier de données de l'app, et il part au lancement suivant. Une app endormie que le système ferme n'est pas un plantage : rien n'est relevé.

| Ce qui s'arrête | iPhone | Android |
| --- | --- | --- |
| Le moteur (panique) | relevé | relevé |
| La page | iOS ne dit pas pourquoi : la page se recharge, rien n'est relevé | relevée si elle a planté (`webviewCrash`), pas si la mémoire manquait |
| Le code natif (Swift, Kotlin) | non relevé | non relevé |

**Pour le code natif, aucune bibliothèque n'est ajoutée.** Le système en dit déjà une partie :

- **iPhone** : Apple donne à l'équipe les plantages des testeurs de TestFlight, et de ceux qui acceptent de les partager avec les développeurs. `MetricKit`, fourni par iOS, les rendrait aussi à l'app au lancement suivant.
- **Android** : à partir d'Android 11, `ApplicationExitInfo` dit à l'app pourquoi elle s'est arrêtée la fois d'avant : plantage, app figée ou manque de mémoire. L'APK ne vient pas du Play Store : sa console ne montre rien.

Il manquerait donc, sur les deux, de lire cette raison au lancement et d'en faire un code, sans la pile. Notre code natif est court : à faire si des agents voient l'app se fermer sans qu'aucun rapport n'arrive.

**Avant d'allumer l'envoi sur iPhone** : l'app n'a pas encore de déclaration de confidentialité (`PrivacyInfo.xcprivacy`). Il en faudra une, qui déclare des données de plantage, non liées à la personne et sans suivi, et la même réponse dans App Store Connect.

## Réglages du serveur

Le tri se fait dans le moteur, avant l'envoi. Le serveur n'est qu'un second filet. Les quatre projets ont les mêmes réglages :

- l'adresse IP n'est pas gardée. Vérifié le 30/12/2026 sur chacun, avec un rapport qui demandait au serveur de la noter ;
- les adresses e-mail, les identifiants Matrix et le nom d'utilisateur contenu dans un chemin sont retirés des textes, des étiquettes et des chemins de fichiers ;
- la personne (`user`) et le nom du poste (`server_name`) sont vidés.

**Le champ `transaction` n'est pas nettoyé** par ce serveur, malgré la règle : le moteur ne doit jamais le remplir. Vérifié le 30/12/2026 avec un rapport fabriqué, aux identifiants fictifs.

Un réglage modifié met quelques minutes à s'appliquer. L'essayer d'abord dans `alpaga-essai`, avec un rapport fabriqué, puis le reporter sur les autres projets.

La durée de conservation ne se règle pas par projet : elle vaut pour tout le serveur. Les 30 jours voulus sont à demander à l'équipe qui le tient, avant l'allumage pour les agents.

## Alertes

Une alerte par projet, « Erreur nouvelle, revenue ou en hausse ». Elle écrit à l'équipe `alpaga` quand :

- une erreur apparaît pour la première fois ;
- une erreur marquée comme résolue revient ;
- une même erreur dépasse 50 rapports en un jour. Ce seuil est à revoir après la première version qui envoie des rapports.

La durée est d'un jour, pas d'une heure : un rapport porte l'heure de l'erreur, mais ne part qu'au lancement suivant de l'app. Sur une heure, une hausse arrivée en retard ne déclenche rien. Au-delà d'un jour, après un week-end par exemple, c'est le passage quotidien qui la voit.

Pour une même erreur, un message toutes les trois heures au plus. Les trois cas ont été éprouvés le 30/12/2026 dans `alpaga-essai`.

**Une erreur, c'est un type, un fichier et une ligne.** Le moteur le demande au serveur (`fingerprint`) : deux plantages d'un même fichier à deux lignes différentes font deux erreurs, et le second déclenche l'alerte « nouvelle ». En retour, un plantage déjà connu dont la ligne a bougé d'une version à l'autre arrive comme une erreur nouvelle : avant de créer un ticket, chercher le même type et le même fichier. De même pour une erreur de la page, dont le nom de fichier change à chaque construction.

**Une erreur de la page** (`page.render.…`, `page.error.…`, `page.rejection.…`) se distingue aussi par sa colonne, car le code livré tient sur quelques lignes. Un refus attendu (pas de réseau, droit manquant, micro refusé) n'en est pas une : il ne part pas.

## Retrouver une erreur de la page dans le code

Pour une erreur du moteur, le rapport nomme le fichier Rust et sa ligne. Pour une erreur de la page, il donne un fichier de l'app, réduit donc illisible. Ce script refait la page du même tag et traduit la place, en quelques secondes :

```bash
node outils/place-page.mjs v0.4.33 main-Dk3fA1b2.js 12 3456
```

Il répond, par exemple, `src/components/Navigation.tsx:1331:47`. La construction est reproductible : vérifié sur la 0.4.32, dont les dix fichiers de code portent le même nom que dans la version publiée. Rien n'est donc gardé ni envoyé au serveur à chaque version, ni cartes de la page, ni symboles du moteur : un rapport ne porte aucune adresse mémoire que des symboles traduiraient.

Pour « Alpaga Essai », le rapport porte le numéro de `Cargo.toml`, sans `-essai.N` : chercher l'essai dont la page contient ce nom de fichier.

## Quoi faire d'une alerte

1. **Lire les rapports**, pas seulement le dernier : le type, la place dans le code, les versions et les systèmes touchés, le nombre de rapports.
2. **Regarder le projet.** Dans `alpaga-essai`, rien à faire si l'essai est attendu.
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
