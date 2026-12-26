# Version d'essai des onglets (branche jetable) : une autre fenêtre, qui passe devant l'app pendant
# ses touches et note ce qu'elle reçoit. Lancée par outils/essai-onglets-windows.ps1.
#
# <notes> existe : elle est prête. <notes>.devant : elle passe devant. <notes>.garde : elle y revient
# chaque fois qu'on l'en écarte, tant que ce fichier est là. <notes>.fin : elle se tape une touche X,
# pour montrer qu'elle écoutait bien, puis se ferme.
param([Parameter(Mandatory)] [string] $Notes)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Intruse {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
  public static bool EstDevant(IntPtr h) { return GetForegroundWindow() == h; }
  // Sans simuler de touche : elles fausseraient la preuve.
  public static bool Devant(IntPtr h) {
    uint autre = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero), ici = GetCurrentThreadId();
    bool lie = autre != 0 && autre != ici && AttachThreadInput(ici, autre, true);
    SetForegroundWindow(h);
    if (lie) AttachThreadInput(ici, autre, false);
    return GetForegroundWindow() == h;
  }
}
"@
function Noter([string] $quoi) { Add-Content $Notes $quoi -Encoding utf8 }
$fenetre = New-Object System.Windows.Forms.Form -Property @{ Text = "Une autre app"; Width = 420; Height = 200; TopMost = $true; KeyPreview = $true; ShowInTaskbar = $true }
# Tab et les flèches n'arrivent pas à KeyDown sans cela : un champ de texte les laisse passer.
$champ = New-Object System.Windows.Forms.TextBox -Property @{ Multiline = $true; AcceptsTab = $true; Dock = "Fill" }
$fenetre.Controls.Add($champ)
$etat = @{ devant = $false; fin = $false }
# Dès qu'elle est devant : avant, c'est le script qui place les fenêtres.
$fenetre.Add_KeyDown({ param($s, $e) if ($etat.devant) { Noter "touche $($e.KeyCode)" } })
# Un appui ou un clic, sur elle ou sur son champ.
$fenetre.Add_MouseDown({ if ($etat.devant) { Noter "appui" } })
$champ.Add_MouseDown({ if ($etat.devant) { Noter "appui" } })
$montre = New-Object System.Windows.Forms.Timer -Property @{ Interval = 150 }
$montre.Add_Tick({
  if (-not $etat.devant -and (Test-Path "$Notes.devant")) {
    $fenetre.WindowState = "Normal"
    $fenetre.Activate()
    if ([Intruse]::Devant($fenetre.Handle)) { $etat.devant = $true; $champ.Focus() | Out-Null; Noter "devant" }
  }
  if ($etat.devant -and -not $etat.fin -and (Test-Path "$Notes.garde") -and -not [Intruse]::EstDevant($fenetre.Handle)) {
    if ([Intruse]::Devant($fenetre.Handle)) { $champ.Focus() | Out-Null; Noter "reprise" }
  }
  if (-not $etat.fin -and (Test-Path "$Notes.fin")) {
    $etat.fin = $true
    [Intruse]::Devant($fenetre.Handle) | Out-Null
    $champ.Focus() | Out-Null
    [System.Windows.Forms.SendKeys]::SendWait("x")
    $arret = New-Object System.Windows.Forms.Timer -Property @{ Interval = 1000 }
    $arret.Add_Tick({ $fenetre.Close() })
    $arret.Start()
  }
})
$fenetre.Add_Shown({ $fenetre.WindowState = "Minimized"; Noter "prête"; $montre.Start() })
[System.Windows.Forms.Application]::Run($fenetre)
