//! Version d'iterion épinglée. Fichier écrit par `outils/epingler-iterion.sh`, jamais à la
//! main : la signature de chaque binaire est vérifiée avant le calcul de son empreinte.

use super::Asset;

/// Version d'iterion que cette version d'Alpaga télécharge et lance.
pub(super) const VERSION: &str = "v7.60.0";

/// Les binaires de cette version, par système et par processeur.
pub(super) const ASSETS: &[Asset] = &[
    Asset {
        os: "linux",
        arch: "x86_64",
        name: "iterion-linux-amd64",
        size: 163750050,
        sha384: "c6e83457f9d566d91c6734ae613289658e906d72463bc7b61bec2ae413b54e66beceb754a7aa51a89e9bac5fa6d260d3",
    },
    Asset {
        os: "macos",
        arch: "aarch64",
        name: "iterion-darwin-arm64",
        size: 156011474,
        sha384: "3a001b2bc7c6108d1f39f3a5752c47c4408ed32832938c877f770787722e9289b4f48031b0c70178ecbe1490c8763d69",
    },
    Asset {
        os: "macos",
        arch: "x86_64",
        name: "iterion-darwin-amd64",
        size: 166902304,
        sha384: "97c2fac60f28a80aa03ea6a28f4a37e4f2c1454ee38abcbd82bf7cc5f677ac901a9ce007bdc90f022c6b6279320348df",
    },
    Asset {
        os: "windows",
        arch: "x86_64",
        name: "iterion-windows-amd64.exe",
        size: 165675520,
        sha384: "9bc657f44c8a441138ef758558493a685535a46cad604da253601ada4a01786569320c76c096e081f1388f977a08166a",
    },
];
