#!/usr/bin/env bash
# Prépare les fichiers de mise à jour signés (#598). Appelé par les jobs windows, macos et linux
# de build.yml, avec TAURI_SIGNING_PRIVATE_KEY et TAURI_SIGNING_PRIVATE_KEY_PASSWORD dans
# l'environnement (vides hors d'un tag de version).
# Avec la clé, écrit maj-updater.json (bundle.createUpdaterArtifacts) et donne à Tauri
# `--config maj-updater.json` (sortie « args »). Sans elle, ne produit rien et n'échoue pas :
# Tauri refuse de construire avec createUpdaterArtifacts sans clé, donc l'option ne s'active
# que si la clé est là.
set -euo pipefail

# Tauri exige aussi la clé publique (plugins.updater.pubkey de src-tauri/tauri.conf.json, ajoutée
# avec le greffon, #10) : sans elle, il refuse de construire avec createUpdaterArtifacts.
pubkey=$(node -p "require('./src-tauri/tauri.conf.json').plugins?.updater?.pubkey ?? ''")

if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ] && [ -z "$pubkey" ]; then
  echo "args=" >> "${GITHUB_OUTPUT:?}"
  echo "::warning::Pas de plugins.updater.pubkey dans src-tauri/tauri.conf.json (le greffon de mise à jour, #10, n'est pas encore là) : pas de fichiers de mise à jour signés."
elif [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  printf '%s\n' '{"bundle":{"createUpdaterArtifacts":true}}' > maj-updater.json
  echo "args=--config maj-updater.json" >> "${GITHUB_OUTPUT:?}"
else
  echo "args=" >> "${GITHUB_OUTPUT:?}"
  # Vides, Tauri les lirait quand même.
  if [[ "${GITHUB_REF:-}" == refs/tags/v* ]]; then
    echo "::warning::Sans TAURI_SIGNING_PRIVATE_KEY (environnement « versions »), pas de fichiers de mise à jour signés : la version part sans latest.json, et les installations ne se mettent pas à jour seules."
  fi
fi
