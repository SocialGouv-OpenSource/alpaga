# Ce que Windows dit de la session, lu comme le fait `coque/presence.rs` : « état|verrou ».
# 0|1 : à l'écran et ouverte. Autre chose : la coque couperait le micro au bout d'une seconde.
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class LaSession {
  [DllImport("wtsapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool WTSQuerySessionInformationW(IntPtr poste, int session, int quoi, out IntPtr lu, out int taille);
  public static string Dire() {
    IntPtr lu; int taille;
    if (!WTSQuerySessionInformationW(IntPtr.Zero, -1, 25, out lu, out taille)) return "illisible, erreur " + Marshal.GetLastWin32Error();
    return "niveau " + Marshal.ReadInt32(lu, 0) + ", " + Marshal.ReadInt32(lu, 12) + "|" + Marshal.ReadInt32(lu, 16);
  }
}
"@
Write-Output "session : $([LaSession]::Dire()) ; services Bureau à distance : $((Get-Service TermService).Status)"
