# Dit chaque ligne de phrases.txt dans un fichier WAV (mono, 16 kHz, 16 bits), avec la voix de
# synthèse de Windows : ni micro, ni haut-parleur. Une voix française est prise s'il y en a une.
# Pour Windows PowerShell 5.1 (`shell: powershell`), qui a System.Speech. Ce fichier garde sa
# marque d'ordre des octets : sans elle, 5.1 lirait mal les accents.
#
# Usage : dire.ps1 phrases.txt dossier-de-sortie
param(
  [Parameter(Mandatory)] [string] $Phrases,
  [Parameter(Mandatory)] [string] $Sortie
)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
function Echec([string] $raison) { Write-Host "ÉCHEC : $raison"; exit 1 }
function Dire([string] $ligne) {
  Write-Host $ligne
  if ($env:GITHUB_STEP_SUMMARY) {
    [IO.File]::AppendAllText($env:GITHUB_STEP_SUMMARY, "$ligne`n", (New-Object System.Text.UTF8Encoding $false))
  }
}

Add-Type -AssemblyName System.Speech
New-Item -ItemType Directory -Force -Path $Sortie | Out-Null
$Sortie = (Resolve-Path $Sortie).Path
$voix = New-Object System.Speech.Synthesis.SpeechSynthesizer
$presentes = @($voix.GetInstalledVoices() | Where-Object { $_.Enabled } | ForEach-Object { $_.VoiceInfo })
$voix.Dispose()
if ($presentes.Count -eq 0) { Echec "aucune voix de synthèse sur cette machine" }
$choisie = @($presentes | Where-Object { $_.Culture.Name -like "fr*" }) + $presentes | Select-Object -First 1
Dire "Voix de synthèse : $($choisie.Name) ($($choisie.Culture.Name)), parmi $($presentes.Count)."
if ($choisie.Culture.Name -notlike "fr*") {
  Dire "Pas de voix française : les phrases sont dites avec un accent étranger, et le texte rendu peut être faux ou d'une autre longueur."
}

$forme = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(
  16000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
$rang = 0
foreach ($phrase in Get-Content -Encoding UTF8 $Phrases | Where-Object { $_.Trim() }) {
  $rang++
  $fichier = Join-Path $Sortie "$rang.wav"
  $lecteur = New-Object System.Speech.Synthesis.SpeechSynthesizer
  $lecteur.SelectVoice($choisie.Name)
  $lecteur.SetOutputToWaveFile($fichier, $forme)
  $lecteur.Speak($phrase)
  $lecteur.Dispose() # ferme le fichier
  # Un son vide ou muet rendrait des délais nuls : l'essai s'arrête ici, avant de compiler.
  # Le banc relit ensuite le fichier plus sévèrement (format, durée).
  $octets = [IO.File]::ReadAllBytes($fichier)
  $secondes = ($octets.Length - 46) / 32000
  if ($secondes -lt 0.3) { Echec "le son $rang est vide ($($octets.Length) octets)" }
  $fort = 0
  for ($i = 46; $i + 1 -lt $octets.Length; $i += 2) {
    $valeur = [Math]::Abs([int][BitConverter]::ToInt16($octets, $i))
    if ($valeur -gt $fort) { $fort = $valeur }
  }
  if ($fort -lt 1000) { Echec "le son $rang est muet (au plus $fort sur 32768)" }
  Dire ("- Phrase {0}, {1:N2} s : {2}" -f $rang, $secondes, $phrase)
}
if ($rang -eq 0) { Echec "aucune phrase dans $Phrases" }
