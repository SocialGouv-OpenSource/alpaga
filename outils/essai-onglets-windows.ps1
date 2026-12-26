# Version d'essai des onglets (branche jetable) : l'installer sans fenêtre, la lancer, la laisser
# faire son parcours seule quatre fois, la désinstaller, et vérifier qu'elle n'a rien touché d'autre sur la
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
function Trouver {
  Get-ChildItem "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction SilentlyContinue |
    ForEach-Object { Get-ItemProperty $_.PSPath } | Where-Object { $_.DisplayName -eq $nom } | Select-Object -First 1
}
function Raccourcis { @(Get-ChildItem $menu -Recurse -Filter *.lnk | ForEach-Object FullName | Sort-Object) }
$lien = "$classes\fr.gouv.social.alpaga"
# Le lien de l'Alpaga de la personne, tel qu'il est : par sa commande.
function Lien { (Get-ItemProperty "$lien\shell\open\command" -ErrorAction SilentlyContinue).'(default)' }
function LienEssai { Test-Path "$lien.essai-onglets" }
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
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, [Out] int[] r);
  public struct Point { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint quoi);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  delegate bool Visite(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Visite v, IntPtr p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, System.Text.StringBuilder s, int n);
  // La plus grande fenêtre visible du programme, ou zéro. Pas MainWindowHandle : l'app a aussi une
  // fenêtre technique, dite visible et sans taille, qu'il rend parfois.
  public static IntPtr Fenetre(int programme) {
    IntPtr trouvee = IntPtr.Zero;
    long plus = 100000;
    EnumWindows((h, p) => {
      uint pid;
      GetWindowThreadProcessId(h, out pid);
      var r = new int[4];
      if (pid == (uint)programme && IsWindowVisible(h) && GetWindowRect(h, r)) {
        long aire = (long)(r[2] - r[0]) * (r[3] - r[1]);
        if (aire > plus) { plus = aire; trouvee = h; }
      }
      return true;
    }, IntPtr.Zero);
    return trouvee;
  }
  // Un vrai clic dans la fenêtre, au premier endroit où rien ne la couvre. Rend ce qui s'est passé.
  public static string Cliquer(IntPtr h) {
    // En pixels de l'écran, quelle que soit l'échelle.
    IntPtr avant = SetThreadDpiAwarenessContext(new IntPtr(-4));
    try {
      var r = new int[4];
      if (!GetWindowRect(h, r)) return "fenêtre sans place";
      string vu = "fenêtre de " + (r[2] - r[0]) + " × " + (r[3] - r[1]) + " en " + r[0] + ", " + r[1];
      foreach (int y in new[] { 85, 70, 55, 40 })
        foreach (int x in new[] { 50, 25, 75 }) {
          var p = new Point { X = r[0] + (r[2] - r[0]) * x / 100, Y = r[1] + (r[3] - r[1]) * y / 100 };
          IntPtr dessus = GetAncestor(WindowFromPoint(p), 2);
          if (dessus != h) {
            var classe = new System.Text.StringBuilder(200);
            GetClassNameW(dessus, classe, 200);
            vu += " ; à " + p.X + ", " + p.Y + " : " + classe;
            continue;
          }
          SetCursorPos(p.X, p.Y);
          System.Threading.Thread.Sleep(200);
          mouse_event(2, 0, 0, 0, UIntPtr.Zero);
          System.Threading.Thread.Sleep(80);
          mouse_event(4, 0, 0, 0, UIntPtr.Zero);
          for (int i = 0; i < 10 && GetForegroundWindow() != h; i++) System.Threading.Thread.Sleep(100);
          return (GetForegroundWindow() == h ? "devant" : "resté derrière") + " après un clic à " + p.X + ", " + p.Y + " ; " + vu;
        }
      return "couverte partout ; " + vu;
    } finally { SetThreadDpiAwarenessContext(avant); }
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
Voir "aucun lien d'Alpaga sur cette machine neuve" (-not (Test-Path $lien))
$raccourcisAvant = Raccourcis
$lancementsAvant = Lancements

# L'Alpaga de la personne : un autre programme du même nom, lancé d'un autre dossier.
$faux = Join-Path ([IO.Path]::GetTempPath()) "alpaga-installe"
New-Item -ItemType Directory -Force -Path $faux | Out-Null
Copy-Item "$env:SystemRoot\System32\PING.EXE" (Join-Path $faux "alpaga.exe")
$alpaga = Start-Process (Join-Path $faux "alpaga.exe") -ArgumentList "-t", "127.0.0.1" -PassThru -WindowStyle Hidden
Start-Sleep -Seconds 1
Voir "un faux alpaga.exe tourne" (-not $alpaga.HasExited)
# Et son lien, comme l'installateur d'Alpaga le déclare.
$commande = "`"$(Join-Path $faux "alpaga.exe")`" `"%1`""
$cleLien = New-Item -Path "$lien\shell\open\command" -Force
Set-ItemProperty $lien -Name "URL Protocol" -Value ""
Set-ItemProperty $cleLien.PSPath -Name "(default)" -Value $commande
Voir "le lien de cet Alpaga est déclaré" ((Lien) -eq $commande)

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
Voir "l'installateur laisse le lien d'Alpaga, et n'en déclare aucun" ((Lien) -eq $commande -and -not (LienEssai))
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

# Un passage du parcours automatique. $Autre : ce que fait une autre fenêtre, ouverte avant l'app.
#   rien    il n'y en a pas : l'app est mise devant, toutes les touches se jouent ;
#   passe   elle passe devant au milieu des touches : les suivantes ne partent pas ;
#   attend  elle est devant et y reste, puis quelqu'un clique dans l'app : toutes les touches se jouent ;
#   garde   elle est devant, et personne ne clique : aucune touche ne part.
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
function Parcourir([string] $passage, [string] $Autre = "rien") {
  Write-Host "=== Parcours automatique, $passage"
  $avant = (Lire).Length
  $vu = Join-Path $Sortie "intruse-$passage.txt"
  $fenetre = $null
  $tenue = $Autre -in "attend", "garde"
  if ($Autre -ne "rien") {
    $fenetre = Start-Process pwsh -PassThru -ArgumentList "-NoProfile", "-File", (Join-Path $PSScriptRoot "essai-onglets-intruse.ps1"), "`"$vu`""
    for ($i = 0; $i -lt 60 -and -not (Test-Path $vu); $i++) { Start-Sleep -Milliseconds 500 }
    Voir "$passage : l'autre fenêtre est prête" (Test-Path $vu)
  }
  if ($tenue) {
    Set-Content "$vu.garde" "oui"
    Set-Content "$vu.devant" "oui"
    for ($i = 0; $i -lt 40 -and "devant" -notin @(Get-Content $vu -Encoding utf8); $i++) { Start-Sleep -Milliseconds 250 }
  }
  $env:ESSAI_ONGLETS_AUTO = "1"
  $app = Start-Process $exe -PassThru -RedirectStandardOutput (Join-Path $Sortie "sortie-$passage.log") -RedirectStandardError (Join-Path $Sortie "erreurs-$passage.log")
  Remove-Item Env:ESSAI_ONGLETS_AUTO
  for ($i = 0; $i -lt 60 -and -not $app.HasExited -and [Poste]::Fenetre($app.Id) -eq 0; $i++) { Start-Sleep -Milliseconds 500 }
  if (-not $tenue) { Voir "$passage : la fenêtre est devant au départ" ([Poste]::Devant([Poste]::Fenetre($app.Id))) }
  $prises = 0
  $passee = $false
  $attente = $null
  $clic = $false
  $debut = Get-Date
  $fin = $debut.AddMinutes(8)
  while (-not $app.HasExited -and (Get-Date) -lt $fin) {
    Start-Sleep -Milliseconds 400
    $texte = (Lire).Substring($avant)
    $voulues = @([regex]::Matches($texte, "auto \| capture \| (\S+)") | ForEach-Object { $_.Groups[1].Value })
    # Au milieu des touches : l'onglet recouvert vient d'être regardé, Ctrl+2 est la suivante.
    if ($Autre -eq "passe" -and -not $passee -and $texte -match "auto \| OK \| l'onglet recouvert") {
      $passee = $true
      Set-Content "$vu.devant" "oui"
    }
    if ($tenue -and -not $attente -and $texte -match "auto \| poste \| l'app attend un clic") {
      $attente = Get-Date
      Photo "$passage-attente"
    }
    # Quinze secondes plus tard, quelqu'un clique dans la fenêtre de l'app.
    if ($Autre -eq "attend" -and $attente -and -not $clic -and (Get-Date) -gt $attente.AddSeconds(15)) {
      $clic = $true
      Voir "$passage : rien n'est parti pendant l'attente" ($texte -notmatch "auto \| (OK|ÉCHEC) \| (la page de l'onglet prend|Ctrl)")
      Remove-Item "$vu.garde"
      Start-Sleep -Milliseconds 400
      $dit = [Poste]::Cliquer([Poste]::Fenetre($app.Id))
      Voir "$passage : un clic met la fenêtre de l'app devant ($dit)" ($dit -like "devant*")
    }
    while ($prises -lt $voulues.Count) {
      $prises++
      Photo ("{0}-{1:00}-{2}" -f $passage, $prises, $voulues[$prises - 1])
    }
  }
  $code = $null
  if (-not $app.HasExited) { Photo "$passage-blocage"; Stop-Process -Id $app.Id -Force; Voir "$passage : le parcours finit en 8 min" $false }
  else { $app.WaitForExit(); $code = $app.ExitCode }
  Start-Sleep -Seconds 4
  Write-Host "Durée du passage : $([int] ((Get-Date) - $debut).TotalSeconds) s"
  if ($fenetre) {
    # L'autre fenêtre écoutait-elle ? Une vraie touche, envoyée d'ici, doit lui parvenir.
    Set-Content "$vu.fin" "oui"
    $fenetre.WaitForExit(20000) | Out-Null
    if (-not $fenetre.HasExited) { Stop-Process -Id $fenetre.Id -Force }
  }
  $texte = (Lire).Substring($avant)
  [IO.File]::WriteAllText((Join-Path $Sortie "journal-$passage.log"), $texte)
  if (Test-Path $pages) { Copy-Item $pages (Join-Path $Sortie "pages-$passage") -Recurse }
  $lignes = $texte -split "`n"
  $lignes | Where-Object { $_ -match "auto \||interface \||panique|WebView2" } | ForEach-Object { Write-Host $_.TrimEnd() }

  $sautees = @($lignes | Where-Object { $_ -match "auto \| NON JOUÉ" })
  $second = @($sautees | Where-Object { $_ -match "second écran" }).Count
  $ailleurs = @($sautees | Where-Object { $_ -notmatch "second écran" })
  $ecrans = [System.Windows.Forms.Screen]::AllScreens.Count
  Voir "$passage : aucun échec" (-not ($lignes | Where-Object { $_ -match "auto \| ÉCHEC" }))
  Voir "$passage : le bilan compte juste" ([bool] ($lignes | Where-Object { $_ -match "auto \| bilan \| \d+ vérifications, 0 en échec, $($sautees.Count) non jouées" }))
  Voir "$passage : le code rendu suit le bilan (rendu : $code)" ($code -eq $(if ($sautees.Count) { 2 } else { 0 }))
  Voir "$passage : le second écran n'est sauté que s'il n'y en a pas" (($second -gt 0) -eq ($ecrans -eq 1))
  Voir "$passage : chaque image de page est écrite" (-not ($lignes | Where-Object { $_ -match "auto \| image .*absente" }) -and @($lignes | Where-Object { $_ -match "auto \| image \|" }).Count -gt 5)
  Voir "$passage : aucune panique" ($texte -notmatch "panique")
  if ($texte -match "interface \|") { Write-Host "::warning::$passage : l'interface a dit une erreur, à lire dans le journal" }
  # Les quatorze, par leur nom, comme dans automatique.rs.
  $touches = @(
    "la page de l'onglet prend le focus", "Ctrl+1 depuis l'onglet : le chat devant", "le chat a le focus",
    "l'onglet recouvert est masqué, sans focus", "Ctrl+2 depuis le chat : l'onglet devant", "Ctrl+Tab depuis l'onglet",
    "Ctrl+Maj+Tab depuis le chat", "Maj+Tab : de la page à la barre", "Tab : de la barre à la page",
    "F5, Ctrl+R, Ctrl+P, F12 : sans effet", "Ctrl+W : l'onglet se ferme", "le chat reste, avec le focus",
    "l'onglet se rouvre par les réglages", "de retour dans la fenêtre, l'onglet retrouve le focus")
  $jouees = @($touches | Where-Object { $texte.Contains("auto | OK | $_") }).Count
  $non = @($touches | Where-Object { $texte.Contains("auto | NON JOUÉ | $_") }).Count
  Write-Host "Touches : $jouees bonnes, $non non jouées, sur $($touches.Count)"
  $attendues = @{ rien = 14; attend = 14; passe = 4; garde = 0 }[$Autre]
  Voir "$passage : $attendues touches bonnes, $(14 - $attendues) non jouées" ($jouees -eq $attendues -and $non -eq 14 - $attendues -and $ailleurs.Count -eq $non)
  # Le contour ne se dessine que si l'app garde le focus : pas quand une autre fenêtre est devant.
  if ($Autre -in "rien", "attend") {
    $contours = @([regex]::Matches($texte, "auto \| contour \| ([^\r\n]+)") | ForEach-Object { $_.Groups[1].Value })
    Voir "$passage : le contour des tuiles choisies est entier ($($contours -join ' ; '))" ($contours.Count -ge 6 -and -not ($contours | Where-Object { $_ -notmatch ": entier" }))
  }
  if (-not $fenetre) { return }
  $recu = @(Get-Content $vu -Encoding utf8)
  Write-Host "L'autre fenêtre a noté : $($recu -join ', ')"
  Voir "$passage : l'autre fenêtre est passée devant" ("devant" -in $recu)
  Voir "$passage : elle a reçu la touche du script, et elle seule" (($recu | Where-Object { $_ -like "touche *" -or $_ -eq "appui" }) -join "," -eq "touche X")
  $dit = @{
    passe = "une autre fenêtre est passée devant"
    attend = "notre fenêtre est devant après \d+ s"
    garde = "aucun clic en 120 secondes : aucune touche ne part"
  }[$Autre]
  Voir "$passage : le journal dit ce qui s'est passé" ($texte -match "auto \| poste \| $dit")
  if ($tenue) {
    Voir "$passage : le journal dit pourquoi l'app a attendu" ($texte -match "auto \| poste \| premier plan : (refusé par Windows|une autre fenêtre l'a gardé)")
    Voir "$passage : la phrase qui demande un clic est affichée" ($texte -notmatch "la phrase ne s'affiche pas")
  }
}
# L'écran d'origine, puis deux échelles courantes.
Parcourir "100"
Write-Host "Écran de 1920 × 1080 : $([Poste]::Taille(1920, 1080)) (0 : fait). $([Poste]::Echelle(125))"
Start-Sleep -Seconds 3
Parcourir "125-attend-un-clic" -Autre attend
Write-Host "$([Poste]::Echelle(150))"
Start-Sleep -Seconds 3
Parcourir "150-autre-fenetre" -Autre passe
Parcourir "150-sans-clic" -Autre garde
Voir "les réglages de la personne n'ont pas bougé" (-not (Test-Path (Join-Path $roaming "integrations.json")) -and -not (Test-Path (Join-Path $roaming "onglets.json")))

Write-Host "=== Ce que l'app a laissé"
Voir "le lien d'Alpaga est intact, l'app n'en a déclaré aucun" ((Lien) -eq $commande -and -not (LienEssai))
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
Voir "le lien d'Alpaga est intact après la désinstallation" ((Lien) -eq $commande)

if (-not $alpaga.HasExited) { Stop-Process -Id $alpaga.Id -Force }
Remove-Item $lien -Recurse -ErrorAction SilentlyContinue
if ($script:echecs) { Write-Host "ÉCHECS : $($script:echecs)"; exit 1 }
Write-Host "Tout est bon."
