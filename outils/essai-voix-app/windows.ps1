# Parcours d'essai de la source (branche jetable) : les gestes que Node ne sait pas faire sous
# Windows. « quitter » est repris d'essai-ouvertures-windows.ps1.
#
# Usage : pwsh windows.ps1 quitter <pid> | photo <fichier.png|.bmp> | droits <fichier> | approuve <certificat> | fenetres toutes
#         | auposte <nom au trousseau> | temoin <nom au trousseau> | calcul <pid> | tenir <pid> | devant <pid> | clic "<pid>|<x>|<y>" | touche "<pid>|<agrandir|reduire|reel|x>" | fenetre <fichier>
param([Parameter(Mandatory)] [string] $Geste, [Parameter(Mandatory)] [string] $Quoi)
$ErrorActionPreference = "Stop"
try { [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false) } catch { }

# Une seule phrase : `Write-Error` la fait précéder de cinq lignes, et le journal la coupe.
function Faute([string] $Mot) { [Console]::Error.WriteLine($Mot); exit 1 }

# Le temps de calcul, en secondes, depuis leur départ : « l'app|toutes ses pages ».
if ($Geste -eq "calcul") {
  $sien = (Get-Process -Id ([int] $Quoi)).TotalProcessorTime.TotalSeconds
  $pages = 0.0
  Get-Process msedgewebview2 -ErrorAction SilentlyContinue | ForEach-Object { $pages += $_.TotalProcessorTime.TotalSeconds }
  Write-Output ([string]::Format([cultureinfo]::InvariantCulture, "{0:F2}|{1:F2}", $sien, $pages))
  exit 0
}

# À qui l'app a rangé sa clé : « oui » si c'est au poste, « non » sinon. Ni la clé, ni l'entrée ne
# sortent d'ici, même dans une erreur : celles de PowerShell citent ce qu'elles lisent.
# « temoin » range deux fausses entrées sous ce nom, une d'un compte puis une du poste, et dit ce que
# la même lecture en pense : « non|oui » si elle les distingue. Il retire l'entrée après lui.
if ($Geste -eq "auposte" -or $Geste -eq "temoin") {
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Trousseau {
  // Publique : sinon un champ jamais écrit donne un avertissement, qu'Add-Type prend pour une faute.
  [StructLayout(LayoutKind.Sequential)] public struct Element {
    public uint Flags; public uint Type; public IntPtr TargetName; public IntPtr Comment;
    public uint DateBasse; public uint DateHaute;
    public uint Taille; public IntPtr Contenu; public uint Persist;
    public uint Attributs; public IntPtr Attributes; public IntPtr TargetAlias; public IntPtr UserName;
  }
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredReadW(string nom, uint genre, uint rien, out IntPtr element);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredWriteW(ref Element element, uint rien);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredDeleteW(string nom, uint genre, uint rien);
  [DllImport("advapi32.dll")] static extern void CredFree(IntPtr element);
  // Une entrée générique, son contenu en UTF-16 : la forme de `keyring`.
  public static string Lire(string nom) {
    IntPtr ou;
    if (!CredReadW(nom, 1, 0, out ou)) throw new Exception("absente");
    try {
      Element element = (Element) Marshal.PtrToStructure(ou, typeof(Element));
      return Marshal.PtrToStringUni(element.Contenu, (int) element.Taille / 2);
    } finally { CredFree(ou); }
  }
  public static void Ranger(string nom, string contenu) {
    Element element = new Element();
    element.Type = 1; element.Persist = 1; element.Taille = (uint) contenu.Length * 2;
    element.TargetName = Marshal.StringToHGlobalUni(nom);
    element.UserName = Marshal.StringToHGlobalUni("essai");
    element.Contenu = Marshal.StringToHGlobalUni(contenu);
    if (!CredWriteW(ref element, 0)) throw new Exception("refusée");
  }
  public static void Retirer(string nom) { CredDeleteW(nom, 1, 0); }
}
"@
  function AuPoste([string] $Nom) {
    try { $lu = [Trousseau]::Lire($Nom) } catch { Faute "l'entrée du trousseau ne se lit pas" }
    try { $signe = (ConvertFrom-Json -InputObject $lu).signe } catch { Faute "l'entrée du trousseau n'a pas la forme attendue" }
    if ($null -eq $signe) { return "non" }
    $champs = @($signe.PSObject.Properties | ForEach-Object { $_.Name })
    if ($champs.Count -eq 1 -and $champs[0] -eq "poste" -and $signe.poste -is [bool] -and $signe.poste) { return "oui" }
    return "non"
  }
  if ($Geste -eq "auposte") { Write-Output (AuPoste $Quoi); exit 0 }
  $dits = @()
  foreach ($signe in '{"sel":"00","compte":"00"}', '{"poste":true}') {
    try { [Trousseau]::Ranger($Quoi, '{"origine":"https://essai.invalid","cle":"rien","signe":' + $signe + '}') } catch { Faute "l'entrée témoin ne se range pas" }
    $dits += AuPoste $Quoi
  }
  [Trousseau]::Retirer($Quoi)
  Write-Output ($dits -join "|")
  exit 0
}

