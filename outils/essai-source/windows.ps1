# Parcours d'essai de la source (branche jetable) : les gestes que Node ne sait pas faire sous
# Windows. « quitter » est repris d'essai-ouvertures-windows.ps1.
#
# Usage : pwsh windows.ps1 quitter <pid> | photo <fichier.png|.bmp> | droits <fichier> | approuve <certificat> | fenetres toutes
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
