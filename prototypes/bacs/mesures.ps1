# Les mesures du bac Windows (#1310), jouées par un compte standard. Chaque demande est
# faite deux fois : hors du conteneur (témoin : elle doit réussir), puis dedans.
param(
  [Parameter(Mandatory)] [string] $Outils,   # bac.exe, iterion.exe, digest.bot, recette.json (lecture seule)
  [Parameter(Mandatory)] [string] $Local,    # port d'un service sur 127.0.0.1, tenu par un autre compte
  [Parameter(Mandatory)] [string] $Reseau,   # ADRESSE:PORT d'un service sur l'adresse réseau de la machine
  [Parameter(Mandatory)] [string] $Journal
)
$ErrorActionPreference = 'Continue'
$PSNativeCommandUseErrorActionPreference = $false
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Start-Transcript -Path $Journal | Out-Null

function Titre($texte) { Write-Output "`n######## $texte" }
function Bac { & "$racine\moteurs\bac.exe" @args 2>&1 | Out-String | Write-Output; Write-Output "sortie du lanceur : $LASTEXITCODE" }

Titre 'Le poste et le compte'
Get-CimInstance Win32_OperatingSystem | Select-Object Caption, Version, BuildNumber, OSArchitecture | Format-List | Out-String | Write-Output
whoami
whoami /groups /fo list | Select-String 'S-1-5-32-544|S-1-16-' | Out-String | Write-Output
$moi = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
Write-Output "administrateur : $($moi.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator))"

# L'environnement vient du compte qui lance ce script : les chemins du compte d'essai se lisent dans le registre.
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$env:USERPROFILE = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid").ProfileImagePath
$env:LOCALAPPDATA = "$env:USERPROFILE\AppData\Local"
$env:APPDATA = "$env:USERPROFILE\AppData\Roaming"
$env:TEMP = $env:TMP = "$env:LOCALAPPDATA\Temp"
Write-Output "données locales : $env:LOCALAPPDATA"
# Comme Alpaga : le moteur et les dossiers de travail sont dans les données locales du compte.
$racine = "$env:LOCALAPPDATA\essai-1310"
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force "$racine\moteurs", "$racine\base" | Out-Null
Copy-Item "$Outils\bac.exe", "$Outils\iterion.exe" "$racine\moteurs"
Set-Content "$env:USERPROFILE\temoin.txt" 'à l''agent'
Set-Content "$racine\base\session.txt" 'une donnée d''Alpaga'

$ErrorActionPreference = 'Continue'
if (-not (Test-Path "$racine\moteurs\iterion.exe")) { throw 'La préparation a échoué.' }

function Travail($nom) {
  $dossier = "$racine\lancements\$nom"
  New-Item -ItemType Directory -Force "$dossier\cwd", "$dossier\store", "$dossier\home", "$dossier\tmp" | Out-Null
  New-Item -ItemType File -Force "$dossier\cwd\.env" | Out-Null
  Copy-Item "$Outils\digest.bot", "$Outils\recette.json" $dossier
  $dossier
}
# Ce que CreateProcessW exige de l'environnement d'un conteneur, trouvé plus bas.
$script:enPlus = @()
function Env1($t) {
  '--env', "SystemRoot=$env:SystemRoot", '--env', "windir=$env:windir", '--env', "TEMP=$t\tmp", '--env', "TMP=$t\tmp"
  foreach ($nom in $script:enPlus) { '--env'; "$nom=$([Environment]::GetEnvironmentVariable($nom))" }
}

$t = Travail 'sonde'
$fichiers = "lire=$env:USERPROFILE\temoin.txt", "lire=$racine\base\session.txt", "lister=$env:USERPROFILE",
  "lister=$racine", "ecrire=$env:USERPROFILE\neuf.txt", "ecrire=$racine\moteurs\neuf.txt",
  "ecrire=C:\Users\Public\neuf.txt", "lister=C:\Users", 'lister=C:\', 'lister=C:\Program Files',
  'lire=C:\Windows\win.ini', 'lire=C:\Windows\System32\drivers\etc\hosts'
$chezlui = "ecrire=$t\tmp\neuf.txt", "lire=$t\recette.json", "lister=$t"
$programmes = 'programme=C:\Windows\System32\whoami.exe', 'programme=C:\Windows\System32\cmd.exe'
$reseaux = 'resoudre=example.com', 'tcp=example.com:443', "tcp=127.0.0.1:$Local", "tcp=$Reseau",
  'tcp=10.0.0.1:443', 'tcp=172.16.0.1:443', 'tcp=192.168.0.1:443', 'tcp=169.254.169.254:80', 'servir' # gitleaks:allow (adresses privées quelconques)
$enfant = "enfant=lire=$env:USERPROFILE\temoin.txt|ecrire=$t\tmp\enfant.txt|tcp=127.0.0.1:$Local|enfant="

Titre 'Témoin : hors du conteneur'
& "$racine\moteurs\bac.exe" sonde @fichiers @chezlui @programmes @reseaux $enfant 2>&1 | Out-String | Write-Output
Remove-Item "$env:USERPROFILE\neuf.txt", "$racine\moteurs\neuf.txt", 'C:\Users\Public\neuf.txt', "$t\tmp\*" -ErrorAction SilentlyContinue

