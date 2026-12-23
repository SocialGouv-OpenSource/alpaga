# Version d'essai des onglets (branche jetable) : l'installer sans fenêtre, la lancer, la laisser
# faire son parcours seule trois fois, la désinstaller, et vérifier qu'elle n'a rien touché d'autre sur la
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
# Ce que ferait une personne assise devant ce poste : mettre la fenêtre devant, changer la taille
# de l'écran et son échelle. Pour cette machine jetable seulement ; l'app, elle, n'insiste jamais.
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Poste {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  public static bool Devant(IntPtr h) {
    for (int i = 0; i < 10 && GetForegroundWindow() != h; i++) {
      keybd_event(0x12, 0x38, 0, UIntPtr.Zero); keybd_event(0x12, 0x38, 2, UIntPtr.Zero);
      SetForegroundWindow(h);
      System.Threading.Thread.Sleep(300);
    }
    return GetForegroundWindow() == h;
  }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int n, byte[] m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(byte[] m, int f);
  // DEVMODEW : 220 octets ; dmSize en 68, dmFields en 72, largeur en 172, hauteur en 176.
  public static int Taille(int w, int h) {
    var m = new byte[220];
    BitConverter.GetBytes((short)220).CopyTo(m, 68);
    if (!EnumDisplaySettingsW(null, -1, m)) return -99;
    BitConverter.GetBytes(0x80000 | 0x100000).CopyTo(m, 72);
    BitConverter.GetBytes(w).CopyTo(m, 172); BitConverter.GetBytes(h).CopyTo(m, 176);
    return ChangeDisplaySettingsW(m, 0);
  }
  [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint f, out uint p, out uint m);
  [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint f, ref uint p, byte[] paths, ref uint m, byte[] modes, IntPtr t);
  [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(byte[] r);
  [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(byte[] r);
  // L'échelle, comme dans les Paramètres : un rang par rapport à celle que Windows conseille.
  public static string Echelle(int voulue) {
    int[] rangs = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };
    uint p, m;
    int e = GetDisplayConfigBufferSizes(2, out p, out m);
    if (e != 0 || p == 0) return "aucun écran lisible (" + e + ")";
    var paths = new byte[72 * p]; var modes = new byte[64 * m];
    e = QueryDisplayConfig(2, ref p, paths, ref m, modes, IntPtr.Zero);
    if (e != 0) return "écran illisible (" + e + ")";
    var lire = new byte[32];
    BitConverter.GetBytes(-3).CopyTo(lire, 0); BitConverter.GetBytes(32).CopyTo(lire, 4);
    Array.Copy(paths, 0, lire, 8, 12);
    e = DisplayConfigGetDeviceInfo(lire);
    if (e != 0) return "échelle illisible (" + e + ")";
    int moins = BitConverter.ToInt32(lire, 20), plus = BitConverter.ToInt32(lire, 28);
    int rang = Array.IndexOf(rangs, voulue) + moins;
    if (rang < moins || rang > plus) return "échelle " + voulue + " % non proposée (de " + moins + " à " + plus + ")";
    var dire = new byte[24];
    BitConverter.GetBytes(-4).CopyTo(dire, 0); BitConverter.GetBytes(24).CopyTo(dire, 4);
    Array.Copy(paths, 0, dire, 8, 12); BitConverter.GetBytes(rang).CopyTo(dire, 20);
    e = DisplayConfigSetDeviceInfo(dire);
    return e == 0 ? "échelle " + voulue + " % posée" : "échelle refusée (" + e + ")";
  }
}
"@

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

# Un passage du parcours automatique. $Intruse : une autre fenêtre passe devant pendant les touches.
$journal = Join-Path $local "logs\alpaga.log"
$pages = Join-Path $local "logs\captures"
function Lire {
  if (-not (Test-Path $journal)) { return "" }
  # Le journal reste ouvert par l'app : une lecture partagée.
  $flux = [IO.File]::Open($journal, "Open", "Read", "ReadWrite, Delete")
  $lecteur = New-Object IO.StreamReader($flux, [Text.Encoding]::UTF8)
  $tout = $lecteur.ReadToEnd()
  $lecteur.Dispose()
  $tout
}
function Parcourir([string] $passage, [switch] $Intruse) {
  Write-Host "=== Parcours automatique, $passage"
  $avant = (Lire).Length
  $vu = Join-Path $Sortie "intruse.txt"
  $autre = $null
  if ($Intruse) {
    $autre = Start-Process pwsh -PassThru -ArgumentList "-NoProfile", "-File", (Join-Path $PSScriptRoot "essai-onglets-intruse.ps1"), "`"$vu`""
    for ($i = 0; $i -lt 60 -and -not (Test-Path $vu); $i++) { Start-Sleep -Milliseconds 500 }
    Voir "l'autre fenêtre est prête" (Test-Path $vu)
  }
  $env:ESSAI_ONGLETS_AUTO = "1"
  $app = Start-Process $exe -PassThru -RedirectStandardOutput (Join-Path $Sortie "sortie-$passage.log") -RedirectStandardError (Join-Path $Sortie "erreurs-$passage.log")
  Remove-Item Env:ESSAI_ONGLETS_AUTO
  for ($i = 0; $i -lt 60 -and -not $app.HasExited -and $app.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 500; $app.Refresh() }
  Voir "$passage : la fenêtre est devant au départ" ([Poste]::Devant($app.MainWindowHandle))
  $prises = 0
  $passee = $false
  $fin = (Get-Date).AddMinutes(12)
  while (-not $app.HasExited -and (Get-Date) -lt $fin) {
    Start-Sleep -Milliseconds 400
    $texte = (Lire).Substring($avant)
    $voulues = @([regex]::Matches($texte, "auto \| capture \| (\S+)") | ForEach-Object { $_.Groups[1].Value })
    # Au milieu des touches : l'onglet recouvert vient d'être regardé, Ctrl+2 est la suivante.
    if ($Intruse -and -not $passee -and $texte -match "auto \| OK \| l'onglet recouvert") {
      $passee = $true
      Set-Content "$vu.devant" "oui"
    }
    while ($prises -lt $voulues.Count) {
      $prises++
      Photo ("{0}-{1:00}-{2}" -f $passage, $prises, $voulues[$prises - 1])
    }
  }
  $code = $null
  if (-not $app.HasExited) { Photo "$passage-blocage"; Stop-Process -Id $app.Id -Force; Voir "$passage : le parcours finit en 12 min" $false }
  else { $app.WaitForExit(); $code = $app.ExitCode }
  Start-Sleep -Seconds 4
  if ($autre) {
    # L'autre fenêtre écoutait-elle ? Une vraie touche, envoyée d'ici, doit lui parvenir.
    Set-Content "$vu.fin" "oui"
    $autre.WaitForExit(20000) | Out-Null
    if (-not $autre.HasExited) { Stop-Process -Id $autre.Id -Force }
  }
  $texte = (Lire).Substring($avant)
  [IO.File]::WriteAllText((Join-Path $Sortie "journal-$passage.log"), $texte)
  if (Test-Path $pages) { Copy-Item $pages (Join-Path $Sortie "pages-$passage") -Recurse }
  $lignes = $texte -split "`n"
  $lignes | Where-Object { $_ -match "auto \||sonde de l|interface \||panique|canal de l|WebView2|coque : micro" } | ForEach-Object { Write-Host $_.TrimEnd() }

  $sautees = @($lignes | Where-Object { $_ -match "auto \| NON JOUÉ" })
  $second = @($sautees | Where-Object { $_ -match "second écran" }).Count
  # Sans tactile sur cette machine, les gestes du doigt sont sautés, et le journal dit pourquoi.
  $sansDoigt = [bool] ($lignes | Where-Object { $_ -match "le tactile n'est pas disponible" })
  if ($sansDoigt) { Write-Host "::warning::$passage : pas de tactile sur cette machine, le doigt n'est pas joué" }
  $ailleurs = @($sautees | Where-Object { $_ -notmatch "second écran" -and -not ($sansDoigt -and $_ -match "au doigt") })
  $ecrans = [System.Windows.Forms.Screen]::AllScreens.Count
  Voir "$passage : aucun échec" (-not ($lignes | Where-Object { $_ -match "auto \| ÉCHEC" }))
  Voir "$passage : le bilan compte juste" ([bool] ($lignes | Where-Object { $_ -match "auto \| bilan \| \d+ vérifications, 0 en échec, $($sautees.Count) non jouées" }))
  Voir "$passage : le code rendu suit le bilan (rendu : $code)" ($code -eq $(if ($sautees.Count) { 2 } else { 0 }))
  Voir "$passage : le second écran n'est sauté que s'il n'y en a pas" (($second -gt 0) -eq ($ecrans -eq 1))
  Voir "$passage : chaque image de page est écrite" (-not ($lignes | Where-Object { $_ -match "auto \| image .*absente" }) -and @($lignes | Where-Object { $_ -match "auto \| image \|" }).Count -gt 5)
  Voir "$passage : aucun interdit obtenu par la page" (-not ($lignes | Where-Object { $_ -cmatch "sonde de l.*(ACCEPT|PRÉSENT|PARTIE|SANS RÉPONSE)" }))
  Voir "$passage : la sonde a écrit son bilan" ([bool] ($lignes | Where-Object { $_ -match "bilan : \d+ essais, \d+ refusés ou absents, 0 à voir" }))
  # La politique de la page laisse passer le micro : c'est donc notre filtre qui a répondu.
  Voir "$passage : le micro, déclaré mais écoute éteinte, est refusé par notre filtre" ([bool] ($lignes | Where-Object { $_ -match "coque : micro refusé à l'onglet" }))
  Voir "$passage : le micro n'est jamais accordé" (-not ($lignes | Where-Object { $_ -match "coque : micro accordé" }))
  Voir "$passage : deux moteurs arrêtés, deux fermetures dites" (@($lignes | Where-Object { $_ -match "le moteur de la page s'est arrêté" }).Count -eq 2)
  Voir "$passage : aucune panique" ($texte -notmatch "panique")
  if (-not $Intruse) {
    Voir "$passage : toutes les touches sont jouées" ($ailleurs.Count -eq 0)
    return
  }
  $recu = @(Get-Content $vu -Encoding utf8)
  Write-Host "L'autre fenêtre a noté : $($recu -join ', ')"
  Voir "l'autre fenêtre est passée devant" ("devant" -in $recu)
  Voir "elle a reçu la touche du script, et elle seule" (($recu | Where-Object { $_ -like "touche *" -or $_ -eq "appui" }) -join "," -eq "touche X")
  Voir "les touches d'avant sont jouées" ([bool] ($lignes | Where-Object { $_ -match "auto \| OK \| Ctrl\+1 depuis" }))
  Voir "toutes celles d'après sont sautées" (@($ailleurs | Where-Object { $_ -match "Ctrl\+2|Ctrl\+Tab|Ctrl\+Maj|Maj\+Tab :|Tab : de|F5|de retour dans la fenêtre|Ctrl\+W|le chat reste|se rouvre par" }).Count -eq 10 -and [bool] ($sautees | Where-Object { $_ -match "au doigt, après" }))
  Voir "le journal dit pourquoi" ([bool] ($lignes | Where-Object { $_ -match "auto \| poste \| une autre fenêtre est devant" }))
}
# Trois postes en un : l'écran d'origine, puis deux échelles courantes.
Parcourir "100"
Write-Host "Écran de 1920 × 1080 : $([Poste]::Taille(1920, 1080)) (0 : fait). $([Poste]::Echelle(125))"
Start-Sleep -Seconds 3
Parcourir "125"
Write-Host "$([Poste]::Echelle(150))"
Start-Sleep -Seconds 3
Parcourir "150-autre-fenetre" -Intruse
Voir "les réglages de la personne n'ont pas bougé" (-not (Test-Path (Join-Path $roaming "integrations.json")) -and -not (Test-Path (Join-Path $roaming "onglets.json")))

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
