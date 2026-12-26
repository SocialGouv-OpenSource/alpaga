# WebRTC dans la page d'un onglet (branche jetable, #1442) : lance l'app deux fois, sans le script
# puis avec lui, et montre tout ce qu'elle a lu. Seulement sur une machine jetable de GitHub : l'app
# y écrit dans ses propres dossiers.
#
# Usage : pwsh outils/essai-webrtc-windows.ps1 <alpaga.exe>
param([Parameter(Mandatory)] [string] $Programme)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
if ($env:GITHUB_ACTIONS -ne "true") { Write-Host "Seulement sur une machine de GitHub."; exit 1 }
$Programme = (Resolve-Path $Programme).Path
$script:echecs = 0
function Voir([string] $quoi, [bool] $bon) {
  if ($bon) { Write-Host "OK : $quoi" } else { Write-Host "::error::ÉCHEC : $quoi"; $script:echecs++ }
}

function Lancer([string] $mode) {
  Write-Host "=== $mode"
  $fichier = Join-Path $env:RUNNER_TEMP "webrtc-$mode.txt"
  $journal = Join-Path $env:RUNNER_TEMP "app-$mode.log"
  $env:ESSAI_WEBRTC = $mode
  $env:ESSAI_WEBRTC_SORTIE = $fichier
  $env:RUST_LOG = "info"
  $app = Start-Process $Programme -PassThru -RedirectStandardOutput $journal -RedirectStandardError "$journal.erreurs"
  # Lu ici, sinon le code rendu se perd avec le programme.
  $null = $app.Handle
  $fini = $app.WaitForExit(180000)
  if (-not $fini) { Stop-Process -Id $app.Id -Force }
  Start-Sleep -Seconds 4
  $lignes = @(if (Test-Path $fichier) { Get-Content $fichier -Encoding utf8 })
  $lignes | ForEach-Object { Write-Host $_ }
  Write-Host "--- journal de l'app"
  Get-Content $journal, "$journal.erreurs" -Encoding utf8 -ErrorAction SilentlyContinue |
    Where-Object { $_ -match "coque :|parc :|paniqu|panick" } | ForEach-Object { Write-Host $_ }
  Voir "$mode : l'app finit seule, avec le code 0" ($fini -and $app.ExitCode -eq 0)
  $vus = @($lignes | Where-Object { $_ -like "vu | *" })
  Voir "$mode : trente mesures ($($vus.Count))" ($vus.Count -eq 30)
  return , $lignes
}

$temoin = Lancer "temoin"
$avec = Lancer "avec"

Write-Host "=== Seuil"
$endroits = { param($lignes) @($lignes | Where-Object { $_ -like "vu | *" } | ForEach-Object { ($_ -split " \| ")[1..2] -join " | " }) -join "`n" }
Voir "les deux lancements ont lu les mêmes endroits" ((& $endroits $temoin) -ceq (& $endroits $avec))
Voir "la même version de WebView2 ($($avec[0]))" ($avec[0] -like "WebView2 *" -and $avec[0] -ceq $temoin[0])
$presents = @($avec | Where-Object { $_ -like "vu | * | présent" }).Count
Voir "avec le script : 0 nom présent ($presents)" ($avec.Count -gt 0 -and $presents -eq 0)
$muets = @($temoin | Where-Object { $_ -like "vu | *" } | Group-Object { ($_ -split " \| ")[1] } |
  Where-Object { -not ($_.Group -like "* | présent") } | ForEach-Object Name)
Voir "sans le script : au moins un nom présent partout ($($muets -join ' ; '))" ($temoin.Count -gt 0 -and $muets.Count -eq 0)

if ($script:echecs) { Write-Host "ÉCHECS : $($script:echecs)"; exit 1 }
Write-Host "Tout est bon."
