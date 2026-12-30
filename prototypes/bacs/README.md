# Prototypes des bacs Windows (#1310) et Mac (#1315)

Cette branche ne sera jamais fusionnée. Elle lance iterion dans le bac de processus du système, sans droits
d'administrateur, et mesure ce qu'il peut encore. Données fictives, faux service de modèles.

- `src/` : le programme `bac`. `lancer` crée un AppContainer et y lance un programme (Windows) ; `sonde` dit ce que ce
  programme peut encore ; `service` est le faux service de modèles.
- `iterion.sb` : le profil Seatbelt du Mac. Tout y est refusé, sauf ce qu'il nomme.
- `mesures.ps1`, `mesures-mac.sh` : les mesures, jouées par un compte standard. Chacune est faite hors du bac, puis dedans.
- `.github/workflows/essai-bacs.yml` : les machines.
