# Version d'essai des onglets (branche jetable) : l'installer sans fenêtre, la lancer, la laisser
# faire son parcours seule, la désinstaller, et vérifier qu'elle n'a rien touché d'autre sur la
# machine. S'inspire de outils/essai-demarrage-windows.ps1.
#
# Usage : pwsh outils/essai-onglets-windows.ps1 <installateur.exe> <dossier-de-sortie>
param(
  [Parameter(Mandatory)] [string] $Installateur,
  [Parameter(Mandatory)] [string] $Sortie
)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
New-Item -ItemType Directory -Force -Path $Sortie | Out-Null
$Sortie = (Resolve-Path $Sortie).Path
$Installateur = (Resolve-Path $Installateur).Path
$nom = "Essai Onglets PARC"
$id = "fr.gouv.social.alpaga.essai-onglets"
$script:echecs = 0
function Voir([string] $quoi, [bool] $bon) {
  if ($bon) { Write-Host "OK : $quoi" } else { Write-Host "::error::ÉCHEC : $quoi"; $script:echecs++ }
}

$classes = "HKCU:\Software\Classes"
$demarrage = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$menu = [Environment]::GetFolderPath("Programs")
$local = Join-Path $env:LOCALAPPDATA $id
$roaming = Join-Path $env:APPDATA $id
$recus = Join-Path $env:USERPROFILE "Downloads\sonde-onglets.txt"
function Trouver {
  Get-ChildItem "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction SilentlyContinue |
    ForEach-Object { Get-ItemProperty $_.PSPath } | Where-Object { $_.DisplayName -eq $nom } | Select-Object -First 1
}
function Raccourcis { @(Get-ChildItem $menu -Recurse -Filter *.lnk | ForEach-Object FullName | Sort-Object) }
function Lien { Test-Path "$classes\fr.gouv.social.alpaga" }
function Lancements { "$((Get-Item $demarrage -ErrorAction SilentlyContinue).Property | Sort-Object)" }
function Photo([string] $quoi) {
  try {
    $ecran = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $ecran.Width, $ecran.Height
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($ecran.Location, [System.Drawing.Point]::Empty, $ecran.Size)
    $image.Save((Join-Path $Sortie "$quoi.png"))
  } catch { Write-Host "Capture impossible ($quoi) : $_" }
}
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

Write-Host "=== Avant"
Voir "la version d'essai n'est pas déjà là" (-not (Trouver) -and -not (Test-Path $local) -and -not (Test-Path $roaming))
Voir "le lien d'Alpaga n'est pas déclaré" (-not (Lien))
$raccourcisAvant = Raccourcis
$lancementsAvant = Lancements

# L'Alpaga de la personne : un autre programme du même nom, lancé d'un autre dossier.
$faux = Join-Path ([IO.Path]::GetTempPath()) "alpaga-installe"
New-Item -ItemType Directory -Force -Path $faux | Out-Null
Copy-Item "$env:SystemRoot\System32\PING.EXE" (Join-Path $faux "alpaga.exe")
$alpaga = Start-Process (Join-Path $faux "alpaga.exe") -ArgumentList "-t", "127.0.0.1" -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 1
Voir "un faux alpaga.exe tourne" (-not $alpaga.HasExited)

