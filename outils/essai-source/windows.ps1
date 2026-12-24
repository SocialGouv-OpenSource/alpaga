# Parcours d'essai de la source (branche jetable) : les gestes que Node ne sait pas faire sous
# Windows. « quitter » est repris d'essai-ouvertures-windows.ps1.
#
# Usage : pwsh windows.ps1 quitter <pid> | photo <fichier.png|.bmp> | droits <fichier> | approuve <certificat> | fenetres toutes
#         | clic "<pid>|<x>|<y>" | touche "<pid>|<agrandir|reduire|reel|x>"
param([Parameter(Mandatory)] [string] $Geste, [Parameter(Mandatory)] [string] $Quoi)
$ErrorActionPreference = "Stop"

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

if ($Geste -in "clic", "touche") {
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class Mains {
  [StructLayout(LayoutKind.Sequential)] struct Point { public int X; public int Y; }
  [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr fenetre);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr fenetre, ref Point point);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint geste, uint x, uint y, uint donnee, UIntPtr plus);
  [DllImport("user32.dll")] static extern void keybd_event(byte touche, byte place, uint geste, UIntPtr plus);
  // Jamais un clic ni une touche ailleurs que dans l'app.
  public static bool Devant(IntPtr fenetre) {
    SetProcessDPIAware();
    for (int essai = 0; essai < 10 && GetForegroundWindow() != fenetre; essai++) { SetForegroundWindow(fenetre); Thread.Sleep(200); }
    return GetForegroundWindow() == fenetre;
  }
  public static void Cliquer(IntPtr fenetre, int x, int y) {
    var point = new Point { X = x, Y = y };
    ClientToScreen(fenetre, ref point);
    SetCursorPos(point.X, point.Y); Thread.Sleep(150);
    mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(80);
    mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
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
  if ($fenetre -eq [IntPtr]::Zero) { Write-Error "l'app n'a pas de fenêtre" }
  if (-not [Mains]::Devant($fenetre)) { Write-Error "l'app ne vient pas devant : rien n'est cliqué ni tapé" }
  if ($Geste -eq "clic") { [Mains]::Cliquer($fenetre, [int] $morceaux[1], [int] $morceaux[2]); exit 0 }
  # Les touches virtuelles de Windows : « + », « - », « 0 », « x ».
  $touche = @{ agrandir = @(0xBB, $true); reduire = @(0xBD, $true); reel = @(0x30, $true); x = @(0x58, $false) }[$morceaux[1]]
  if (-not $touche) { Write-Error "touche inconnue" }
  [Mains]::Frapper([byte] $touche[0], $touche[1])
  exit 0
}

if ($Geste -notin "quitter", "fenetres") { Write-Error "geste inconnu" }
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
if (-not [ArretDeWindows]::Envoyer([int] $Quoi)) { Write-Error "la fenêtre d'événements de l'app est introuvable" }
