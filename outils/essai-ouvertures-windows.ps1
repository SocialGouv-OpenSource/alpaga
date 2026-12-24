# Écran de secours (#1186) sur l'app installée (#1189), sous Windows : le pendant
# d'essai-ouvertures.sh, avec les mêmes quatre vérifications. L'app est lancée comme par un agent,
# sans variable d'essai ; le journal dit si le moteur est lancé, et la note ce que ce lancement a
# compté (`src-tauri/src/launches.rs`).
#
# La fermeture normale est celle de l'arrêt de Windows (WM_ENDSESSION) : la croix range la fenêtre
# sans quitter. L'écran de secours se reconnaît au titre de la fenêtre.
#
# Usage : outils/essai-ouvertures-windows.ps1 -Exe alpaga.exe -Sortie dossier
# Appelé par essai-demarrage-windows.ps1. Dans la CI seulement : il écrit dans les données de l'app.
param(
  [Parameter(Mandatory)] [string] $Exe,
  [Parameter(Mandatory)] [string] $Sortie
)
$ErrorActionPreference = "Stop"
if ($env:CI -ne "true") { Write-Host "essai-ouvertures-windows.ps1 ne tourne que dans la CI"; exit 2 }

$note = Join-Path $env:APPDATA "fr.gouv.social.alpaga\ouvertures.txt"
$lance = "moteur lancé"
$attend = "le moteur attend"
$secours = "ouvert normalement"
$script:app = $null
$script:journal = $null

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class ArretDeWindows {
  delegate bool Visite(IntPtr fenetre, IntPtr rien);
  [DllImport("user32.dll")] static extern bool EnumWindows(Visite visite, IntPtr rien);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr fenetre, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr fenetre, StringBuilder nom, int taille);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SendMessageTimeoutW(IntPtr fenetre, uint message, IntPtr w, IntPtr l, uint options, uint delai, out IntPtr resultat);
  // La fenêtre d'événements de l'app reçoit WM_ENDSESSION, comme à l'arrêt de Windows.
  public static bool Envoyer(int pid) {
    bool envoye = false;
    EnumWindows((fenetre, rien) => {
      uint sien; GetWindowThreadProcessId(fenetre, out sien);
      var nom = new StringBuilder(256); GetClassNameW(fenetre, nom, 256);
      if (sien == pid && nom.ToString() == "Tao Thread Event Target") {
        IntPtr resultat;
        SendMessageTimeoutW(fenetre, 0x0016, (IntPtr)1, IntPtr.Zero, 0, 15000, out resultat);
        envoye = true;
        return false;
      }
      return true;
    }, IntPtr.Zero);
    return envoye;
  }
}
"@

function Lire-Journal { if (Test-Path $script:journal) { Get-Content $script:journal -Raw -Encoding utf8 } else { "" } }
function Dit([string] $texte) { $contenu = Lire-Journal; $contenu -and $contenu.Contains($texte) }
# Les processus WebView2 de l'app : ils se reconnaissent à leur dossier de données.
function Lire-WebView2 {
  @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" |
    Where-Object { $_.CommandLine -like "*fr.gouv.social.alpaga*" })
}
function Capturer([string] $nom) {
  try {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $ecran = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $ecran.Width, $ecran.Height
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($ecran.Location, [System.Drawing.Point]::Empty, $ecran.Size)
    $image.Save((Join-Path $Sortie "$nom.png"))
  } catch { Write-Host "Capture impossible : $_" }
}
function Echec([string] $raison) {
  Write-Host "ÉCHEC (ouvertures) : $raison"
  Capturer "ouvertures-echec"
  Write-Host "note : [$(if (Test-Path $note) { Get-Content $note -Raw } else { 'absente' })]"
  Copy-Item $note (Join-Path $Sortie "ouvertures-note.txt") -ErrorAction SilentlyContinue
  if ($script:journal) { Write-Host "--- fin du journal de l'app"; Get-Content $script:journal -Tail 40 -Encoding utf8 -ErrorAction SilentlyContinue }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  exit 1
}

