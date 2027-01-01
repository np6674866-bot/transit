# Zwei Seiten nebeneinander, und das Mausrad über den Tabs. Aufruf: teilen.ps1 <Ordner mit transit.exe>
param([string]$Ordner)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\hilfen.ps1"
Add-Type 'using System; using System.Runtime.InteropServices; public static class Rad { [DllImport("user32.dll")] static extern void mouse_event(uint f, uint x, uint y, int d, UIntPtr e); public static void Drehen(int um) { mouse_event(0x800, 0, 0, um, UIntPtr.Zero); } }'
$exe = (Resolve-Path "$Ordner\transit.exe").Path
$env:TRANSIT_PROFILE = "$PWD\profil"; $env:TRANSIT_PROTOKOLL = '1'
New-Item -ItemType Directory -Force profil | Out-Null
'{"language":"de","updates":false,"translate":false}' | Set-Content -Encoding ascii profil\settings.json
'{"tabs":["http://localhost:8123/english.html","http://localhost:8123/video.html","http://localhost:8123/"],"active":0,"window":[980,640,false],"split":[0,1,0.5]}' | Set-Content -Encoding ascii profil\session.json
$server = Start-Process python -ArgumentList '-m', 'http.server', '8123', '--bind', '127.0.0.1', '--directory', "`"$PSScriptRoot`"" -PassThru -WindowStyle Hidden
$fehler = @()
function Fenster { @([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Transit$' })[0] }
function Teilung { ((Get-Content profil\session.json -Raw) | ConvertFrom-Json).split -join ' ' }
$p = Start-Process $exe -PassThru -RedirectStandardError protokoll.txt
$uhr = [Diagnostics.Stopwatch]::StartNew(); while (-not ([Rahmen]::Alle() | Where-Object { $_.Titel -match 'lighthouse' }) -and $uhr.ElapsedMilliseconds -lt 60000) { Start-Sleep 1 }
Start-Sleep 4; $a = Fenster; [Rahmen]::Schieben($a.Griff, 0, 0); [Rahmen]::Vorn($a.Griff); Start-Sleep 1; Bild 'beide'
"Titel: $($a.Titel) $($a.Breite)x$($a.Hoehe)"
if ($a.Titel -notmatch 'lighthouse') { $fehler += "Links sollte aktiv sein: $($a.Titel)" }

# In die rechte Seite klicken: Leiste und Titel folgen.
[Maus]::Klick(760, 500); Start-Sleep 1; $t = (Fenster).Titel; "Nach Klick rechts: $t"
if ($t -notmatch 'Videotest') { $fehler += "Leiste folgt der rechten Seite nicht: $t" }
[Maus]::Klick(200, 500); Start-Sleep 1; $t = (Fenster).Titel; "Nach Klick links: $t"
if ($t -notmatch 'lighthouse') { $fehler += "Leiste folgt der linken Seite nicht: $t" }

# Am Spalt ziehen
$mitte = [int]($a.Breite / 2); [Maus]::Ziehen($mitte, 400, ($mitte + 150), 400); Start-Sleep 1; Bild 'gezogen'
# Weit links von der neuen Kante liegt jetzt noch die linke Seite.
[Maus]::Klick(($mitte + 60), 500); Start-Sleep 1; $t = (Fenster).Titel; "Nach dem Ziehen rechts der alten Mitte: $t"
if ($t -notmatch 'lighthouse') { $fehler += 'Der Spalt ließ sich nicht verschieben' }

# Mausrad über den Tabs darf nichts umschalten.
[Windows.Forms.Cursor]::Position = New-Object Drawing.Point 150, 24; Start-Sleep -Milliseconds 300
1..3 | ForEach-Object { [Rad]::Drehen(-120); Start-Sleep -Milliseconds 200 }; Start-Sleep 1; $t = (Fenster).Titel; "Nach dem Mausrad: $t"
if ($t -notmatch 'lighthouse') { $fehler += "Das Mausrad wechselt noch Tabs: $t" }

# Dritter Tab: ganzes Fenster. Danach auflösen und neu teilen.
[Maus]::Klick(560, 24); Start-Sleep 2; Bild 'dritter'
[Maus]::Klick(120, 24); Start-Sleep 2; Bild 'wieder-beide'
[Windows.Forms.SendKeys]::SendWait('^+s'); Start-Sleep 2; Bild 'einzeln'; "Geteilt nach Strg+Umschalt+S: '$(Teilung)'"
if (Teilung) { $fehler += 'Auflösen hat nicht geklappt' }
[Windows.Forms.SendKeys]::SendWait('^+s'); Start-Sleep 3; Bild 'neu-geteilt'; "Neu geteilt: '$(Teilung)'"
if (-not (Teilung)) { $fehler += 'Neu teilen hat nicht geklappt' }
Get-Process transit, python -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
'--- Protokoll'; Get-Content protokoll.txt | Select-Object -Last 60
if ($fehler) { $fehler; exit 1 }
'Geteilte Ansicht: alles in Ordnung.'
