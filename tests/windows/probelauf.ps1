# Startet Transit auf einem echten Windows und probiert aus, was sich nur dort zeigt.
# Bilder landen in "bilder" und klein im Protokoll. Aufruf: probelauf.ps1 <Ordner mit transit.exe>
param([string]$Ordner)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Fenster {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
  public static List<string> Alle() { var r = new List<string>(); EnumWindows((h, l) => { if (IsWindowVisible(h)) { var s = new StringBuilder(200); GetWindowText(h, s, 200); if (s.Length > 0) r.Add(((GetWindowLong(h, -20) & 8) != 0 ? "[vorn] " : "") + s); } return true; }, IntPtr.Zero); return r; }
}
'@
$exe = (Resolve-Path "$Ordner\transit.exe").Path
$env:TRANSIT_PROFILE = "$PWD\profil"
New-Item -ItemType Directory -Force profil, bilder | Out-Null
'{"always_translate":["en"],"translate":true,"updates":false,"shield":true}' | Set-Content -Encoding ascii profil\settings.json
$fehler = @()
function Bild($name) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
  $i.Save("$PWD\bilder\$name.png")
  $k = New-Object Drawing.Bitmap $i, ([int]($b.Width * .75)), ([int]($b.Height * .75))
  $m = New-Object IO.MemoryStream; $k.Save($m, [Drawing.Imaging.ImageFormat]::Jpeg)
  "BILD $name " + [Convert]::ToBase64String($m.ToArray())
}
function Lebt($wann) { if ($p.HasExited) { throw "$wann`: Transit hat sich beendet ($('0x{0:X8}' -f $p.ExitCode))" } }

# Über einen Webserver, denn auf lokale Dateien wirkt Transit nicht ein.
$server = Start-Process python -ArgumentList '-m', 'http.server', '8123', '--bind', '127.0.0.1', '--directory', "`"$PSScriptRoot`"" -PassThru -WindowStyle Hidden

$p = Start-Process $exe -PassThru
Start-Sleep 25; Lebt 'Start'; Bild 'start'

# Ein zweiter Start gibt seine Adresse ab und endet sofort.
function Oeffne($adresse) { $z = Start-Process $exe -ArgumentList $adresse -PassThru; if (-not $z.WaitForExit(15000)) { $script:fehler += "Zweiter Start blieb offen: $adresse" } }
Oeffne 'transit://einstellungen'; Start-Sleep 5; Lebt 'Einstellungen'; Bild 'einstellungen'
[Windows.Forms.SendKeys]::SendWait('{TAB}{PGDN}'); Start-Sleep 2; Bild 'einstellungen2'

Oeffne 'http://localhost:8123/video.html'; Start-Sleep 6; Lebt 'Video'
$vorher = [Fenster]::Alle()
[Windows.Forms.SendKeys]::SendWait('^+m'); Start-Sleep 4; Lebt 'Mini-Player'
$neu = [Fenster]::Alle() | Where-Object { $_ -notin $vorher }
"Neue Fenster beim Mini-Player: $($neu -join ' | ')"
if (-not $neu) { $fehler += 'Kein Mini-Player-Fenster' }
Bild 'mini'
[Windows.Forms.SendKeys]::SendWait('^+m'); Start-Sleep 1

Oeffne 'http://localhost:8123/english.html'; Start-Sleep 30; Lebt 'Übersetzen'; Bild 'uebersetzt'
"Sprachen: $((Get-ChildItem profil\sprachen -ErrorAction SilentlyContinue).Name -join ' ')"
Oeffne 'transit://verlauf'; Start-Sleep 3; Lebt 'Verlauf'; Bild 'verlauf'

Stop-Process $server
$p.CloseMainWindow() | Out-Null
if (-not $p.WaitForExit(15000)) { $fehler += 'Beendet sich nicht'; Stop-Process $p -Force }
if ($fehler) { $fehler; exit 1 }
'Probelauf: alles in Ordnung.'
