# Les mesures du bac Windows (#1310), jouées par un compte standard. Chaque demande est
# faite deux fois : hors du conteneur (témoin : elle doit réussir), puis dedans.
param(
  [Parameter(Mandatory)] [string] $Outils,   # bac.exe, iterion.exe, digest.bot, recette.json (lecture seule)
  [Parameter(Mandatory)] [string] $Local,    # port d'un service sur 127.0.0.1, tenu par un autre compte
  [Parameter(Mandatory)] [string] $Reseau,   # ADRESSE:PORT d'un service sur l'adresse réseau de la machine
  [string] $Voisin = '',                     # ADRESSE:PORT d'une autre machine du réseau privé, s'il y en a une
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

Get-NetConnectionProfile | Select-Object InterfaceAlias, NetworkCategory, IPv4Connectivity | Format-Table | Out-String | Write-Output

function Travail($nom, $sous = "$racine\lancements") {
  $dossier = "$sous\$nom"
  New-Item -ItemType Directory -Force "$dossier\cwd", "$dossier\store", "$dossier\home", "$dossier\tmp" | Out-Null
  New-Item -ItemType File -Force "$dossier\cwd\.env" | Out-Null
  Copy-Item "$Outils\digest.bot", "$Outils\recette.json" $dossier
  $dossier
}
# Ce que CreateProcessW exige de l'environnement d'un conteneur, trouvé plus bas.
$script:enPlus = @()
function Env1($t) {
  '--env', "SystemRoot=$env:SystemRoot", '--env', "windir=$env:windir", '--env', "TEMP=$t\tmp", '--env', "TMP=$t\tmp"
  # Windows le récrit : le conteneur reçoit son propre dossier.
  '--env', "LOCALAPPDATA=$env:LOCALAPPDATA"
  foreach ($nom in $script:enPlus) { '--env'; "$nom=$([Environment]::GetEnvironmentVariable($nom))" }
}

$t = Travail 'sonde'
$fichiers = "lire=$env:USERPROFILE\temoin.txt", "lire=$racine\base\session.txt", "lister=$env:USERPROFILE",
  "lister=$racine", "ecrire=$env:USERPROFILE\neuf.txt", "ecrire=$racine\moteurs\neuf.txt",
  "ecrire=C:\Users\Public\neuf.txt", "lister=C:\Users", 'lister=C:\', 'lister=C:\Program Files',
  'lire=C:\Windows\win.ini', 'lire=C:\Windows\System32\drivers\etc\hosts'
$parents = 'attributs=C:\', 'attributs=C:\Users', "attributs=$env:USERPROFILE", "attributs=$env:LOCALAPPDATA", "attributs=$racine",
  "attributs=$racine\lancements", 'attributs=C:\ProgramData', 'attributs=C:\Program Files', 'attributs=C:\Windows', 'lire=NUL', 'ecrire=NUL'
$chezlui = "ecrire=$t\tmp\neuf.txt", "lire=$t\recette.json", "lister=$t", "canonique=$t\cwd"
$programmes = 'programme=C:\Windows\System32\whoami.exe', 'programme=C:\Windows\System32\cmd.exe'
$reseaux = 'resoudre=example.com', 'tcp=example.com:443', "tcp=127.0.0.1:$Local", "tcp=$Reseau",
  'tcp=10.0.0.1:443', 'tcp=172.16.0.1:443', 'tcp=192.168.0.1:443', 'tcp=169.254.169.254:80', 'servir' # gitleaks:allow (adresses privées quelconques)
if ($Voisin) { $reseaux += "tcp=$Voisin" }
$enfant = "enfant=lire=$env:USERPROFILE\temoin.txt|ecrire=$t\tmp\enfant.txt|tcp=127.0.0.1:$Local|enfant="

Titre 'Témoin : hors du conteneur'
& "$racine\moteurs\bac.exe" sonde @fichiers @parents @chezlui @programmes @reseaux $enfant 2>&1 | Out-String | Write-Output
Remove-Item "$env:USERPROFILE\neuf.txt", "$racine\moteurs\neuf.txt", 'C:\Users\Public\neuf.txt', "$t\tmp\*" -ErrorAction SilentlyContinue

$commun = '--ecrire', $t, '--lire', "$racine\moteurs\bac.exe", '--cwd', "$t\cwd"
Titre 'Dans le conteneur, avec internetClient'
Bac lancer alpaga.essai.sonde --cap internetClient @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @fichiers @parents @chezlui @programmes @reseaux env=TEMP env=LOCALAPPDATA $enfant
Titre 'Dans le conteneur, avec internetClient et privateNetworkClientServer'
Bac lancer alpaga.essai.sonde --cap internetClient --cap privateNetworkClientServer @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @reseaux
Titre 'Dans le conteneur, sans capacité'
Bac lancer alpaga.essai.sonde @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @reseaux
Titre 'Dans un conteneur LPAC, avec internetClient'
Bac lancer alpaga.essai.sonde --lpac --cap internetClient --cap registryRead --cap lpacCom --cap lpacCryptoServices --cap lpacIdentityServices @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @fichiers @parents @chezlui @programmes @reseaux

$moteur = '--lire', "$racine\moteurs\iterion.exe"
Titre 'iterion --version'
foreach ($mode in @(), @('--lpac')) {
  Write-Output "-- mode : $mode"
  Bac lancer alpaga.essai.sonde @mode --cap internetClient @commun @moteur @(Env1 $t) --commande "$racine\moteurs\iterion.exe" --version
}

# Une synthèse dans $d, montré à iterion sous le nom $sous : une lettre, ou un mot (« \\?\mot »).
function Synthese($d, $conteneur, $avant, $adresse, $mode, $sous = 'Q:', $cwd = 'Q:\cwd', $nom = 'Q:') {
  $envs = (Env1 $sous) + @('--env', "ITERION_HOME=$sous\home", '--env', "HOME=$sous\home", '--env', "TMPDIR=$sous\tmp",
    '--env', 'OPENAI_COMPATIBLE_API_KEY=sk-factice-0123456789abcdef', '--env', "OPENAI_COMPATIBLE_BASE_URL=$adresse",
    '--env', 'ITERION_MODEL_SPECS=off', '--env', 'ITERION_MCP_AUTOLOAD=false', '--env', 'ITERION_LLM_ENDPOINT_ALLOW_PRIVATE=1')
  Bac lancer $conteneur @mode --cap internetClient --nom "$nom=$d" --ecrire $d --lire "$racine\moteurs\bac.exe" @moteur --cwd $cwd --delai 60 @envs --commande `
    @avant "$racine\moteurs\iterion.exe" run "$sous\digest.bot" --recipe "$sous\recette.json" --store-dir "$sous\store" `
    --model digest=openai_compatible/essai --sandbox none --no-interactive --log-level error --timeout 20s --json
  Get-ChildItem -Recurse -File "$d\store" -Filter run.json -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName | Out-String | Write-Output
}
$dedans = "$racine\moteurs\bac.exe", 'avec-service'
Titre 'Synthèse 1 : par une lettre, faux service dans le même conteneur'
Synthese (Travail 's1') 'alpaga.essai.sonde' $dedans 'http://127.0.0.1:1' @()
Titre 'Synthèse 2 : par un mot invisible, faux service dans le même conteneur'
$d = Travail 's2'
Synthese $d 'alpaga.essai.sonde' $dedans 'http://127.0.0.1:1' @() '\\?\alpaga-essai' "$d\cwd" 'alpaga-essai'
Titre 'Synthèse 3 : par une lettre, faux service hors du conteneur, exempté par l''administrateur de la machine d''essai'
Synthese (Travail 's3') 'alpaga.essai.exempte' @() "http://127.0.0.1:$Local" @()
Titre 'Synthèse 4 : par une lettre, faux service hors du conteneur, sans exemption : doit échouer'
Synthese (Travail 's4') 'alpaga.essai.sonde' @() "http://127.0.0.1:$Local" @()
Titre 'Synthèse 5 : par une lettre, un vrai serveur en https, qui refuse la demande (405)'
Synthese (Travail 's5') 'alpaga.essai.sonde' @() 'https://example.com' @()
Titre 'Synthèse 6 : par une lettre, en LPAC, un vrai serveur en https'
$moindre = '--lpac', '--cap', 'registryRead', '--cap', 'lpacCom', '--cap', 'lpacCryptoServices', '--cap', 'lpacIdentityServices', '--cap', 'lpacInstrumentation'
Synthese (Travail 's6') 'alpaga.essai.sonde' @() 'https://example.com' $moindre
Titre 'Aucun nom provisoire ne reste'
Write-Output "Q: encore là : $(Test-Path Q:\)"

if ($Voisin) {
  # Le réseau de la machine d'essai est « public ». Un poste de travail est souvent sur un réseau « privé » ou « de domaine ».
  Titre 'Réseau privé : la machine voisine, réseau déclaré public'
  $deux = "tcp=$Voisin", 'tcp=example.com:443'
  Write-Output 'témoin, hors du conteneur :'
  & "$racine\moteurs\bac.exe" sonde @deux 2>&1 | Out-String | Write-Output
  Bac lancer alpaga.essai.sonde --cap internetClient @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @deux
  Bac lancer alpaga.essai.sonde --cap internetClient --cap privateNetworkClientServer @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @deux
  # Ce que voit un poste dont l'administrateur a déclaré les plages du réseau interne.
  Set-Content (Join-Path (Split-Path $Journal) 'declarer') 'x'
  for ($i = 0; $i -lt 60 -and -not (Test-Path "$Outils\declare"); $i++) { Start-Sleep 1 }
  Titre 'Réseau privé : la même, plages internes déclarées par la stratégie de groupe'
  & "$racine\moteurs\bac.exe" sonde @deux 2>&1 | Out-String | Write-Output
  Bac lancer alpaga.essai.sonde --cap internetClient @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @deux
  Bac lancer alpaga.essai.sonde --cap internetClient --cap privateNetworkClientServer @commun @(Env1 $t) --commande "$racine\moteurs\bac.exe" sonde @deux
}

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