# Une fenêtre pour éprouver les mains sans l'app (`eprouverLesMains`). Son champ du bas est hors de
# l'écran, comme celui d'une app plus haute que lui. Elle écrit où il est, ce qu'il
# contient, et si elle est devant.
if ($Geste -eq "fenetre") {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Devanture {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr fenetre, StringBuilder nom, int taille);
  [DllImport("user32.dll")] public static extern void mouse_event(uint geste, uint x, uint y, uint donnee, UIntPtr plus);
  [StructLayout(LayoutKind.Sequential)] struct Point { public int X; public int Y; }
  [DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr fenetre, uint quoi);
  /// La souris est-elle, là où elle est arrivée, sur cette fenêtre ?
  public static bool Dessus(IntPtr fenetre) {
    Point point;
    return GetCursorPos(out point) && GetAncestor(WindowFromPoint(point), 2) == fenetre;
  }
  /// « oui » si cette fenêtre est devant ; sinon, la sorte de celle qui y est.
  public static string Qui(IntPtr fenetre) {
    IntPtr devant = GetForegroundWindow();
    if (devant == fenetre) return "oui";
    var nom = new StringBuilder(256); GetClassNameW(devant, nom, 256);
    return devant == IntPtr.Zero ? "aucune" : nom.ToString();
  }
}
"@
  $libre = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $essai = New-Object System.Windows.Forms.Form
  $essai.Text = "Essai des mains"
  $essai.StartPosition = "Manual"
  $essai.Size = New-Object System.Drawing.Size 900, 600
  $essai.Location = New-Object System.Drawing.Point $libre.Left, ($libre.Bottom - 500)
  # Le clavier commence dans l'autre champ : seul le clic l'amène en bas.
  $autre = New-Object System.Windows.Forms.TextBox
  $autre.Dock = "Top"; $autre.TabIndex = 0
  $champ = New-Object System.Windows.Forms.TextBox
  $champ.Dock = "Bottom"; $champ.TabIndex = 1
  $essai.Controls.Add($autre); $essai.Controls.Add($champ)
  $dire = { [IO.File]::WriteAllText($Quoi, "$($champ.Left + 40)|$($champ.Top + 10)|$($champ.Text)|$([Devanture]::Qui($essai.Handle))") }
  # Windows refuse le premier plan à un programme lancé en fond, même s'il le demande. Un vrai clic le
  # donne toujours : dans le vide de la fenêtre, entre ses deux champs. Le temps de l'obtenir, elle
  # passe par-dessus tout. Les gestes sur l'app, plus bas, ne la forcent jamais devant.
  $essai.add_Shown({
    $essai.TopMost = $true
    $vide = $essai.PointToScreen((New-Object System.Drawing.Point 450, 200))
    for ($i = 0; $i -lt 20 -and [Devanture]::Qui($essai.Handle) -ne "oui"; $i++) {
      [System.Windows.Forms.Cursor]::Position = $vide
      # Jamais sur une autre fenêtre, ici non plus.
      if ([Devanture]::Dessus($essai.Handle)) {
        [Devanture]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
        [Devanture]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
      }
      for ($j = 0; $j -lt 10; $j++) { [System.Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 20 }
    }
    $essai.TopMost = $false
    [void] $autre.Focus()
  })
  $essai.add_Shown($dire); $essai.add_Resize($dire); $champ.add_TextChanged($dire)
  [System.Windows.Forms.Application]::Run($essai)
  exit 0
}