# Un programme témoin, ouvert par un schéma inventé : la page essaie de le lancer.
$temoin = Join-Path $Sortie "temoin.txt"
$ouvrir = New-Item -Path "$classes\essai-onglets-temoin\shell\open\command" -Force
Set-ItemProperty "$classes\essai-onglets-temoin" -Name "URL Protocol" -Value ""
Set-ItemProperty $ouvrir.PSPath -Name "(default)" -Value "cmd.exe /c echo ouvert> `"$temoin`""
Start-Process "essai-onglets-temoin:controle"
for ($i = 0; $i -lt 20 -and -not (Test-Path $temoin); $i++) { Start-Sleep -Milliseconds 500 }
Voir "le programme témoin s'ouvre par son schéma" (Test-Path $temoin)
Remove-Item $temoin -ErrorAction SilentlyContinue

Write-Host "=== Installation"
$installation = Start-Process $Installateur -ArgumentList "/S" -PassThru -Wait
Voir "l'installateur rend 0" ($installation.ExitCode -eq 0)
$cle = Trouver
if (-not $cle) { Write-Host "::error::rien d'installé"; exit 1 }
$dossier = $cle.InstallLocation.Trim('"')
$exe = Join-Path $dossier "essai-onglets-parc.exe"
Write-Host "Installé : $($cle.DisplayVersion) dans $dossier"
Voir "l'exécutable a son nom à lui" ((Test-Path $exe) -and -not (Test-Path (Join-Path $dossier "alpaga.exe")))
$ajoutes = @(Raccourcis | Where-Object { $_ -notin $raccourcisAvant })
Write-Host "Raccourcis ajoutés : $($ajoutes -join ', ')"
Voir "un raccourci au menu Démarrer, à son nom" ($ajoutes.Count -eq 1 -and (Split-Path $ajoutes[0] -Leaf) -eq "$nom.lnk")
Voir "l'installateur ne déclare pas le lien d'Alpaga" (-not (Lien))
Voir "le faux alpaga.exe survit à l'installation" (-not $alpaga.HasExited)

Write-Host "=== Premier lancement, comme une personne"
$app = Start-Process $exe -PassThru
Start-Sleep -Seconds 15
$app.Refresh()
Voir "l'app vit et montre sa fenêtre" (-not $app.HasExited -and $app.MainWindowHandle -ne 0)
Write-Host "Titre : « $($app.MainWindowTitle) »"
Voir "la fenêtre porte son nom à elle" ($app.MainWindowTitle -like "*$nom*" -and $app.MainWindowTitle -notlike "*Alpaga*")
Photo "00-premier-lancement"
if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
Start-Sleep -Seconds 4

Write-Host "=== Parcours automatique"
$journal = Join-Path $local "logs\alpaga.log"
$env:ESSAI_ONGLETS_AUTO = "1"
$app = Start-Process $exe -PassThru -RedirectStandardOutput (Join-Path $Sortie "sortie.log") -RedirectStandardError (Join-Path $Sortie "erreurs.log")
Remove-Item Env:ESSAI_ONGLETS_AUTO
$prises = 0
$fin = (Get-Date).AddMinutes(8)
while (-not $app.HasExited -and (Get-Date) -lt $fin) {
  Start-Sleep -Milliseconds 400
  if (-not (Test-Path $journal)) { continue }
  # Le journal reste ouvert par l'app : une lecture partagée.
  $flux = [IO.File]::Open($journal, "Open", "Read", "ReadWrite, Delete")
  $lecteur = New-Object IO.StreamReader($flux, [Text.Encoding]::UTF8)
  $voulues = @([regex]::Matches($lecteur.ReadToEnd(), "auto \| capture \| (\S+)") | ForEach-Object { $_.Groups[1].Value })
  $lecteur.Dispose()
  while ($prises -lt $voulues.Count) {
    $prises++
    Photo ("{0:00}-{1}" -f $prises, $voulues[$prises - 1])
  }
}
if (-not $app.HasExited) { Photo "blocage"; Stop-Process -Id $app.Id -Force; Voir "le parcours finit en 8 min" $false }
else {
  $app.WaitForExit()
  Voir "le parcours rend 0 (rendu : $($app.ExitCode))" ($app.ExitCode -eq 0)
}
Start-Sleep -Seconds 4

Write-Host "=== Ce que dit le journal"
$texte = if (Test-Path $journal) { [IO.File]::ReadAllText($journal, [Text.Encoding]::UTF8) } else { "" }
[IO.File]::WriteAllText((Join-Path $Sortie "journal.log"), $texte)
$lignes = $texte -split "`n"
$lignes | Where-Object { $_ -match "auto \||sonde de l|interface \||panique|canal de l|WebView2" } | ForEach-Object { Write-Host $_.TrimEnd() }
Voir "aucun interdit obtenu par la page" (-not ($lignes | Where-Object { $_ -cmatch "sonde de l.*(ACCEPT|PRÉSENT|PARTIE|SANS RÉPONSE)" }))
# La politique de la page laisse passer le micro : c'est donc notre filtre qui a répondu.
Voir "le micro, déclaré mais écoute éteinte, est refusé par notre filtre" ([bool] ($lignes | Where-Object { $_ -match "coque : micro refusé à l'onglet" }))
Voir "le micro n'est jamais accordé" (-not ($lignes | Where-Object { $_ -match "coque : micro accordé" }))
Voir "la sonde a écrit son bilan" ([bool] ($lignes | Where-Object { $_ -match "bilan : \d+ essais, \d+ refusés ou absents, 0 à voir" }))
Voir "le parcours a écrit son bilan" ([bool] ($lignes | Where-Object { $_ -match "auto \| bilan \| \d+ vérifications, 0 en échec" }))
Voir "aucune panique" ($texte -notmatch "panique")

Write-Host "=== Ce que l'app a laissé"
Voir "aucun programme ouvert par la page" (-not (Test-Path $temoin))
Voir "aucun fichier téléchargé par la page" (-not (Test-Path $recus))
Voir "le lien d'Alpaga n'est toujours pas déclaré" (-not (Lien))
Voir "rien de plus à l'ouverture de session" ((Lancements) -eq $lancementsAvant)
Voir "l'onglet a son dossier à lui" (Test-Path (Join-Path $local "onglets\parc"))
Voir "aucune entrée du trousseau" (-not ((cmdkey /list | Out-String) -match "fr\.gouv\.social\.alpaga"))
Get-ChildItem $local, $roaming -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "  $($_.FullName)" }

Write-Host "=== Désinstallation"
Start-Process (Join-Path $dossier "uninstall.exe") -ArgumentList "/S" -Wait
# Le désinstalleur se recopie ailleurs et rend la main tout de suite.
for ($i = 0; $i -lt 60 -and ((Trouver) -or (Test-Path $exe) -or (Test-Path $local) -or (Test-Path $roaming)); $i++) { Start-Sleep -Seconds 1 }
Voir "l'app et sa clé sont parties" (-not (Trouver) -and -not (Test-Path $exe))
Voir "ses données sont parties" (-not (Test-Path $local) -and -not (Test-Path $roaming))
Voir "le menu Démarrer est comme avant" ("$(Raccourcis)" -eq "$raccourcisAvant")
Voir "le faux alpaga.exe survit à la désinstallation" (-not $alpaga.HasExited)
Voir "le lien d'Alpaga n'est pas déclaré" (-not (Lien))

if (-not $alpaga.HasExited) { Stop-Process -Id $alpaga.Id -Force }
Remove-Item "$classes\essai-onglets-temoin" -Recurse -ErrorAction SilentlyContinue
if ($script:echecs) { Write-Host "ÉCHECS : $($script:echecs)"; exit 1 }
Write-Host "Tout est bon."