# L'app est ouverte, son journal dit ce que devient le moteur, et la page a donné son titre.
function Lancer([string] $nom) {
  $script:journal = Join-Path $Sortie "ouverture-$nom.log"
  $script:app = Start-Process -FilePath $Exe -PassThru -RedirectStandardOutput $script:journal `
    -RedirectStandardError (Join-Path $Sortie "ouverture-$nom-erreurs.log")
  for ($i = 0; $i -lt 120; $i++) {
    Start-Sleep -Milliseconds 500
    $script:app.Refresh()
    if ($script:app.HasExited) { Echec "$nom : l'app s'est arrêtée au lancement (code $($script:app.ExitCode))" }
    if (((Dit $lance) -or (Dit $attend)) -and $script:app.MainWindowTitle -like "* – Alpaga") {
      # La page est affichée, donc WebView2 tourne : sinon Attendre-Fin n'attendrait rien.
      if ((Lire-WebView2).Count -eq 0) { Echec "$nom : aucun processus WebView2 reconnu comme celui de l'app" }
      return
    }
  }
  Echec "$nom : ni moteur dans le journal, ni titre de la page en 60 s (titre : [$($script:app.MainWindowTitle)])"
}
function Verifier-Compte([int] $attendu) {
  $lu = if (Test-Path $note) { ((Get-Content $note -Raw).Trim() -split " ")[-1] } else { "absente" }
  if ($lu -ne "$attendu") { Echec "la note devait compter $attendu ouverture(s) mal finie(s), elle dit [$lu]" }
}
function Verifier-MoteurLance([string] $quoi) {
  if (-not (Dit $lance)) { Echec "$quoi : le moteur n'est pas lancé" }
  if (Dit $attend) { Echec "$quoi : le moteur devait être lancé tout de suite" }
}
function Attendre-Fin([string] $quoi) {
  if (-not $script:app.WaitForExit(20000)) { Echec "$quoi : l'app tourne encore après 20 s" }
  # WebView2 garde parfois des processus un instant.
  for ($i = 0; $i -lt 40; $i++) {
    if ((Lire-WebView2).Count -eq 0) { return }
    Start-Sleep -Milliseconds 500
  }
  Echec "$quoi : WebView2 tourne encore après 20 s"
}
function Quitter {
  if (-not [ArretDeWindows]::Envoyer($script:app.Id)) { Echec "la fenêtre d'événements de l'app est introuvable" }
  Attendre-Fin "fermeture normale"
}
function Arreter { Stop-Process -Id $script:app.Id -Force; Attendre-Fin "arrêt forcé" }

Write-Host "=== Ouvertures sur l'app installée : $Exe"
Remove-Item $note -ErrorAction SilentlyContinue

foreach ($i in 1..3) {
  Lancer "normale-$i"
  Verifier-MoteurLance "ouverture normale $i"
  Verifier-Compte 1
  Quitter
  Verifier-Compte 0
}
Write-Host "1. Trois ouvertures fermées normalement : le moteur est lancé à chaque fois."

foreach ($i in 1..2) {
  Lancer "arretee-$i"
  Verifier-MoteurLance "ouverture arrêtée $i"
  Arreter
  Verifier-Compte $i
}
# Lancer attend le titre de la page : l'écran est affiché.
Lancer "secours"
Capturer "ouvertures-secours"
if (-not (Dit $attend)) { Echec "après deux arrêts forcés, le moteur devait attendre" }
if (Dit $lance) { Echec "après deux arrêts forcés, le moteur est lancé quand même" }
if ($script:app.MainWindowTitle -notlike "*$secours*") { Echec "l'écran de secours ne s'affiche pas : titre [$($script:app.MainWindowTitle)]" }
Write-Host "2. Deux ouvertures arrêtées de force : la troisième montre l'écran de secours, moteur non lancé."

# Fermé sans avoir choisi : le lancement suivant attendrait encore. Un moteur lancé entre-temps
# aurait remis la note à zéro. Puis la note est effacée.
Quitter
Verifier-Compte 2
Remove-Item $note
Lancer "sans-note"
Verifier-MoteurLance "note effacée"
Quitter
Write-Host "3. La note effacée : le moteur est lancé."

[IO.File]::WriteAllBytes($note, [byte[]](0xFF, 0xFE, 0x00, 0x20, 0x61))
Lancer "note-illisible"
Verifier-MoteurLance "note illisible"
Quitter
Verifier-Compte 0
Write-Host "4. Une note illisible : le moteur est lancé."
Write-Host "OK (ouvertures)"
exit 0
