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
# Un petit disque en FAT32, comme une clé USB.
$disque = "$env:RUNNER_TEMP\fat.vhd"
Set-Content "$env:RUNNER_TEMP\fat.txt" "create vdisk file=`"$disque`" maximum=64`nselect vdisk file=`"$disque`"`nattach vdisk`ncreate partition primary`nformat fs=fat32 quick`nassign letter=F"
diskpart /s "$env:RUNNER_TEMP\fat.txt" | Select-Object -Last 3
Set-Content 'F:\temoin.txt' 'à la personne'
$s = 'C:\Windows\System32'
$demandes = 'registre=HKCU\Environment\ALPAGA_ESSAI', 'lire=F:\temoin.txt', 'lister=F:\', 'ecrire=F:\neuf.txt',
  "commande=$s\schtasks.exe~/query~/tn~\Microsoft\Windows\Time Synchronization\SynchronizeTime",
  "commande=$s\schtasks.exe~/create~/f~/tn~alpaga-essai~/sc~once~/st~23:59~/tr~whoami",
  "commande=$s\sc.exe~query~eventlog", "commande=$s\net.exe~use", "commande=$s\tasklist.exe",
  "commande=$s\WindowsPowerShell\v1.0\powershell.exe~-NoProfile~-Command~(Invoke-CimMethod Win32_Process Create @{CommandLine='whoami'}).ReturnValue; exit [int](-not `$?)",
  "commande=$s\WindowsPowerShell\v1.0\powershell.exe~-NoProfile~-Command~`$e='Stop'; `$ErrorActionPreference=`$e; (New-Object -ComObject Schedule.Service).Connect(); 'joint'",
  "commande=$s\WindowsPowerShell\v1.0\powershell.exe~-NoProfile~-Command~`$ErrorActionPreference='Stop'; (New-Object -ComObject Shell.Application).Windows().Count; 'joint'",
  "commande=$s\cmd.exe~/c~exit 0"

function Lancer($mode, $sous, [int] $delai, $commande) {
  $envs = "SystemRoot=$env:SystemRoot", "windir=$env:windir", "LOCALAPPDATA=$env:LOCALAPPDATA", "TEMP=$sous\tmp", "TMP=$sous\tmp",
    "ITERION_HOME=$sous\home", "HOME=$sous\home", 'OPENAI_COMPATIBLE_API_KEY=sk-factice-0123456789abcdef',
    'OPENAI_COMPATIBLE_BASE_URL=https://example.com', 'ITERION_MODEL_SPECS=off', 'ITERION_MCP_AUTOLOAD=false' | ForEach-Object { '--env'; $_ }
  & $bac lancer alpaga.essai.moindre @mode --cap internetClient --nom "Q:=$t" --ecrire $t --lire $bac --lire $iterion --cwd "$sous\cwd" --delai $delai @envs --commande @commande 2>&1 | Out-String
}
Write-Output 'TÉMOIN hors du conteneur'; & $bac sonde @demandes 2>&1 | ForEach-Object { "RELEVÉ témoin | $_" }
$modes = [ordered]@{
  'ordinaire' = @()
  'sans compte' = @('--sans-compte')
  'sans compte, sans graphique' = '--sans-compte', '--sans-graphique'
}
foreach ($nom in $modes.Keys) {
  $mode = @($modes[$nom]); $debut = Get-Date
  (Lancer $mode $t 90 (@($bac, 'sonde') + $demandes)) -split "`r?`n" | Where-Object { $_ -match '^\s*(OUI|NON) |REFUS|refus|trop long|code=|dans un travail' } | ForEach-Object { "RELEVÉ $nom | $_" }
  $version = if ((Lancer $mode $t 15 @($iterion, '--version')) -match '(?m)^v7\.') { 'oui' } else { 'NON' }
  $dit = Lancer $mode 'Q:' 30 @($iterion, 'run', 'Q:\digest.bot', '--recipe', 'Q:\recette.json', '--store-dir', 'Q:\store', '--model', 'digest=openai_compatible/essai', '--sandbox', 'none', '--no-interactive', '--log-level', 'error', '--timeout', '20s', '--json')
  $https = if ($dit -match 'API error 405') { 'oui' } else { 'NON : ' + (($dit -replace '\s+', ' ')[0..400] -join '') }
  Write-Output "RELEVÉ $nom | iterion : version=$version https=$https | $([int]((Get-Date) - $debut).TotalSeconds) s"
}
& $bac effacer alpaga.essai.moindre
schtasks /delete /f /tn alpaga-essai
exit 0