if ($Geste -eq "photo") {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $ecran = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = New-Object System.Drawing.Bitmap $ecran.Width, $ecran.Height
  [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($ecran.Location, [System.Drawing.Point]::Empty, $ecran.Size)
  # « .bmp » : pour comparer deux images point par point (`change`, commun.mjs).
  $image.Save($Quoi, $(if ($Quoi -like "*.bmp") { [System.Drawing.Imaging.ImageFormat]::Bmp } else { [System.Drawing.Imaging.ImageFormat]::Png }))
  exit 0
}

if ($Geste -eq "droits") {
  # Une ligne par règle : à qui (en numéro, le même dans toutes les langues), quoi, permis ou refusé.
  foreach ($regle in (Get-Acl -LiteralPath $Quoi).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
    Write-Output "$($regle.IdentityReference.Value)|$($regle.AccessControlType)|$($regle.FileSystemRights)"
  }
  Write-Output "moi|$([Security.Principal.WindowsIdentity]::GetCurrent().User.Value)"
  exit 0
}

if ($Geste -eq "approuve") {
  # Sans chercher de liste de révocation : un certificat fait sur place n'en a pas.
  $chaine = [Security.Cryptography.X509Certificates.X509Chain]::new()
  $chaine.ChainPolicy.RevocationMode = "NoCheck"
  Write-Output $chaine.Build([Security.Cryptography.X509Certificates.X509Certificate2]::new($Quoi))
  exit 0
}

if ($Geste -in "tenir", "clic", "touche", "devant") {
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class Mains {
  [StructLayout(LayoutKind.Sequential)] struct Point { public int X; public int Y; }
  [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr fenetre);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr fenetre, ref Point point);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr fenetre, uint quoi);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr fenetre, out uint pid);
  [StructLayout(LayoutKind.Sequential)] public struct Cadre { public int Gauche; public int Haut; public int Droite; public int Bas; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr fenetre, out Cadre cadre);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr fenetre, IntPtr apres, int x, int y, int large, int haut, uint options);
  /// Le programme de cette fenêtre.
  static uint Programme(IntPtr fenetre) { uint pid = 0; GetWindowThreadProcessId(fenetre, out pid); return pid; }
  public static uint QuiEstDevant() { return Programme(GetForegroundWindow()); }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr fenetre, StringBuilder nom, int taille);
  /// Une fenêtre, en clair : son numéro, sa sorte, sa place.
  static string Dire(IntPtr fenetre) {
    if (fenetre == IntPtr.Zero) return "aucune";
    var nom = new StringBuilder(256); GetClassNameW(fenetre, nom, 256);
    Cadre c; GetWindowRect(fenetre, out c);
    return fenetre.ToInt64() + " " + nom + " " + (c.Droite - c.Gauche) + "x" + (c.Bas - c.Haut) + " en " + c.Gauche + "," + c.Haut;
  }
  public static string Etat(IntPtr fenetre) { return "la sienne " + Dire(fenetre) + " ; devant " + Dire(GetForegroundWindow()); }
  public static void Points() { SetProcessDPIAware(); }
  /// Dans cette place, et pas plus grande qu'elle. Rend sa taille, ou rien si elle déborde encore.
  public static string Tenir(IntPtr fenetre, int x, int y, int large, int haut) {
    Cadre c; GetWindowRect(fenetre, out c);
    SetWindowPos(fenetre, IntPtr.Zero, x, y, Math.Min(large, c.Droite - c.Gauche), Math.Min(haut, c.Bas - c.Haut), 0x0014);
    Thread.Sleep(300);
    GetWindowRect(fenetre, out c);
    if (c.Gauche < x || c.Haut < y || c.Droite > x + large || c.Bas > y + haut) return "";
    return (c.Droite - c.Gauche) + " x " + (c.Bas - c.Haut);
  }
  [DllImport("user32.dll")] static extern void mouse_event(uint geste, uint x, uint y, uint donnee, UIntPtr plus);
  [DllImport("user32.dll")] static extern void keybd_event(byte touche, byte place, uint geste, UIntPtr plus);
  // Jamais un clic ni une touche ailleurs que dans l'app.
  public static bool Devant(IntPtr fenetre) {
    SetProcessDPIAware();
    for (int essai = 0; essai < 10 && GetForegroundWindow() != fenetre; essai++) { SetForegroundWindow(fenetre); Thread.Sleep(200); }
    return GetForegroundWindow() == fenetre;
  }
  // Rend le programme qui recevrait le clic à sa place ; zéro si le clic est parti dans l'app.
  // Hors de l'écran, Windows dit quand même « l'app », mais ramène la souris au bord, sur la barre des
  // tâches : on regarde donc où elle est vraiment arrivée.
  public static long Cliquer(IntPtr fenetre, int x, int y) {
    var point = new Point { X = x, Y = y };
    ClientToScreen(fenetre, ref point);
    SetCursorPos(point.X, point.Y); Thread.Sleep(150);
    Point arrivee; GetCursorPos(out arrivee);
    if (arrivee.X != point.X || arrivee.Y != point.Y) return -1;
    IntPtr dessous = WindowFromPoint(point);
    if (GetAncestor(dessous, 2) != fenetre) return Programme(dessous);
    mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(80);
    mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
    return 0;
  }
  public static void Frapper(byte touche, bool ctrl) {
    if (ctrl) keybd_event(0x11, 0, 0, UIntPtr.Zero);
    keybd_event(touche, 0, 0, UIntPtr.Zero); Thread.Sleep(50);
    keybd_event(touche, 0, 2, UIntPtr.Zero);
    if (ctrl) keybd_event(0x11, 0, 2, UIntPtr.Zero);
  }
}
"@
  $morceaux = $Quoi.Split("|")
  $fenetre = (Get-Process -Id ([int] $morceaux[0])).MainWindowHandle
  if ($fenetre -eq [IntPtr]::Zero) { Faute "l'app n'a pas de fenêtre" }
  function Nommer($numero) { (Get-Process -Id $numero -ErrorAction SilentlyContinue).ProcessName }
  # Sans rien toucher : pour savoir quel geste a fait perdre le premier plan.
  if ($Geste -eq "devant") {
    [Mains]::Points()
    Write-Output "$([Mains]::Etat($fenetre)), à « $(Nommer ([Mains]::QuiEstDevant())) »"
    exit 0
  }
  if ($Geste -eq "tenir") {
    [Mains]::Points()
    Add-Type -AssemblyName System.Windows.Forms
    $libre = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    $tenue = [Mains]::Tenir($fenetre, $libre.Left, $libre.Top, $libre.Width, $libre.Height)
    if (-not $tenue) { Faute "la fenêtre ne tient pas dans la place libre de l'écran ($($libre.Width) x $($libre.Height))" }
    Write-Output "$tenue, dans $($libre.Width) x $($libre.Height)"
    exit 0
  }
  if (-not [Mains]::Devant($fenetre)) { Faute "l'app ne vient pas devant, « $(Nommer ([Mains]::QuiEstDevant())) » y est : rien n'est cliqué ni tapé" }
  if ($Geste -eq "clic") {
    $autre = [Mains]::Cliquer($fenetre, [int] $morceaux[1], [int] $morceaux[2])
    if ($autre -eq -1) { Faute "le point est hors de l'app, et hors de l'écran : rien n'est cliqué" }
    if ($autre -ne 0) { Faute "le point est hors de l'app, sur « $(Nommer $autre) » : rien n'est cliqué" }
    exit 0
  }
  # Les touches virtuelles de Windows : « + », « - », « 0 », « x ».
  $touche = @{ agrandir = @(0xBB, $true); reduire = @(0xBD, $true); reel = @(0x30, $true); x = @(0x58, $false) }[$morceaux[1]]
  if (-not $touche) { Faute "touche inconnue" }
  [Mains]::Frapper([byte] $touche[0], $touche[1])
  exit 0
}

