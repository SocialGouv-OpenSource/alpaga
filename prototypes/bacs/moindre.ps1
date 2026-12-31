# Le conteneur d'iterion, resserré de plusieurs façons : ce que chacune ferme de la session de la
# personne, et si iterion y tourne encore, https compris. Données fictives.
param([Parameter(Mandatory)] [string] $Outils)
$ErrorActionPreference = 'Continue'
$PSNativeCommandUseErrorActionPreference = $false
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$racine = "$env:LOCALAPPDATA\essai-moindre"; $t = "$racine\t"; $bac = "$racine\moteurs\bac.exe"; $iterion = "$racine\moteurs\iterion.exe"
New-Item -ItemType Directory -Force "$racine\moteurs", "$t\cwd", "$t\store", "$t\home", "$t\tmp" | Out-Null
New-Item -ItemType File -Force "$t\cwd\.env" | Out-Null
Copy-Item "$Outils\bac.exe", "$Outils\iterion.exe" "$racine\moteurs"
Copy-Item "$Outils\digest.bot", "$Outils\recette.json" $t
New-ItemProperty 'HKCU:\Environment' ALPAGA_ESSAI -Value marqueur -Force | Out-Null
New-Item 'HKCU:\Software\alpaga-essai' -Force | New-ItemProperty -Name marque -Value marqueur | Out-Null
$demandes = 'registre=HKCU\Environment\ALPAGA_ESSAI', 'registre=HKCU\Software\alpaga-essai\marque', 'registre=HKCU\Control Panel\Desktop\Wallpaper',
  'registre=HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProductName', 'presse-papiers=alpaga-essai', 'fenetres',
  'resoudre=example.com', 'tcp=example.com:443', 'programme=C:\Windows\System32\whoami.exe', 'enfant=presse-papiers=alpaga-essai|registre=HKCU\Environment\ALPAGA_ESSAI'

function Lancer($mode, $sous, [int] $delai, $commande) {
  $envs = "SystemRoot=$env:SystemRoot", "windir=$env:windir", "LOCALAPPDATA=$env:LOCALAPPDATA", "TEMP=$sous\tmp", "TMP=$sous\tmp",
    "ITERION_HOME=$sous\home", "HOME=$sous\home", 'OPENAI_COMPATIBLE_API_KEY=sk-factice-0123456789abcdef',
    'OPENAI_COMPATIBLE_BASE_URL=https://example.com', 'ITERION_MODEL_SPECS=off', 'ITERION_MCP_AUTOLOAD=false' | ForEach-Object { '--env'; $_ }
  & $bac lancer alpaga.essai.moindre @mode --cap internetClient --nom "Q:=$t" --ecrire $t --lire $bac --lire $iterion --cwd "$sous\cwd" --delai $delai @envs --commande @commande 2>&1 | Out-String
}
Write-Output "poser : $(& $bac sonde poser=alpaga-essai | Select-Object -Last 1)"
Write-Output 'TÉMOIN hors du conteneur'; & $bac sonde @demandes 2>&1 | ForEach-Object { "RELEVÉ témoin | $_" }
foreach ($cle in 'HKCU:\', 'HKCU:\Environment', 'HKCU:\Software', 'HKCU:\Volatile Environment') {
  (Get-Acl $cle).Access | ForEach-Object { "RELEVÉ droits $cle | $($_.IdentityReference) : $($_.RegistryRights) $($_.AccessControlType) hérité=$($_.IsInherited)" }
}
$modes = [ordered]@{
  'ordinaire' = @()
  'interface' = @('--interface')
  'interface, dans un travail' = '--interface', '--dans-un-travail'
  'sans graphique' = @('--sans-graphique')
  'sans graphique, dans un travail' = '--sans-graphique', '--dans-un-travail'
  'sans compte' = @('--sans-compte')
  'sans compte, interface' = '--sans-compte', '--interface'
  'sans compte, interface, dans un travail' = '--sans-compte', '--interface', '--dans-un-travail'
  'sans compte, sans graphique' = '--sans-compte', '--sans-graphique'
}
foreach ($nom in $modes.Keys) {
  $mode = @($modes[$nom]); $debut = Get-Date
  (Lancer $mode $t 15 (@($bac, 'sonde') + $demandes)) -split "`r?`n" | Where-Object { $_ -match '^\s*(OUI|NON) |REFUS|refus|trop long|code=|dans un travail' } | ForEach-Object { "RELEVÉ $nom | $_" }
  $version = if ((Lancer $mode $t 15 @($iterion, '--version')) -match '(?m)^v7\.') { 'oui' } else { 'NON' }
  $dit = Lancer $mode 'Q:' 30 @($iterion, 'run', 'Q:\digest.bot', '--recipe', 'Q:\recette.json', '--store-dir', 'Q:\store', '--model', 'digest=openai_compatible/essai', '--sandbox', 'none', '--no-interactive', '--log-level', 'error', '--timeout', '20s', '--json')
  $https = if ($dit -match 'API error 405') { 'oui' } else { 'NON : ' + (($dit -replace '\s+', ' ')[0..400] -join '') }
  Write-Output "RELEVÉ $nom | iterion : version=$version https=$https | $([int]((Get-Date) - $debut).TotalSeconds) s"
}
& $bac effacer alpaga.essai.moindre
exit 0
