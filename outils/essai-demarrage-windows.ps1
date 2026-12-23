# Essai de l'installateur Windows, avant la publication (#817) : installation silencieuse du
# setup NSIS (utilisateur courant, sans UAC), lancement d'Alpaga, qui doit vivre et ouvrir une
# fenêtre, puis désinstallation silencieuse. Les versions partaient aux agents sans essai sous
# Windows (0.4.11, 0.4.12).
#
# Usage : pwsh outils/essai-demarrage-windows.ps1 Alpaga_x.y.z_x64-setup.exe dossier-de-sortie
param(
  [Parameter(Mandatory)] [string] $Installateur,
  [Parameter(Mandatory)] [string] $Sortie
)
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $Sortie | Out-Null
$Sortie = (Resolve-Path $Sortie).Path
$Installateur = (Resolve-Path $Installateur).Path
function Echec([string] $raison) { Write-Host "ÉCHEC : $raison"; exit 1 }

# La clé de désinstallation qu'écrit l'installateur de Tauri, pour l'utilisateur courant.
function Trouver-Alpaga {
  Get-ChildItem "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction SilentlyContinue |
    ForEach-Object { Get-ItemProperty $_.PSPath } |
    Where-Object { $_.DisplayName -eq "Alpaga" } | Select-Object -First 1
}
if (Trouver-Alpaga) { Echec "Alpaga est déjà installé : l'essai ne prouverait rien" }

Write-Host "=== Installation silencieuse : $Installateur"
$installation = Start-Process -FilePath $Installateur -ArgumentList "/S" -PassThru -Wait
if ($installation.ExitCode -ne 0) { Echec "l'installateur a rendu $($installation.ExitCode)" }
$cle = Trouver-Alpaga
if (-not $cle) { Echec "aucune clé de désinstallation après l'installation" }
$dossier = $cle.InstallLocation.Trim('"')
$exe = Join-Path $dossier "alpaga.exe"
Write-Host "Installé : $($cle.DisplayVersion) dans $dossier"
if (-not (Test-Path $exe)) { Echec "alpaga.exe absent : $exe" }

Write-Host "=== Lancement"
$env:RUST_LOG = "info"
$app = Start-Process -FilePath $exe -PassThru `
  -RedirectStandardOutput (Join-Path $Sortie "app.log") -RedirectStandardError (Join-Path $Sortie "app-erreurs.log")
$fenetre = $false
for ($i = 0; $i -lt 60; $i++) {
  Start-Sleep -Seconds 1
  $app.Refresh()
  if ($app.HasExited) { Echec "Alpaga s'est arrêté au lancement (code $($app.ExitCode))" }
  if ($app.MainWindowHandle -ne 0) { $fenetre = $true; break }
}
if (-not $fenetre) { Stop-Process -Id $app.Id -Force; Echec "aucune fenêtre en 60 s" }
Write-Host "Fenêtre ouverte : « $($app.MainWindowTitle) » (pid $($app.Id))."

# L'interface (WebView2) a le temps de se charger, puis l'app doit vivre encore.
Start-Sleep -Seconds 10
$app.Refresh()
if ($app.HasExited) { Echec "Alpaga s'est arrêté après l'ouverture de sa fenêtre (code $($app.ExitCode))" }
Write-Host "Alpaga vit toujours après 10 s."
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
try {
  $ecran = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = New-Object System.Drawing.Bitmap $ecran.Width, $ecran.Height
  [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($ecran.Location, [System.Drawing.Point]::Empty, $ecran.Size)
  $image.Save((Join-Path $Sortie "fenetre.png"))
} catch { Write-Host "Capture impossible : $_" }
# Fermeture comme un clic sur la croix, puis de force.
$app.CloseMainWindow() | Out-Null
if (-not $app.WaitForExit(10000)) { Stop-Process -Id $app.Id -Force }
# WebView2 garde parfois des processus quelques secondes.
Start-Sleep -Seconds 3

# Le mode d'essai de l'app (#836) : lancée avec ALPAGA_ESSAI_DEMARRAGE, elle ouvre la démo, attend
# que canaux et messages soient affichés, écrit une ligne JSON et sort (0 si prête, 1 sinon, 2 si
# le fichier ne s'écrit pas). Exigé dès que l'exe connaît la variable.
if (Select-String -Path $exe -Pattern "ALPAGA_ESSAI_DEMARRAGE" -SimpleMatch -Quiet) {
  Write-Host "=== Mode d'essai"
  $resultat = Join-Path $Sortie "essai.json"
  $env:ALPAGA_ESSAI_DEMARRAGE = $resultat
  # Le stockage de la WebView dans un dossier jetable, pas dans celui de l'app.
  $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path ([IO.Path]::GetTempPath()) "alpaga-essai-webview"
  $essai = Start-Process -FilePath $exe -PassThru `
    -RedirectStandardOutput (Join-Path $Sortie "essai.log") -RedirectStandardError (Join-Path $Sortie "essai-erreurs.log")
  Remove-Item Env:ALPAGA_ESSAI_DEMARRAGE, Env:WEBVIEW2_USER_DATA_FOLDER
  # 60 s dans l'app, plus une marge.
  if (-not $essai.WaitForExit(90000)) { Stop-Process -Id $essai.Id -Force; Echec "le mode d'essai n'a pas fini en 90 s" }
  $ligne = if (Test-Path $resultat) { Get-Content $resultat -Raw } else { "" }
  Write-Host "Mode d'essai : code $($essai.ExitCode), $(if ($ligne) { $ligne.Trim() } else { 'aucun fichier' })"
  if ($essai.ExitCode -ne 0 -or -not $ligne) { Echec "la démo ne s'est pas affichée" }
  $json = $ligne | ConvertFrom-Json
  if (-not $json.pret -or $json.version -ne $cle.DisplayVersion -or $json.canaux -le 0 -or $json.messages -le 0) {
    Echec "résultat inattendu (version attendue : $($cle.DisplayVersion))"
  }
  Start-Sleep -Seconds 3
} else {
  Write-Host "Cet exe n'a pas le mode d'essai (#836) : fenêtre seulement."
}

# L'écran de secours (#1186), sur l'app installée.
if ($env:CI -eq "true") {
  & (Join-Path $PSScriptRoot "essai-ouvertures-windows.ps1") -Exe $exe -Sortie $Sortie
  if ($LASTEXITCODE -ne 0) { Echec "les ouvertures de l'app (voir plus haut)" }
} else {
  Write-Host "Écran de secours : sauté hors de la CI, l'essai écrit dans les données de l'app."
}

Write-Host "=== Désinstallation silencieuse"
$desinstalleur = Join-Path $dossier "uninstall.exe"
if (-not (Test-Path $desinstalleur)) { Echec "uninstall.exe absent : $desinstalleur" }
# Le désinstalleur NSIS se recopie ailleurs et rend la main tout de suite : on attend la clé.
Start-Process -FilePath $desinstalleur -ArgumentList "/S" -Wait
for ($i = 0; $i -lt 60 -and ((Trouver-Alpaga) -or (Test-Path $exe)); $i++) { Start-Sleep -Seconds 1 }
if (Trouver-Alpaga) { Echec "la clé de désinstallation est restée" }
if (Test-Path $exe) { Echec "alpaga.exe est resté : $exe" }
Write-Host "Désinstallé."
Write-Host "OK"