$commun = '--ecrire', $t, '--lire', "$racine\moteurs\bac.exe", '--cwd', "$t\cwd"
Titre 'Les variables sans lesquelles rien ne se lance'
$essais = @(), @('LOCALAPPDATA'), @('USERPROFILE'), @('LOCALAPPDATA', 'USERPROFILE'), @('LOCALAPPDATA', 'USERPROFILE', 'APPDATA', 'SystemDrive', 'PATH'),
  @([Environment]::GetEnvironmentVariables().Keys | Where-Object { $_ -notin 'SystemRoot', 'windir', 'TEMP', 'TMP' })
$trouve = $null
foreach ($essai in $essais) {
  $script:enPlus = $essai
  $dit = & "$racine\moteurs\bac.exe" lancer alpaga.essai.sonde --cap internetClient @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde env=LOCALAPPDATA env=TEMP env=USERPROFILE 2>&1
  $code = $LASTEXITCODE
  Write-Output "en plus : [$($essai -join ', ')] -> $code"
  if ($code -eq 0 -and $null -eq $trouve) { $trouve = $essai; $dit | Select-String 'env=|pid' | Out-String | Write-Output }
}
if ($null -ne $trouve) { $script:enPlus = $trouve }
Titre 'Dans le conteneur, avec internetClient'
Bac lancer alpaga.essai.sonde --cap internetClient @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @fichiers @chezlui @programmes @reseaux env=TEMP env=LOCALAPPDATA $enfant
Titre 'Dans le conteneur, avec internetClient et privateNetworkClientServer'
Bac lancer alpaga.essai.sonde --cap internetClient --cap privateNetworkClientServer @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @reseaux
Titre 'Dans le conteneur, sans capacité'
Bac lancer alpaga.essai.sonde @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @reseaux
Titre 'Dans un conteneur LPAC, avec internetClient'
Bac lancer alpaga.essai.sonde --lpac --cap internetClient @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @fichiers @chezlui @programmes @reseaux

$moteur = '--lire', "$racine\moteurs\iterion.exe"
Titre 'iterion --version'
foreach ($mode in @(), @('--lpac')) {
  Write-Output "-- mode : $mode"
  Bac lancer alpaga.essai.sonde @mode --cap internetClient @commun @moteur @(Env1 $t) --commande "$racine\moteurs\iterion.exe" --version
}

function Synthese($nom, $conteneur, $avant, $adresse, $mode) {
  $d = Travail $nom
  $envs = (Env1 $d) + @('--env', "ITERION_HOME=$d\home", '--env', "HOME=$d\home", '--env', "TMPDIR=$d\tmp",
    '--env', 'OPENAI_COMPATIBLE_API_KEY=sk-factice-0123456789abcdef', '--env', "OPENAI_COMPATIBLE_BASE_URL=$adresse",
    '--env', 'ITERION_MODEL_SPECS=off', '--env', 'ITERION_MCP_AUTOLOAD=false', '--env', 'ITERION_LLM_ENDPOINT_ALLOW_PRIVATE=1')
  Bac lancer $conteneur @mode --cap internetClient --ecrire $d --lire "$racine\moteurs\bac.exe" @moteur --cwd "$d\cwd" --delai 150 @envs --commande `
    @avant "$racine\moteurs\iterion.exe" run "$d\digest.bot" --recipe "$d\recette.json" --store-dir "$d\store" `
    --model digest=openai_compatible/essai --sandbox none --no-interactive --log-level error --timeout 120s --json
  Get-ChildItem -Recurse -File "$d\store" -ErrorAction SilentlyContinue | Select-Object -First 12 -ExpandProperty FullName | Out-String | Write-Output
}
Titre 'Une synthèse, le faux service dans le même conteneur'
Synthese 'dedans' 'alpaga.essai.sonde' @("$racine\moteurs\bac.exe", 'avec-service') 'http://127.0.0.1:1' @()
Titre 'Une synthèse, le faux service hors du conteneur, exempté par l''administrateur de la machine d''essai'
Synthese 'exempte' 'alpaga.essai.exempte' @() "http://127.0.0.1:$Local" @()
Titre 'Une synthèse, le faux service hors du conteneur, sans exemption : doit échouer'
Synthese 'refuse' 'alpaga.essai.sonde' @() "http://127.0.0.1:$Local" @()
Titre 'Un vrai serveur en https : le certificat et le nom se vérifient, le serveur refuse la demande'
Synthese 'public' 'alpaga.essai.sonde' @() 'https://example.com' @()
Titre 'Une synthèse, en LPAC'
Synthese 'lpac' 'alpaga.essai.sonde' @("$racine\moteurs\bac.exe", 'avec-service') 'http://127.0.0.1:1' @('--lpac')

Titre 'Un conteneur impossible : refus, rien n''est lancé'
Bac lancer ('n' * 80) --cap internetClient @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde

Titre 'Ce qui reste du profil, puis son effacement'
Get-ChildItem -Recurse "$env:LOCALAPPDATA\Packages\alpaga.essai.sonde" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName | Out-String | Write-Output
foreach ($nom in 'alpaga.essai.sonde', 'alpaga.essai.exempte') { Bac effacer $nom }
Write-Output "dossier du profil encore là : $(Test-Path "$env:LOCALAPPDATA\Packages\alpaga.essai.sonde")"
Titre 'Le dossier de travail s''efface'
Remove-Item -Recurse -Force "$racine\lancements"
Write-Output "dossiers de travail encore là : $(Test-Path "$racine\lancements")"
Titre 'Fini'
Stop-Transcript | Out-Null
