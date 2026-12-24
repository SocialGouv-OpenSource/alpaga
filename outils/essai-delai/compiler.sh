#!/usr/bin/env bash
# Compile le banc sous Windows, avec CTranslate2 et ruy optimisés.
#
# Sans générateur nommé, la crate `cmake` remplace les options « Release » de CMake par les
# siennes, où il n'y a ni /O2 ni NDEBUG : la bibliothèque sort non optimisée. Un générateur nommé
# évite ce remplacement. C'est celui que la crate aurait pris, et -MT reste dans les options
# communes. (`_CL_=/O2` ne va pas : le projet dont CMake se sert pour reconnaître le compilateur
# porte /RTC1, et cl.exe refuse les deux ensemble.)
set -euo pipefail
ici=$(cd "$(dirname "$0")" && pwd)
vswhere='/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe'
version=$("$vswhere" -latest -property installationVersion | tr -d '\r')
case $version in
  18.*) generateur="Visual Studio 18 2026" ;;
  17.*) generateur="Visual Studio 17 2022" ;;
  *) echo "ÉCHEC : Visual Studio « $version », sans générateur connu ici" >&2; exit 1 ;;
esac
echo "Générateur : $generateur ($version)"
export CMAKE_GENERATOR_x86_64_pc_windows_msvc=$generateur
cargo build --release --locked --bin essai-delai --manifest-path "$ici/Cargo.toml"
