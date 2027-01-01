# Zählt, wie oft ein gezogenes Fenster flackert. Aufruf: flackern.ps1 <Ordner mit transit.exe>
# Die Seite ist rein grün: Jeder andere Farbwert mitten im Fenster ist ein Aussetzer.
param([string]$Ordner)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\hilfen.ps1"
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading; using System.Diagnostics; using System.Text;
public static class Blick {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] struct P { public int x, y; }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int w, int n);
  static bool Verhuellt(IntPtr h) { int w; return DwmGetWindowAttribute(h, 14, out w, 4) == 0 && w != 0; }
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
  [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc, int x, int y);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out P p);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint a, uint b, IntPtr c, uint d);
  public static bool Trennen;
  static volatile bool an; static Thread faden;
  public static int Bilder, Falsch, Davor, Groessen, Wechsel, Serien; public static string Farben = "";
  static IntPtr Gruen(out R r) { IntPtr f = IntPtr.Zero; R q = new R(); EnumWindows((h, _) => { if (IsWindowVisible(h) && !Verhuellt(h)) { var s = new StringBuilder(100); GetWindowText(h, s, 100); if (s.ToString().StartsWith("Gruentest")) { f = h; GetWindowRect(h, out q); return false; } } return true; }, IntPtr.Zero); r = q; return f; }
  public static void Start() {
    Bilder = Falsch = Davor = Groessen = Wechsel = Serien = 0; Farben = ""; an = true;
    faden = new Thread(() => {
      IntPtr dc = GetDC(IntPtr.Zero); IntPtr vorher = IntPtr.Zero; int breite = 0; bool schlecht = false; var farben = new Dictionary<uint, int>();
      while (an) {
        R r; IntPtr h = Gruen(out r);
        if (h == IntPtr.Zero) { Thread.Sleep(1); continue; }
        if (vorher != IntPtr.Zero && h != vorher) Wechsel++;
        if (breite != 0 && h == vorher && Math.Abs(r.r - r.l - breite) > 4) Groessen++;
        vorher = h; breite = r.r - r.l;
        int x = Math.Min(r.l + 120, 1010), y = Math.Min(r.t + 260, 700); uint c = GetPixel(dc, x, y); Bilder++;
        bool gut = (c & 0xff) < 60 && ((c >> 8) & 0xff) > 140 && ((c >> 16) & 0xff) < 60;
        // Das alte Fenster trägt den Titel noch kurz weiter, während dort schon der nächste Tab lädt.
        if (!gut && Wechsel == 0 && Trennen) { Davor++; continue; }
        if (!gut) { Falsch++; if (!schlecht) Serien++; int n; farben.TryGetValue(c, out n); farben[c] = n + 1; } schlecht = !gut;
      }
      foreach (var f in farben) Farben += string.Format(" #{0:x2}{1:x2}{2:x2}x{3}", f.Key & 0xff, (f.Key >> 8) & 0xff, (f.Key >> 16) & 0xff, f.Value);
    }); faden.Priority = ThreadPriority.AboveNormal; faden.Start();
  }
  public static void Stopp() { an = false; faden.Join(); }
  public static void GanzeFenster() { SystemParametersInfo(37, 1, IntPtr.Zero, 0); }
  public static void Runter() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(120); }
  public static void Hoch() { mouse_event(4, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(60); }
  public static void Auf(int x, int y) { SetCursorPos(x, y); Thread.Sleep(200); }
  public static void Nach(int x, int y, int ms) { P a; GetCursorPos(out a); var u = Stopwatch.StartNew(); while (u.ElapsedMilliseconds < ms) { double t = (double)u.ElapsedMilliseconds / ms; SetCursorPos(a.x + (int)((x - a.x) * t), a.y + (int)((y - a.y) * t)); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(4); } SetCursorPos(x, y); mouse_event(1, 0, 0, 0, UIntPtr.Zero); }
}
'@
[Blick]::GanzeFenster()
$exe = (Resolve-Path "$Ordner\transit.exe").Path
$env:TRANSIT_PROFILE = "$PWD\profil"; $env:TRANSIT_PROTOKOLL = '1'
New-Item -ItemType Directory -Force profil | Out-Null
'{"language":"de","updates":false,"translate":false}' | Set-Content -Encoding ascii profil\settings.json
'{"tabs":["http://localhost:8123/english.html","http://localhost:8123/gruen.html","http://localhost:8123/"],"active":1,"window":[700,460,false]}' | Set-Content -Encoding ascii profil\session.json
$server = Start-Process python -ArgumentList '-m', 'http.server', '8123', '--bind', '127.0.0.1', '--directory', "`"$PSScriptRoot`"" -PassThru -WindowStyle Hidden
$fehler = @()
$p = Start-Process $exe -PassThru -RedirectStandardError protokoll.txt
$uhr = [Diagnostics.Stopwatch]::StartNew(); while (-not ([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Gruentest' }) -and $uhr.ElapsedMilliseconds -lt 60000) { Start-Sleep 1 }
Start-Sleep 5; $a = @([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Transit$' })[0]; [Rahmen]::Schieben($a.Griff, 0, 0); [Rahmen]::Vorn($a.Griff); Start-Sleep 1
function Ergebnis($name, $erlaubt) {
  [Blick]::Stopp(); $anteil = 100 * [Blick]::Falsch / [Math]::Max(1, [Blick]::Bilder)
  "ERGEBNIS $name`: $([Blick]::Bilder) Proben, $([Blick]::Falsch) falsch ($([Math]::Round($anteil, 1)) %) in $([Blick]::Serien) Aussetzern, $([Blick]::Groessen) Größensprünge, $([Blick]::Wechsel) Fensterwechsel, Farben$([Blick]::Farben)"
  if ([Blick]::Serien -gt $erlaubt) { $script:fehler += "$name flackert ($([Blick]::Serien) Aussetzer)" }
}
[Blick]::Auf(260, 24); [Blick]::Trennen = $true; [Blick]::Start(); [Blick]::Runter(); [Blick]::Nach(275, 26, 400); Start-Sleep -Milliseconds 500
[Blick]::Nach(330, 200, 300); Start-Sleep -Milliseconds 500; Ergebnis 'Herausziehen' 0; "Im alten Fenster davor: $([Blick]::Davor)"; [Blick]::Trennen = $false; Bild 'heraus'
[Blick]::Start(); foreach ($z in @(@(480, 300), @(200, 180), @(420, 250), @(250, 320), @(500, 190), @(300, 260))) { [Blick]::Nach($z[0], $z[1], 500) }; Ergebnis 'Umherziehen' 0; Bild 'umher'
[Blick]::Nach(330, 120, 300); [Blick]::Hoch(); Start-Sleep 1
# Wieder hinein, dann knapp unter der Leiste zittern, wie es eine Hand eben tut.
$neu = @([Rahmen]::Alle() | Where-Object { $_.Titel -match '^Gruentest' })[0]; [Blick]::Auf(($neu.X + 110), ($neu.Y + 24)); [Blick]::Runter(); [Blick]::Nach(330, 24, 500); [Blick]::Hoch(); Start-Sleep 1
[Blick]::Auf(330, 24); [Blick]::Runter(); [Blick]::Nach(340, 24, 300); Start-Sleep -Milliseconds 600; [Blick]::Start()
1..8 | ForEach-Object { [Blick]::Nach((340 + 6 * $_), 72, 160); [Blick]::Nach((343 + 6 * $_), 36, 160) }; [Blick]::Nach(420, 220, 250); Start-Sleep -Milliseconds 300
"Fensterwechsel beim Zittern: $([Blick]::Wechsel)"; if ([Blick]::Wechsel -gt 2) { $fehler += "Der Tab springt beim Zittern $([Blick]::Wechsel)-mal hin und her" }
[Blick]::Stopp(); Bild 'zittern'; [Blick]::Hoch(); Start-Sleep 1
# Nur kurz heraus, gleich zurück und loslassen: Er muss wieder in der Leiste sein.
$neu = @([Rahmen]::Alle() | Where-Object { $_.Titel -match '^Gruentest' })[0]; [Blick]::Auf(($neu.X + 110), ($neu.Y + 24)); [Blick]::Runter(); [Blick]::Nach(330, 24, 500); [Blick]::Hoch(); Start-Sleep 1
[Blick]::Auf(330, 24); [Blick]::Runter(); [Blick]::Nach(340, 24, 300); Start-Sleep -Milliseconds 500; [Blick]::Nach(345, 80, 150); Start-Sleep -Milliseconds 400; [Blick]::Nach(345, 26, 150); [Blick]::Hoch(); Start-Sleep 1
$n = @([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Transit$' }).Count; "Kurz heraus und zurück: $n Fenster"; if ($n -ne 1) { $fehler += 'Kurz heraus und zurück lässt ein zweites Fenster stehen' }
# Fünfmal heraus und schnell wieder hinein, auch in einem Ruck.
$gut = 0
foreach ($ms in 120, 200, 300, 400, 500) {
  [Blick]::Auf(330, 24); [Blick]::Runter(); [Blick]::Nach(330, 200, 250); Start-Sleep -Milliseconds 300; [Blick]::Hoch(); Start-Sleep -Milliseconds 700
  $w = @([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Transit$' }); $neu = @($w | Where-Object { $_.X -gt 60 })[0]
  if (-not $neu) { "Bei $ms ms: nicht herausgekommen"; continue }
  [Blick]::Auf(($neu.X + 110), ($neu.Y + 24)); [Blick]::Runter(); [Blick]::Nach(330, 24, $ms); [Blick]::Hoch(); Start-Sleep -Milliseconds 900
  $n = @([Rahmen]::Alle() | Where-Object { $_.Titel -match 'Transit$' }).Count; if ($n -eq 1) { $gut++ } else { "Bei $ms ms: $n Fenster" }
}
"Schnell hineingezogen: $gut von 5"; if ($gut -ne 5) { $fehler += "Schnelles Hineinziehen klappte nur $gut-mal von 5" }
Get-Process transit, python -ErrorAction SilentlyContinue | Stop-Process -Force
if ($fehler) { $fehler; exit 1 }
'Flackern: alles in Ordnung.'
