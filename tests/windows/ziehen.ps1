# Tabs herausziehen und wieder hinein, alles mit gedrückter Maustaste. Aufruf: ziehen.ps1 <Ordner mit transit.exe>
param([string]$Ordner)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\hilfen.ps1"
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Hand {
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  static int ax, ay;
  public static void Auf(int x, int y) { SetCursorPos(x, y); ax = x; ay = y; Thread.Sleep(200); }
  public static void Runter() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(120); }
  public static void Hoch() { mouse_event(4, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(60); }
  public static void Nach(int x, int y, int schritte) {
    int sx = ax, sy = ay; for (int i = 1; i <= schritte; i++) { int nx = sx + (x - sx) * i / schritte, ny = sy + (y - sy) * i / schritte; mouse_event(1, nx - ax, ny - ay, 0, UIntPtr.Zero); SetCursorPos(nx, ny); ax = nx; ay = ny; Thread.Sleep(16); }
  }
}
'@
$exe = (Resolve-Path "$Ordner\transit.exe").Path
$env:TRANSIT_PROFILE = "$PWD\profil"; $env:TRANSIT_PROTOKOLL = '1'
New-Item -ItemType Directory -Force profil | Out-Null
'{"language":"de","updates":false,"translate":false}' | Set-Content -Encoding ascii profil\settings.json
'{"tabs":["http://localhost:8123/english.html","http://localhost:8123/video.html","http://localhost:8123/"],"active":1,"window":[900,560,false]}' | Set-Content -Encoding ascii profil\session.json
$server = Start-Process python -ArgumentList '-m', 'http.server', '8123', '--bind', '127.0.0.1', '--directory', "`"$PSScriptRoot`"" -PassThru -WindowStyle Hidden
$fehler = @()
function Wins { @([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Transit$' }) }
function Zahl($soll, $wo) { $n = (Wins).Count; "$wo`: $n Fenster ($((Wins | ForEach-Object { $_.Titel }) -join ' | '))"; if ($n -ne $soll) { $script:fehler += "$wo`: $n statt $soll Fenster" } }
function Reihe { ((Get-Content profil\session.json -Raw) | ConvertFrom-Json).tabs -replace '.*/', '' -join ',' }
$p = Start-Process $exe -PassThru -RedirectStandardError protokoll.txt
$uhr = [Diagnostics.Stopwatch]::StartNew(); while (-not ([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Videotest' }) -and $uhr.ElapsedMilliseconds -lt 60000) { Start-Sleep 1 }
Start-Sleep 4; $a = (Wins)[0]; [Rahmen]::Schieben($a.Griff, 0, 0); [Rahmen]::Vorn($a.Griff); Start-Sleep 1
$null = Zahl 1 'Start'

# Zweiten Tab greifen, in der Leiste bewegen, dann nach unten heraus.
[Hand]::Auf(330, 24); [Hand]::Runter(); [Hand]::Nach(350, 26, 6); Start-Sleep -Milliseconds 700
$uhr = [Diagnostics.Stopwatch]::StartNew(); [Hand]::Nach(380, 120, 8)
while ((Wins).Count -lt 2 -and $uhr.ElapsedMilliseconds -lt 5000) { [Hand]::Nach(380, 124, 1); [Hand]::Nach(380, 120, 1) }
"Neues Fenster nach $($uhr.ElapsedMilliseconds) ms seit dem Verlassen der Leiste"
if ($uhr.ElapsedMilliseconds -gt 900) { $fehler += 'Das Fenster erscheint zu langsam' }
Bild 'heraus'; [Hand]::Nach(480, 260, 25); Start-Sleep -Milliseconds 400; Zahl 2 'Herausgezogen, Taste gedrückt'; Bild 'folgt'
$neu = Wins | Where-Object { $_.Titel -match '^Videotest' }; "Neues Fenster bei $($neu.X),$($neu.Y)"
if ([Math]::Abs($neu.X - 362) -gt 40 -or [Math]::Abs($neu.Y - 238) -gt 40) { $fehler += 'Das Fenster hängt nicht am Mauszeiger' }

# Ohne loszulassen zurück auf die Leiste: Der Tab rutscht sofort hinein und lässt sich weiter schieben.
[Hand]::Nach(560, 24, 30); Start-Sleep -Milliseconds 500; Zahl 1 'Zurück auf der Leiste, Taste noch gedrückt'; Bild 'hinein'
[Hand]::Nach(120, 26, 30); Start-Sleep -Milliseconds 400; Bild 'geschoben'
# Noch einmal heraus und wieder hinein, alles in einem Zug.
[Hand]::Nach(300, 200, 20); Start-Sleep -Milliseconds 500; Zahl 2 'Zum zweiten Mal draußen'; Bild 'zweitens'
[Hand]::Nach(700, 24, 30); Start-Sleep -Milliseconds 500; [Hand]::Hoch(); Start-Sleep 1; Zahl 1 'Losgelassen in der Leiste'; Bild 'fertig'
"Reihenfolge: $(Reihe)"; if ((Reihe) -ne 'english.html,,video.html') { $fehler += "Falsche Reihenfolge: $(Reihe)" }

# An den linken Rand ziehen: Das Fenster nimmt die halbe Fläche ein. Danach wieder hinein.
[Hand]::Auf(560, 24); [Hand]::Runter(); [Hand]::Nach(500, 300, 20); [Hand]::Nach(0, 320, 25); Start-Sleep -Milliseconds 400; [Hand]::Hoch(); Start-Sleep 1; Zahl 2 'Am linken Rand'; Bild 'rand'
$neu = Wins | Where-Object { $_.Titel -match '^Videotest' }; "Am Rand: $($neu.X),$($neu.Y) $($neu.Breite)x$($neu.Hoehe)"; if ([Math]::Abs($neu.Breite - 526) -gt 20 -or $neu.Hoehe -lt 680) { $fehler += 'Einrasten am Rand klappt nicht' }
$alt = Wins | Where-Object { $_.Titel -notmatch '^Videotest' }; [Rahmen]::Schieben($alt.Griff, 120, 200); [Rahmen]::Vorn($alt.Griff); [Rahmen]::Vorn($neu.Griff); Start-Sleep 1
$alt = Wins | Where-Object { $_.Titel -notmatch '^Videotest' }; [Hand]::Auf(110, 24); [Hand]::Runter(); [Hand]::Nach(300, 120, 15); [Hand]::Nach(($alt.X + 560), ($alt.Y + 24), 30); Start-Sleep -Milliseconds 400; [Hand]::Hoch(); Start-Sleep 1; Zahl 1 'Vom Rand zurück'; Bild 'vom-rand'
$a = (Wins)[0]; [Rahmen]::Schieben($a.Griff, 0, 0); Start-Sleep 1

# Heraus und draußen loslassen, danach am Tab zurückholen.
[Hand]::Auf(560, 24); [Hand]::Runter(); [Hand]::Nach(560, 330, 30); Start-Sleep -Milliseconds 300; [Hand]::Hoch(); Start-Sleep 1; Zahl 2 'Draußen losgelassen'; Bild 'zwei'
$neu = Wins | Where-Object { $_.Titel -match '^Videotest' }
[Hand]::Auf(($neu.X + 110), ($neu.Y + 24)); [Hand]::Runter(); [Hand]::Nach(200, 24, 40); Start-Sleep -Milliseconds 400; [Hand]::Hoch(); Start-Sleep 1; Zahl 1 'Am Tab zurückgeholt'; Bild 'zurueck'
"Reihenfolge: $(Reihe)"
Start-Sleep 24; Bild 'ruhe'; Zahl 1 'Nach einer Weile'; if ($p.HasExited) { $fehler += 'Transit ist abgestürzt' }
Get-Process transit, python -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
'--- Protokoll'; Get-Content protokoll.txt | Select-Object -Last 60
$zahl = [regex]::Matches((Get-Content protokoll.txt -Raw), 'started 2\b').Count
if ($zahl -ne 1) { $fehler += "Das Video wurde beim Umziehen neu geladen ($zahl)" }
if ($fehler) { $fehler; exit 1 }
'Ziehen: alles in Ordnung.'
