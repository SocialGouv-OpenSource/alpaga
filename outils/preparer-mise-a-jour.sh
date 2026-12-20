#!/usr/bin/env bash
# Prépare les fichiers de mise à jour signés (#598). Appelé par les jobs windows, macos et linux
# de build.yml, avec TAURI_SIGNING_PRIVATE_KEY et TAURI_SIGNING_PRIVATE_KEY_PASSWORD dans
# l'environnement (vides hors d'un tag de version).
# Avec la clé, écrit maj-updater.json (bundle.createUpdaterArtifacts) et donne à Tauri
# `--config maj-updater.json` (sortie « args »). Sans elle, ne produit rien et n'échoue pas :
# Tauri refuse de construire avec createUpdaterArtifacts sans clé, donc l'option ne s'active
# que si la clé est là.
set -euo pipefail

if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  printf '%s\n' '{"bundle":{"createUpdaterArtifacts":true}}' > maj-updater.json
  echo "args=--config maj-updater.json" >> "${GITHUB_OUTPUT:?}"
else
  echo "args=" >> "${GITHUB_OUTPUT:?}"
  # Vides, Tauri les lirait quand même.
  if [[ "${GITHUB_REF:-}" == refs/tags/v* ]]; then
    echo "::warning::Sans TAURI_SIGNING_PRIVATE_KEY (environnement « versions »), pas de fichiers de mise à jour signés : la version part sans latest.json, et les installations ne se mettent pas à jour seules."
  fi
fi
