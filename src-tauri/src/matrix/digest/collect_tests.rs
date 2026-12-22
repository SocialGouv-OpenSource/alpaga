//! Collecte de la synthèse (#1021), sur le banc d'essai de `session_tests` :
//! faux serveur Matrix, `/messages` simulé par `mock_room_messages`, sans
//! réseau. Le simulacre répond pour tous les salons, et ses pages se donnent
//! du plus récent au plus ancien, chaînées par `match_from` et `mock_once`.
