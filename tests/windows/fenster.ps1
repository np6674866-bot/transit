# Mehrere Fenster und Websites als Apps. Aufruf: fenster.ps1 <Ordner mit transit.exe>
# Nur für Wegwerf-Rechner: Transit wird dabei installiert.
param([string]$Ordner)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\hilfen.ps1"
$exe = (Resolve-Path "$Ordner\transit.exe").Path
$env:TRANSIT_PROFILE = "$PWD\profil"; $env:TRANSIT_PROTOKOLL = '1'
New-Item -ItemType Directory -Force profil | Out-Null
'{"language":"de","updates":false,"translate":false}' | Set-Content -Encoding ascii profil\settings.json
'{"tabs":["http://localhost:8123/english.html","http://localhost:8123/video.html","https://www.youtube.com/"],"active":1,"window":[900,700,false]}' | Set-Content -Encoding ascii profil\session.json
$server = Start-Process python -ArgumentList '-m', 'http.server', '8123', '--bind', '127.0.0.1', '--directory', "`"$PSScriptRoot`"" -PassThru -WindowStyle Hidden
$fehler = @()
function Wins { @([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Transit$|YouTube|history|Videotest' }) }

$p = Start-Process $exe -PassThru -RedirectStandardError protokoll.txt
Start-Sleep 22; $w = Wins; Bild 'eins'
if ($w.Count -ne 1) { throw "Erwartet ein Fenster, nicht $($w.Count)" }

# Den Tab mit dem laufenden Video herausziehen.
$a = $w[0]
[Maus]::Ziehen($a.X + 336, $a.Y + 22, $a.X + 260, $a.Y + 330); Start-Sleep 3; Bild 'zwei'
$w = Wins; "Nach dem Herausziehen: $(($w | ForEach-Object { "$($_.Titel) @$($_.X),$($_.Y)" }) -join ' | ')"
if ($w.Count -ne 2) { $fehler += 'Herausziehen ergab kein zweites Fenster' }
else {
  $neu = $w | Where-Object { $_.Titel -match '^Videotest' }; $alt = $w | Where-Object { $_.Titel -notmatch '^Videotest' }
  # Und wieder auf die Leiste des ersten Fensters fallen lassen.
  [Rahmen]::Schieben($alt.Griff, 0, 0); [Rahmen]::Schieben($neu.Griff, 100, 130); [Rahmen]::Vorn($neu.Griff); Start-Sleep 1
  [Maus]::Ziehen(180, 152, 560, 20); Start-Sleep 3; Bild 'wieder-eins'
  if ((Wins).Count -ne 1) { $fehler += 'Zurückschieben hat nicht geklappt' }
}

# YouTube als App ablegen: zweiter Tab, Menü, Eintrag, Enter.
$a = (Wins)[0]; [Rahmen]::Schieben($a.Griff, 0, 0); [Rahmen]::Vorn($a.Griff); Start-Sleep 1
[Maus]::Klick(330, 24); Start-Sleep 8; Bild 'youtube'
[Maus]::Klick(884, 63); Start-Sleep 2; Bild 'menue'
[Maus]::Klick(665, 594); Start-Sleep 6; Bild 'ablegen'
[Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 14; Bild 'app'
$apps = Get-Content profil\apps.json -Raw -ErrorAction SilentlyContinue; "Apps: $apps"
$liste = @($apps | ConvertFrom-Json)
if ($liste.Count -ne 1 -or $liste[0].links.Count -ne 2) { $fehler += 'App oder Verknüpfungen fehlen' }
else {
  foreach ($l in $liste[0].links) { $s = (New-Object -ComObject WScript.Shell).CreateShortcut($l); "$l -> $($s.TargetPath) $($s.Arguments) [$($s.IconLocation)]"; if (-not (Test-Path $s.TargetPath)) { $fehler += 'Verknüpfung zeigt ins Leere' } }
  # Transit ganz beenden; dann darf die Verknüpfung nur das Fenster der App öffnen.
  Stop-Process $p; Start-Sleep 4
  Start-Process $liste[0].links[0]; Start-Sleep 15; Bild 'nur-app'
  $w = Wins; "Nur über die Verknüpfung: $(($w | ForEach-Object { $_.Titel }) -join ' | ')"
  if ($w.Count -ne 1 -or $w[0].Titel -match 'Transit$') { $fehler += 'Verknüpfung öffnet nicht nur die App' }
  if ((Get-Content profil\session.json -Raw) -notmatch 'english') { $fehler += 'Die Browser-Sitzung ging verloren' }
  Start-Process "$env:LOCALAPPDATA\Programs\Transit\transit.exe"; Start-Sleep 10; Bild 'beides'
  if ((Wins).Count -ne 2) { $fehler += 'Browser öffnet sich nicht neben der App' }
}
Get-Process transit, python -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
'--- Protokoll'; Get-Content protokoll.txt | Select-Object -Last 90
$zahl = [regex]::Matches((Get-Content protokoll.txt -Raw), 'started 2\b').Count
if ($zahl -ne 1) { $fehler += "Das Video wurde beim Umziehen neu geladen ($zahl)" }
if ($fehler) { $fehler; exit 1 }
'Fenster und Apps: alles in Ordnung.'
