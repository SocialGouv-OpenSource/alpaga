# Essai du mur au lancement (branche jetable) : ce que Windows montre, et les trois seuls gestes.
#
# Usage : pwsh fenetre.ps1 etat <pid> | echap <pid> | clic <pid> <x> <y> | quitter <pid>
# « clic » : en points, depuis le coin de l'intérieur de la fenêtre.
# « etat » ne touche à rien. « 0 » pour le pid : l'écran avant l'app.
param([Parameter(Mandatory)] [ValidateSet("etat", "echap", "clic", "quitter")] [string] $Geste, [Parameter(Mandatory)] [int] $Numero, [int] $X = 0, [int] $Y = 0)
$ErrorActionPreference = "Stop"
try { [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false) } catch { }
function Faute([string] $Mot) { [Console]::Error.WriteLine($Mot); exit 1 }

Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class Ecran {
  [StructLayout(LayoutKind.Sequential)] public struct Point { public int X; public int Y; }
  [StructLayout(LayoutKind.Sequential)] public struct Cadre { public int Gauche; public int Haut; public int Droite; public int Bas; }
  [StructLayout(LayoutKind.Sequential)] struct Moniteur { public int Taille; public Cadre Entier; public Cadre Libre; public uint Options; }
  delegate bool Visite(IntPtr fenetre, IntPtr rien);
  [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] static extern bool EnumWindows(Visite visite, IntPtr rien);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr fenetre);
  [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr fenetre, int quoi);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr fenetre);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr fenetre, out uint pid);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr fenetre, out Cadre cadre);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr fenetre, uint quoi);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr fenetre, uint sinon);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr moniteur, ref Moniteur lu);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string sorte, string titre);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr fenetre, StringBuilder nom, int taille);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr fenetre, ref Point point);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr fenetre);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint geste, uint x, uint y, uint plus, UIntPtr rien);
  [DllImport("user32.dll")] static extern void keybd_event(byte touche, byte place, uint geste, UIntPtr plus);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SendMessageTimeoutW(IntPtr fenetre, uint message, IntPtr w, IntPtr l, uint options, uint delai, out IntPtr resultat);

  public static void Points() { SetProcessDPIAware(); }
  static uint Programme(IntPtr fenetre) { uint pid = 0; GetWindowThreadProcessId(fenetre, out pid); return pid; }
  static string Sorte(IntPtr fenetre) { var nom = new StringBuilder(256); GetClassNameW(fenetre, nom, 256); return nom.ToString(); }
  static int[] Quatre(Cadre c) { return new[] { c.Gauche, c.Haut, c.Droite, c.Bas }; }

  const string Evenements = "Tao Thread Event Target";

  /// Une fenêtre que personne ne voit ni ne touche, et que Windows dit pourtant visible : jamais active,
  /// traversée par la souris, en couches sans contenu, hors de la barre des tâches. L'app en a au moins
  /// deux : celle des événements (tao), et celle du greffon « une seule instance ».
  const int Fantome = 0x08000000 | 0x00080000 | 0x20 | 0x80;
  static bool SeVoit(IntPtr fenetre) { return IsWindowVisible(fenetre) && (GetWindowLongW(fenetre, -20) & Fantome) != Fantome; }

  /// Toutes les fenêtres de ce programme : de quoi expliquer un relevé inattendu.
  static string[] Toutes(uint pid) {
    var liste = new List<string>();
    EnumWindows((fenetre, rien) => {
      Cadre c;
      if (Programme(fenetre) == pid && GetWindowRect(fenetre, out c))
        liste.Add(Sorte(fenetre) + " " + (c.Droite - c.Gauche) + "x" + (c.Bas - c.Haut) + (SeVoit(fenetre) ? " se voit" : IsWindowVisible(fenetre) ? " fantôme" : " cachée"));
      return true;
    }, IntPtr.Zero);
    return liste.ToArray();
  }

  /// La plus grande fenêtre visible de ce programme : la sienne, pas celles, minuscules, de ses outils.
  static IntPtr Sienne(uint pid) {
    IntPtr trouvee = IntPtr.Zero; long aire = 0;
    EnumWindows((fenetre, rien) => {
      Cadre c;
      if (Programme(fenetre) == pid && SeVoit(fenetre) && GetWindowRect(fenetre, out c)) {
        long sien = (long) (c.Droite - c.Gauche) * (c.Bas - c.Haut);
        if (sien > aire) { aire = sien; trouvee = fenetre; }
      }
      return true;
    }, IntPtr.Zero);
    return trouvee;
  }

  public static Dictionary<string, object> Etat(uint pid) {
    var dit = new Dictionary<string, object>();
    IntPtr sienne = pid == 0 ? IntPtr.Zero : Sienne(pid);
    dit["visible"] = sienne != IntPtr.Zero && !IsIconic(sienne);
    IntPtr devant = GetForegroundWindow();
    dit["devant"] = sienne != IntPtr.Zero && devant == sienne;
    dit["quiDevant"] = devant == IntPtr.Zero ? "aucune" : Sorte(devant);
    // Cachée, l'app a-t-elle quand même le premier plan, donc le clavier ?
    dit["devantCachee"] = pid != 0 && devant != IntPtr.Zero && Programme(devant) == pid && !IsWindowVisible(devant);
    if (pid != 0) dit["fenetres"] = Toutes(pid);
    if (sienne != IntPtr.Zero) {
      Cadre c; GetWindowRect(sienne, out c);
      dit["cadre"] = Quatre(c);
    }
    var ecran = new Moniteur(); ecran.Taille = Marshal.SizeOf(typeof(Moniteur));
    if (GetMonitorInfoW(MonitorFromWindow(sienne, 1), ref ecran)) dit["ecran"] = Quatre(ecran.Entier);
    // La barre des tâches : à qui sont trois de ses points ? « app », « barre », ou autre chose.
    IntPtr barre = FindWindowW("Shell_TrayWnd", null);
    if (barre != IntPtr.Zero && IsWindowVisible(barre)) {
      Cadre b; GetWindowRect(barre, out b);
      dit["barre"] = Quatre(b);
      var points = new List<string>();
      foreach (int part in new[] { 1, 5, 9 }) {
        var point = new Point { X = b.Gauche + (b.Droite - b.Gauche) * part / 10, Y = (b.Haut + b.Bas) / 2 };
        IntPtr dessus = GetAncestor(WindowFromPoint(point), 2);
        points.Add(dessus == IntPtr.Zero ? "rien" : dessus == sienne ? "app" : dessus == barre ? "barre" : Sorte(dessus));
      }
      dit["dessus"] = points.ToArray();
    }
    return dit;
  }

  /// Échap, au clavier. Rien n'est ramené devant, rien n'est cliqué : si l'app n'y est pas, rien ne part.
  public static bool Echap(uint pid) {
    IntPtr sienne = Sienne(pid);
    if (sienne == IntPtr.Zero || GetForegroundWindow() != sienne) return false;
    keybd_event(0x1B, 0, 0, UIntPtr.Zero); Thread.Sleep(50);
    keybd_event(0x1B, 0, 2, UIntPtr.Zero);
    return true;
  }

  /// Un clic dans l'app, là où elle est vraiment sous la souris.
  public static bool Clic(uint pid, int x, int y) {
    IntPtr sienne = Sienne(pid);
    if (sienne == IntPtr.Zero) return false;
    double echelle = GetDpiForWindow(sienne) / 96.0;
    var point = new Point { X = (int) (x * echelle), Y = (int) (y * echelle) };
    if (!ClientToScreen(sienne, ref point) || GetAncestor(WindowFromPoint(point), 2) != sienne) return false;
    SetCursorPos(point.X, point.Y); Thread.Sleep(200);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(50);
    mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    return true;
  }

  /// Comme à la fermeture de Windows : l'app se ferme proprement, sans compter une ouverture mal finie.
  public static bool Quitter(uint pid) {
    bool envoye = false;
    EnumWindows((fenetre, rien) => {
      if (Programme(fenetre) != pid || Sorte(fenetre) != Evenements) return true;
      IntPtr resultat;
      SendMessageTimeoutW(fenetre, 0x0016, (IntPtr) 1, IntPtr.Zero, 0, 15000, out resultat);
      envoye = true;
      return false;
    }, IntPtr.Zero);
    return envoye;
  }
}
"@
[Ecran]::Points()
if ($Geste -eq "etat") { Write-Output (ConvertTo-Json -Compress -InputObject ([Ecran]::Etat($Numero))); exit 0 }
if ($Geste -eq "echap" -and -not [Ecran]::Echap($Numero)) { Faute "l'app n'est pas devant : la touche n'est pas partie" }
if ($Geste -eq "clic" -and -not [Ecran]::Clic($Numero, $X, $Y)) { Faute "l'app n'est pas sous la souris : rien n'est cliqué" }
if ($Geste -eq "quitter" -and -not [Ecran]::Quitter($Numero)) { Faute "la fenêtre d'événements de l'app est introuvable" }
