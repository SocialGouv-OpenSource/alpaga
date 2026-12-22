//! Essais de garantie de la synthèse (#1021) sur le vrai binaire d'iterion,
//! contre un faux service de modèles sur la boucle locale : ce que le service
//! reçoit, ce qui reste sur le disque, ce qu'un `.env` du poste peut changer.
//!
//! Tous sont `#[ignore]` et nommés `vrai_iterion_*` : ils téléchargent
//! iterion (environ 160 Mo). À lancer à la main, avec `-- --ignored
//! vrai_iterion`, après chaque épinglage, sur Mac ou Linux. Leur nom reste
//! hors du filtre que la CI applique aux essais contre Synapse (`reel_`).
//!
//! Ils ne lisent les sorties d'iterion et son dossier de travail que par les
//! aides de `iterion::workflow::tests` : hors essais, rien ne les garde.
//!
//! Une chaîne se cherche dans le dossier de travail octet par octet, avec un
//! témoin : le store d'iterion porte un `.gitignore` qui vaut `**`, et un
//! outil qui le respecte ne verrait rien.
