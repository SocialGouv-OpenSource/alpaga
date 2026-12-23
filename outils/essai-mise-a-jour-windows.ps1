# Essai de la mise à jour Windows, avant la publication (#909) : la version candidate installée
# par-dessus la version précédente, qui tourne. Les défauts de mise à jour sont arrivés là, et
# l'essai d'une installation neuve (essai-demarrage-windows.ps1) ne les voit pas : « Failed to
# kill Alpaga », et l'agent restait sans Alpaga (#713).
#
# Le setup candidat est lancé comme par le greffon de mise à jour (`updater_parameters`,
# tauri-plugin-updater ; `/ALPAGAPID=`, updates.rs). Deux cas :
# - « se ferme » : l'app se termine elle-même (`ExitProcess`) juste après le lancement du setup,
#   comme le greffon. Windows met alors jusqu'à 2 s à la fermer (WebView2), et l'installateur
#   qui veut l'arrêter pendant ce temps échoue : c'est la course de #713. L'arrêter de
#   l'extérieur ne la joue pas, l'installateur sait le faire ;
# - « reste ouverte » : elle ne s'arrête pas ; le crochet de l'installateur (nsis/hooks.nsh)
#   attend 15 s, puis l'arrête.
# Dans les deux, Alpaga doit revenir seul, dans la nouvelle version, sans fenêtre d'erreur, et
# les données de l'agent doivent être restées.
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
# La fin de l'app vue de l'intérieur : `std::process::exit` appelle `ExitProcess`. On la lance
# dans le processus d'Alpaga, depuis un fil créé pour cela ; kernel32 est à la même adresse
# dans tous les processus d'une même session.
Add-Type -Namespace Essai -Name Processus -MemberDefinition @"
[DllImport("kernel32", SetLastError = true)] public static extern IntPtr OpenProcess(uint acces, bool herite, int pid);
[DllImport("kernel32", CharSet = CharSet.Ansi)] public static extern IntPtr GetProcAddress(IntPtr module, string nom);
[DllImport("kernel32", CharSet = CharSet.Unicode)] public static extern IntPtr GetModuleHandle(string nom);
[DllImport("kernel32", SetLastError = true)] public static extern IntPtr CreateRemoteThread(IntPtr processus, IntPtr attributs, UIntPtr pile, IntPtr depart, IntPtr parametre, uint options, IntPtr fil);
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

# L'app se termine elle-même, code 0 : elle le demande, et rend la main avant d'être fermée.
function Terminer-DeLInterieur([int] $numero) {
  # PROCESS_CREATE_THREAD, VM_OPERATION, VM_READ, VM_WRITE et QUERY_INFORMATION.
  $processus = [Essai.Processus]::OpenProcess(0x043A, $false, $numero)
  $sortir = [Essai.Processus]::GetProcAddress([Essai.Processus]::GetModuleHandle("kernel32.dll"), "ExitProcess")
  if ($processus -eq [IntPtr]::Zero -or $sortir -eq [IntPtr]::Zero) { Echec "impossible de demander à l'app de se terminer" }
  $fil = [Essai.Processus]::CreateRemoteThread($processus, [IntPtr]::Zero, [UIntPtr]::Zero, $sortir, [IntPtr]::Zero, 0, [IntPtr]::Zero)
  if ($fil -eq [IntPtr]::Zero) { Echec "l'app n'a pas reçu la demande de se terminer" }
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
  $debut = Get-Date
  $maj = Start-Process -FilePath $Candidat -ArgumentList $arguments -PassThru
  if ($seFerme) {
    Terminer-DeLInterieur $app.Id
    if ($app.WaitForExit(14000)) { Write-Host "L'ancienne version s'est fermée en $([int]((Get-Date) - $debut).TotalMilliseconds) ms." }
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
Essayer "l'app se ferme" $true
Essayer "l'app reste ouverte" $false
Write-Host "OK"
