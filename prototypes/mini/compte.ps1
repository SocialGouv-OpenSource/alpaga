# Joue des essais déjà compilés sous un compte neuf, hors des administrateurs : compte.ps1 <binaire> '<arguments>'
param([string]$Essai, [string]$Suite = '')
$ErrorActionPreference = 'Stop'
# Le mot de passe est tiré ici et jamais affiché.
$secret = ConvertTo-SecureString ('Aa1!' + [guid]::NewGuid().ToString('N')) -AsPlainText -Force
New-LocalUser -Name essai -Password $secret -AccountNeverExpires | Out-Null
Add-LocalGroupMember -SID S-1-5-32-545 -Member essai -ErrorAction SilentlyContinue
New-Item -ItemType Directory C:\essai, C:\essai\journal | Out-Null
Copy-Item $Essai C:\essai\essai.exe
Set-Content C:\essai\suite.txt $Suite
@'
$suite = Get-Content C:\essai\suite.txt
$sid = ([Security.Principal.WindowsIdentity]::GetCurrent()).User.Value
# Les variables sont encore celles de qui a créé ce compte.
$env:USERPROFILE = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid").ProfileImagePath
$env:APPDATA = Join-Path $env:USERPROFILE 'AppData\Roaming'
$env:LOCALAPPDATA = Join-Path $env:USERPROFILE 'AppData\Local'
$env:TEMP = $env:TMP = Join-Path $env:LOCALAPPDATA 'Temp'
New-Item -ItemType Directory -Force $env:TEMP | Out-Null
$j = 'C:\essai\journal\essais.txt'
$qui = whoami /groups | Select-String 'S-1-16-\d+'
"compte $(whoami), $env:LOCALAPPDATA, intégrité $($qui.Matches[0].Value), administrateur $([bool](whoami /groups | Select-String 'S-1-5-32-544'))" | Out-File $j -Encoding utf8
$env:RUST_TEST_THREADS = '4'
cmd /c "C:\essai\essai.exe $suite >> $j 2>&1"
"code $LASTEXITCODE" | Out-File $j -Append -Encoding utf8
'@ | Set-Content C:\essai\lance.ps1 -Encoding utf8
icacls C:\essai /grant 'essai:(OI)(CI)RX' | Out-Null
icacls C:\essai\journal /grant 'essai:(OI)(CI)M' | Out-Null
$compte = [pscredential]::new("$env:COMPUTERNAME\essai", $secret)
$lance = Start-Process (Get-Command pwsh).Source -Credential $compte -LoadUserProfile -WorkingDirectory C:\essai -PassThru `
  -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\essai\lance.ps1'
if (-not $lance.WaitForExit(600000)) { $lance.Kill($true); Write-Output '::error::Essais trop longs.' }
Get-Content C:\essai\journal\essais.txt -Encoding utf8
if (-not (Select-String -Quiet -Path C:\essai\journal\essais.txt -Pattern '^code 0$')) { exit 1 }
