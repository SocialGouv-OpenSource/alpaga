# Joue des essais déjà compilés sous un compte neuf, hors des administrateurs : compte.ps1 <binaire> <arguments…>
param([string]$Essai, [Parameter(ValueFromRemainingArguments)][string[]]$Suite)
$ErrorActionPreference = 'Stop'
# Le mot de passe est tiré ici et jamais affiché.
$secret = ConvertTo-SecureString ('Aa1!' + [guid]::NewGuid().ToString('N')) -AsPlainText -Force
New-LocalUser -Name essai -Password $secret -AccountNeverExpires | Out-Null
Add-LocalGroupMember -SID S-1-5-32-545 -Member essai -ErrorAction SilentlyContinue
New-Item -ItemType Directory C:\essai, C:\essai\journal | Out-Null
Copy-Item $Essai C:\essai\essai.exe
@'
param([string]$Suite)
$j = 'C:\essai\journal\essais.txt'
$qui = whoami /groups | Select-String 'S-1-16-\d+'
"compte $(whoami), $([Environment]::GetFolderPath('LocalApplicationData')), intégrité $($qui.Matches[0].Value), administrateur $([bool](whoami /groups | Select-String 'S-1-5-32-544'))" | Out-File $j -Encoding utf8
# Les variables sont encore celles de qui a créé ce compte : celles-ci viennent de Windows.
$env:USERPROFILE = [Environment]::GetFolderPath('UserProfile')
$env:APPDATA = [Environment]::GetFolderPath('ApplicationData')
$env:LOCALAPPDATA = [Environment]::GetFolderPath('LocalApplicationData')
$env:TEMP = $env:TMP = Join-Path $env:LOCALAPPDATA 'Temp'
New-Item -ItemType Directory -Force $env:TEMP | Out-Null
$env:RUST_TEST_THREADS = '4'
cmd /c "C:\essai\essai.exe $Suite >> $j 2>&1"
"code $LASTEXITCODE" | Out-File $j -Append -Encoding utf8
'@ | Set-Content C:\essai\lance.ps1 -Encoding utf8
icacls C:\essai /grant 'essai:(OI)(CI)RX' | Out-Null
icacls C:\essai\journal /grant 'essai:(OI)(CI)M' | Out-Null
$compte = [pscredential]::new("$env:COMPUTERNAME\essai", $secret)
$lance = Start-Process (Get-Command pwsh).Source -Credential $compte -LoadUserProfile -WorkingDirectory C:\essai -PassThru `
  -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\essai\lance.ps1', "`"$($Suite -join ' ')`""
if (-not $lance.WaitForExit(600000)) { $lance.Kill($true); Write-Output '::error::Essais trop longs.' }
Get-Content C:\essai\journal\essais.txt -Encoding utf8
if (-not (Select-String -Quiet -Path C:\essai\journal\essais.txt -Pattern '^code 0$')) { exit 1 }
