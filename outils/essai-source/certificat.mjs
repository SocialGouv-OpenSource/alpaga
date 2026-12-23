// Parcours d'essai de la source (branche jetable) : une autorité et un certificat pour
// « localhost », faits sur place et valables sept jours. L'autorité ne signe que « localhost » :
// approuvée par erreur ailleurs, elle ne pourrait se faire passer pour aucun site.
//
// `openssl` est déjà là : LibreSSL sur Mac, celui de Git sous Windows.

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const GIT = "C:\\Program Files\\Git\\usr\\bin\\openssl.exe";
const OPENSSL = process.platform === "win32" && existsSync(GIT) ? GIT : "openssl";

export function certificat(dossier) {
  const ici = (nom) => join(dossier, nom);
  const openssl = (...args) => execFileSync(OPENSSL, args, { stdio: ["ignore", "ignore", "pipe"] });
  const demander = (nom, sujet) => {
    writeFileSync(ici(`${nom}.cnf`), `[req]\nprompt=no\ndistinguished_name=dn\n[dn]\nCN=${sujet}\n`);
    openssl("req", "-new", "-newkey", "rsa:2048", "-nodes", "-sha256", "-config", ici(`${nom}.cnf`), "-keyout", ici(`${nom}.key`), "-out", ici(`${nom}.csr`));
  };
  writeFileSync(
    ici("autorite.ext"),
    "basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\nsubjectKeyIdentifier=hash\n" +
      "nameConstraints=critical,permitted;DNS:localhost\n",
  );
  writeFileSync(
    ici("serveur.ext"),
    "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n" +
      "subjectAltName=DNS:localhost\nauthorityKeyIdentifier=keyid\n",
  );
  demander("autorite", "Autorite inventee du parcours");
  demander("serveur", "localhost");
  openssl("x509", "-req", "-in", ici("autorite.csr"), "-signkey", ici("autorite.key"), "-sha256", "-days", "7", "-set_serial", "1", "-extfile", ici("autorite.ext"), "-out", ici("autorite.pem"));
  openssl("x509", "-req", "-in", ici("serveur.csr"), "-CA", ici("autorite.pem"), "-CAkey", ici("autorite.key"), "-sha256", "-days", "7", "-set_serial", "2", "-extfile", ici("serveur.ext"), "-out", ici("serveur.pem"));
  // L'autorité a fini de signer.
  rmSync(ici("autorite.key"));
  const chaine = readFileSync(ici("serveur.pem"), "utf8") + readFileSync(ici("autorite.pem"), "utf8");
  return { autorite: ici("autorite.pem"), cle: readFileSync(ici("serveur.key"), "utf8"), chaine };
}
