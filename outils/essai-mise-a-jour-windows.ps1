# Essai de la mise à jour Windows, avant la publication (#909) : la version candidate installée
# par-dessus la version précédente, qui tourne. Les défauts de mise à jour sont arrivés là, et
# l'essai d'une installation neuve (essai-demarrage-windows.ps1) ne les voit pas : « Failed to
# kill Alpaga », et l'agent restait sans Alpaga (#713).
#
# Le setup candidat est lancé comme par le greffon de mise à jour (`updater_parameters`,
# tauri-plugin-updater ; `/ALPAGAPID=`, updates.rs). Deux cas :
# - « se ferme » : l'app se termine elle-même (`ExitProcess`) juste après le lancement du setup,
#   comme le greffon. Sur le PC de la recette, Windows mettait 1,8 s à la fermer (WebView2), et
#   l'installateur, qui ne peut pas arrêter un processus déjà en train de finir, renonçait :
#   c'est la course de #713. Un runner la ferme plus vite que l'installateur ne regarde :
#   l'essai la tient donc 2 s dans cet état, en s'y attachant comme un débogueur ;
# - « reste ouverte » : elle ne s'arrête pas ; le crochet de l'installateur (nsis/hooks.nsh)
#   attend 15 s, puis l'arrête.
# Dans les deux, Alpaga doit revenir seul, dans la nouvelle version, sans fenêtre d'erreur, et
# les données de l'agent doivent être restées.
#
# L'effacement de la saisie automatique de WebView2 (#1129, autofill.rs) est vérifié en même
# temps, sur un vrai WebView2. Il n'a lieu qu'une fois, et la version précédente a pu le faire :
# sa marque « fait » est retirée juste avant la mise à jour. La candidate doit donc toujours le
# refaire, comme chez un agent venu d'une version sans effacement.
#
# Ce que l'essai ne joue pas : la recherche de mise à jour, le téléchargement et la signature.
# L'adresse de latest.json est en dur dans l'app.
#
# Usage : pwsh outils/essai-mise-a-jour-windows.ps1 -Precedent setup-N-1.exe -Candidat setup-N.exe -Sortie dossier
param(
  [Parameter(Mandatory)] [string] $Precedent,
  [Parameter(Mandatory)] [string] $Candidat,
  [Parameter(Mandatory)] [string] $Sortie
)
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $Sortie | Out-Null
$Sortie = (Resolve-Path $Sortie).Path
$Precedent = (Resolve-Path $Precedent).Path
$Candidat = (Resolve-Path $Candidat).Path
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
# La fin de l'app vue de l'intérieur : `std::process::exit` appelle `ExitProcess`. On l'appelle
# dans le processus d'Alpaga, depuis un fil créé pour cela (kernel32 est à la même adresse dans
# tous les processus d'une session). Un processus débogué ne disparaît qu'une fois sa fin
# acquittée par son débogueur : d'ici là, il est encore listé, et ne peut plus être arrêté.
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class Fermeture {
  [DllImport("kernel32", SetLastError = true)] static extern IntPtr OpenProcess(uint acces, bool herite, int pid);
  [DllImport("kernel32", CharSet = CharSet.Ansi)] static extern IntPtr GetProcAddress(IntPtr module, string nom);
  [DllImport("kernel32", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandle(string nom);
  [DllImport("kernel32", SetLastError = true)] static extern IntPtr CreateRemoteThread(IntPtr p, IntPtr a, UIntPtr pile, IntPtr depart, IntPtr param, uint options, IntPtr fil);
  [DllImport("kernel32", SetLastError = true)] static extern bool DebugActiveProcess(int pid);
  [DllImport("kernel32", SetLastError = true)] static extern bool DebugSetProcessKillOnExit(bool arreter);
  [DllImport("kernel32", SetLastError = true)] static extern bool WaitForDebugEvent(byte[] evenement, uint ms);
  [DllImport("kernel32", SetLastError = true)] static extern bool ContinueDebugEvent(int pid, int fil, uint suite);
  [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
  const uint CONTINUER = 0x00010002, NON_TRAITEE = 0x80010001;
  public static volatile string Etat = "";
  // Rend la main quand l'app est en train de finir ; elle disparaît « tenue » ms plus tard.
  public static string Lancer(int pid, int tenue) {
    var enCours = new ManualResetEventSlim();
    Etat = "";
    var fil = new Thread(() => {
      try {
        if (!DebugActiveProcess(pid)) { Etat = "attache refusée : " + Marshal.GetLastWin32Error(); return; }
        DebugSetProcessKillOnExit(false);
        IntPtr app = OpenProcess(0x043A, false, pid);
        IntPtr sortir = GetProcAddress(GetModuleHandle("kernel32.dll"), "ExitProcess");
        if (CreateRemoteThread(app, IntPtr.Zero, UIntPtr.Zero, sortir, IntPtr.Zero, 0, IntPtr.Zero) == IntPtr.Zero) {
          Etat = "demande refusée : " + Marshal.GetLastWin32Error(); return;
        }
        var e = new byte[176];
        while (WaitForDebugEvent(e, 30000)) {
          int genre = BitConverter.ToInt32(e, 0), filApp = BitConverter.ToInt32(e, 8);
          uint suite = CONTINUER;
          // Une exception de l'app reste à l'app ; seul le point d'arrêt de l'attache est pour nous.
          if (genre == 1 && BitConverter.ToUInt32(e, 16) != 0x80000003) suite = NON_TRAITEE;
          if (genre == 3 || genre == 6) CloseHandle((IntPtr)BitConverter.ToInt64(e, 16));
          if (genre == 5) {
            Etat = "fin";
            enCours.Set();
            Thread.Sleep(tenue);
            ContinueDebugEvent(pid, filApp, suite);
            return;
          }
          ContinueDebugEvent(pid, filApp, suite);
        }
        Etat = "l'app n'a pas fini en 30 s";
      } finally { enCours.Set(); }
    });
    fil.IsBackground = true;
    fil.Start();
    enCours.Wait();
    return Etat;
  }
}
"@

$donnees = @($env:APPDATA, $env:LOCALAPPDATA) | ForEach-Object { Join-Path $_ "fr.gouv.social.alpaga" }

function Capturer([string] $nom) {
  try {
    $ecran = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $ecran.Width, $ecran.Height
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($ecran.Location, [System.Drawing.Point]::Empty, $ecran.Size)
    $image.Save((Join-Path $Sortie "$nom.png"))
  } catch { Write-Host "Capture impossible : $_" }
}

# Ce qu'on verrait devant le poste : les fenêtres ouvertes, les processus d'Alpaga, l'écran.
function Echec([string] $raison) {
  Write-Host "ÉCHEC ($script:cas) : $raison"
  Capturer "echec"
  Write-Host "--- fenêtres ouvertes"
  Get-Process | Where-Object { $_.MainWindowTitle } | ForEach-Object { Write-Host "$($_.ProcessName) ($($_.Id)) : $($_.MainWindowTitle)" }
  Write-Host "--- processus d'Alpaga"
  Get-Process alpaga -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "$($_.Id) : $($_.Path)" }
  $cle = Trouver-Alpaga
  Write-Host "--- version installée : $(if ($cle) { $cle.DisplayVersion } else { 'aucune' })"
  $journaux = Join-Path $env:LOCALAPPDATA "fr.gouv.social.alpaga\logs"
  if (Test-Path $journaux) { Copy-Item $journaux (Join-Path $Sortie "journaux-app") -Recurse -Force }
  exit 1
}

# La clé de désinstallation qu'écrit l'installateur de Tauri, pour l'utilisateur courant.
function Trouver-Alpaga {
  Get-ChildItem "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction SilentlyContinue |
    ForEach-Object { Get-ItemProperty $_.PSPath } |
    Where-Object { $_.DisplayName -eq "Alpaga" } | Select-Object -First 1
}

# Attend une fenêtre de ce processus, puis dix secondes de vie.
function Attendre-Fenetre($app, [string] $quoi) {
  for ($i = 0; $i -lt 60; $i++) {
    $app.Refresh()
    if ($app.HasExited) { Echec "$quoi s'est arrêté au lancement" }
    if ($app.MainWindowHandle -ne 0) { break }
    Start-Sleep -Seconds 1
  }
  if ($app.MainWindowHandle -eq 0) { Echec "$quoi : aucune fenêtre en 60 s" }
  Start-Sleep -Seconds 10
  $app.Refresh()
  if ($app.HasExited) { Echec "$quoi s'est arrêté après l'ouverture de sa fenêtre" }
  Write-Host "$quoi : fenêtre « $($app.MainWindowTitle) » (pid $($app.Id)), toujours là après 10 s."
}

# La marque « fait » de l'effacement (`MARK`, autofill.rs, dont un essai vérifie que ce nom est ici).
$marque = "saisie-automatique-effacee"
$fichierMarque = Join-Path $env:LOCALAPPDATA "fr.gouv.social.alpaga\$marque"

# Les lignes du journal sur l'effacement, écrites depuis $debut. Leur heure (UTC, en tête de
# ligne) écarte celles de la version précédente, même si le journal a changé de fichier.
function Lignes-Effacement([datetime] $debut) {
  $journaux = Join-Path $env:LOCALAPPDATA "fr.gouv.social.alpaga\logs"
  "alpaga.1.log", "alpaga.log" | ForEach-Object { Join-Path $journaux $_ } | Where-Object { Test-Path $_ } |
    ForEach-Object { Get-Content $_ -Encoding utf8 } | Where-Object {
      $_ -match "^\s*(\d{4}-\d\d-\d\dT\S+Z)\s.*saisie automatique de WebView2" -and
      [datetimeoffset]::Parse($Matches[1], [cultureinfo]::InvariantCulture).UtcDateTime -ge $debut.ToUniversalTime()
    }
}

# L'issue de l'effacement, d'après la marque et les lignes du journal : « fait », une erreur, ou
# « rien ». La marque l'emporte : elle n'est posée qu'après un effacement réussi.
function Juger-Effacement([bool] $posee, [string[]] $lignes) {
  if ($posee -or ($lignes -match "saisie automatique de WebView2 : effacée")) { return "fait" }
  $erreur = $lignes -match "saisie automatique de WebView2 non effacée" | Select-Object -Last 1
  if ($erreur) { return $erreur.Trim() }
  return "rien"
}

# La candidate a-t-elle effacé les mots que WebView2 avait gardés (#1129), depuis $debut ? Une
# version d'avant l'effacement, reconnue à son binaire, n'a rien à montrer : l'essai d'une PR joue
# des versions publiées.
function Verifier-Effacement([string] $exe, [datetime] $debut) {
  $binaire = [System.Text.Encoding]::Latin1.GetString([System.IO.File]::ReadAllBytes($exe))
  if (-not $binaire.Contains($marque)) {
    Write-Host "::warning::Effacement de la saisie automatique non vérifié : cette version ne le contient pas (#1129)."
    return
  }
  # WebView2 efface de son côté : on lui laisse 30 s. Une erreur n'est jugée qu'à la fin.
  $issue = "rien"
  for ($i = 0; $i -lt 30 -and $issue -ne "fait"; $i++) {
    if ($i) { Start-Sleep -Seconds 1 }
    $lignes = @(Lignes-Effacement $debut)
    $issue = Juger-Effacement (Test-Path $fichierMarque) $lignes
  }
  if ($issue -eq "rien") { Echec "saisie automatique de WebView2 : ni marque ni ligne au journal, la nouvelle version ne l'a pas effacée (#1129)" }
  if ($issue -ne "fait") { Echec "saisie automatique de WebView2 : $issue" }
  Write-Host "Saisie automatique de WebView2 effacée par la nouvelle version ($($lignes.Count) ligne(s) au journal)."
  $lignes | ForEach-Object { Write-Host "  $_" }
}

function Arreter-Alpaga {
  Get-Process alpaga -ErrorAction SilentlyContinue | Stop-Process -Force
  # WebView2 garde parfois des processus quelques secondes.
  Start-Sleep -Seconds 3
}

function Desinstaller([string] $exe) {
  $desinstalleur = Join-Path (Split-Path $exe) "uninstall.exe"
  if (-not (Test-Path $desinstalleur)) { Echec "uninstall.exe absent : $desinstalleur" }
  # Le désinstalleur NSIS se recopie ailleurs et rend la main tout de suite : on attend la clé.
  Start-Process -FilePath $desinstalleur -ArgumentList "/S" -Wait
  for ($i = 0; $i -lt 60 -and ((Trouver-Alpaga) -or (Test-Path $exe)); $i++) { Start-Sleep -Seconds 1 }
  if ((Trouver-Alpaga) -or (Test-Path $exe)) { Echec "Alpaga est resté après la désinstallation" }
}

function Essayer([string] $nom, [bool] $seFerme) {
  $script:cas = $nom
  Write-Host "=== $nom"
  $installation = Start-Process -FilePath $Precedent -ArgumentList "/S" -PassThru -Wait
  if ($installation.ExitCode -ne 0) { Echec "l'installateur précédent a rendu $($installation.ExitCode)" }
  $avant = Trouver-Alpaga
  if (-not $avant) { Echec "version précédente non installée" }
  $exe = Join-Path $avant.InstallLocation.Trim('"') "alpaga.exe"
  Write-Host "Version précédente installée : $($avant.DisplayVersion) ($exe)"
  if ($avant.DisplayVersion -eq $attendue) { Echec "les deux installateurs sont à la même version ($attendue) : l'essai ne prouverait rien" }

  $app = Start-Process -FilePath $exe -PassThru
  Attendre-Fenetre $app "La version précédente"
  # Les données de l'agent : un témoin dans chaque dossier que l'app a créé.
  $temoins = @($donnees | Where-Object { Test-Path $_ } | ForEach-Object { Join-Path $_ "temoin-mise-a-jour.txt" })
  if (-not $temoins) { Echec "l'app n'a créé aucun dossier de données : rien à vérifier après la mise à jour" }
  $temoins | ForEach-Object { Set-Content -Path $_ -Value "avant la mise à jour" }

  # Les arguments du greffon, dans son ordre : passif, mise à jour, relance, puis ceux d'updates.rs.
  $arguments = "/P /UPDATE /R /ARGS /ALPAGAPID=$($app.Id)"
  Write-Host "Setup candidat ($attendue) : $arguments"
  # L'effacement de la saisie automatique est à refaire par la candidate.
  if (Test-Path $fichierMarque) {
    Remove-Item $fichierMarque -Force
    Write-Host "Marque de la version précédente retirée : l'effacement est à refaire."
  }
  $debut = Get-Date
  $maj = Start-Process -FilePath $Candidat -ArgumentList $arguments -PassThru
  if ($seFerme) {
    $fin = [Fermeture]::Lancer($app.Id, 2000)
    if ($fin -ne "fin") { Echec "l'app n'a pas pu se terminer comme par le greffon ($fin)" }
    $app.WaitForExit()
    Write-Host "L'ancienne version a disparu $([int]((Get-Date) - $debut).TotalMilliseconds) ms après le lancement du setup."
  }
  if (-not $maj.WaitForExit(120000)) { Echec "l'installateur n'a pas fini en 120 s : une fenêtre d'erreur l'attend sans doute" }
  $duree = [int]((Get-Date) - $debut).TotalSeconds
  if ($maj.ExitCode -ne 0) { Echec "l'installateur candidat a rendu $($maj.ExitCode) après $duree s" }
  Write-Host "Installateur terminé en $duree s."
  $app.Refresh()
  if (-not $app.HasExited) { Echec "l'ancienne version tourne encore (pid $($app.Id))" }

  $apres = Trouver-Alpaga
  if (-not $apres) { Echec "Alpaga n'est plus installé" }
  if ($apres.DisplayVersion -ne $attendue) { Echec "version installée : $($apres.DisplayVersion), attendue : $attendue" }
  $binaire = (Get-Item $exe).VersionInfo.ProductVersion
  if ($binaire -ne $attendue) { Echec "alpaga.exe est en $binaire, attendu : $attendue" }

  # « /R » : l'installateur relance Alpaga, l'agent n'a rien à faire.
  $nouvelle = $null
  for ($i = 0; $i -lt 60 -and -not $nouvelle; $i++) {
    $nouvelle = Get-Process alpaga -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe -and $_.Id -ne $app.Id } | Select-Object -First 1
    if (-not $nouvelle) { Start-Sleep -Seconds 1 }
  }
  if (-not $nouvelle) { Echec "Alpaga n'est pas revenu en 60 s : l'agent reste sans Alpaga" }
  Attendre-Fenetre $nouvelle "La nouvelle version"
  Capturer ($nom -replace " ", "-")
  foreach ($temoin in $temoins) { if (-not (Test-Path $temoin)) { Echec "donnée de l'agent perdue : $temoin" } }
  Write-Host "Données gardées : $($temoins.Count) dossier(s)."
  Verifier-Effacement $exe $debut

  Arreter-Alpaga
  Desinstaller $exe
  $donnees | Where-Object { Test-Path $_ } | ForEach-Object { Remove-Item $_ -Recurse -Force }
  Write-Host "OK ($nom)"
}

$script:cas = "préparation"
$attendue = (Get-Item $Candidat).VersionInfo.ProductVersion
if (-not $attendue) { Echec "le setup candidat ne dit pas sa version" }
$attendue = $attendue.Trim()
if (Trouver-Alpaga) { Echec "Alpaga est déjà installé : l'essai ne prouverait rien" }
# L'essai efface à la fin les données qu'il a créées : jamais celles de quelqu'un, gardées après
# une désinstallation.
foreach ($dossier in $donnees) { if (Test-Path $dossier) { Echec "Alpaga a déjà des données sur ce poste ($dossier) : l'essai les effacerait" } }
Essayer "l'app se ferme" $true
Essayer "l'app reste ouverte" $false
Write-Host "OK"