if ($Geste -notin "quitter", "fenetres") { Faute "geste inconnu" }
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class ArretDeWindows {
  delegate bool Visite(IntPtr fenetre, IntPtr rien);
  [DllImport("user32.dll")] static extern bool EnumWindows(Visite visite, IntPtr rien);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr fenetre, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr fenetre, StringBuilder nom, int taille);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SendMessageTimeoutW(IntPtr fenetre, uint message, IntPtr w, IntPtr l, uint options, uint delai, out IntPtr resultat);
  // La fenêtre d'événements de l'app reçoit WM_ENDSESSION, comme à l'arrêt de Windows.
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr fenetre);
  public static System.Collections.Generic.List<string> Visibles() {
    var vues = new System.Collections.Generic.List<string>();
    EnumWindows((fenetre, rien) => {
      uint sien; GetWindowThreadProcessId(fenetre, out sien);
      if (IsWindowVisible(fenetre)) vues.Add(fenetre.ToInt64() + "|" + sien);
      return true;
    }, IntPtr.Zero);
    return vues;
  }
  public static bool Envoyer(int pid) {
    bool envoye = false;
    EnumWindows((fenetre, rien) => {
      uint sien; GetWindowThreadProcessId(fenetre, out sien);
      var nom = new StringBuilder(256); GetClassNameW(fenetre, nom, 256);
      if (sien == pid && nom.ToString() == "Tao Thread Event Target") {
        IntPtr resultat;
        SendMessageTimeoutW(fenetre, 0x0016, (IntPtr)1, IntPtr.Zero, 0, 15000, out resultat);
        envoye = true;
        return false;
      }
      return true;
    }, IntPtr.Zero);
    return envoye;
  }
}
"@
if ($Geste -eq "fenetres") {
  foreach ($vue in [ArretDeWindows]::Visibles()) {
    $numero, $sien = $vue.Split("|")
    Write-Output "$numero|$((Get-Process -Id $sien -ErrorAction SilentlyContinue).ProcessName)"
  }
  exit 0
}
if (-not [ArretDeWindows]::Envoyer([int] $Quoi)) { Faute "la fenêtre d'événements de l'app est introuvable" }
