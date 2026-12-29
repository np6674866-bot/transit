# Gemeinsames für die Windows-Tests
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
New-Item -ItemType Directory -Force bilder | Out-Null
function Bild($name) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
  $i.Save("$PWD\bilder\$name.png")
  $k = New-Object Drawing.Bitmap $i, ([int]($b.Width * .75)), ([int]($b.Height * .75))
  $m = New-Object IO.MemoryStream; $k.Save($m, [Drawing.Imaging.ImageFormat]::Jpeg)
  "BILD $name " + [Convert]::ToBase64String($m.ToArray())
}
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Maus {
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  public static void Klick(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(300); mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
  public static void Ziehen(int x, int y, int zx, int zy) {
    SetCursorPos(x, y); System.Threading.Thread.Sleep(300); mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(120);
    // Echte Bewegungen, damit Fenster beim Ziehen wirklich folgen.
    int jx = x, jy = y; for (int i = 1; i <= 40; i++) { int nx = x + (zx - x) * i / 40, ny = y + (zy - y) * i / 40; mouse_event(1, (uint)(nx - jx), (uint)(ny - jy), 0, UIntPtr.Zero); SetCursorPos(nx, ny); jx = nx; jy = ny; System.Threading.Thread.Sleep(45); }
    System.Threading.Thread.Sleep(700); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
  }
}
'@
Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public class Rahmen {
  public IntPtr Griff; public string Titel; public int X, Y, Breite, Hoehe;
  [StructLayout(LayoutKind.Sequential)] struct R { public int l, t, r, b; }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int g, uint f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static List<Rahmen> Alle() { var l = new List<Rahmen>(); EnumWindows((h, _) => { if (IsWindowVisible(h)) { var s = new StringBuilder(200); GetWindowText(h, s, 200); var k = new StringBuilder(80); GetClassName(h, k, 80); R r; GetWindowRect(h, out r); if (s.Length > 0 && r.r - r.l > 200 && !k.ToString().StartsWith("Chrome")) l.Add(new Rahmen { Griff = h, Titel = s.ToString(), X = r.l, Y = r.t, Breite = r.r - r.l, Hoehe = r.b - r.t }); } return true; }, IntPtr.Zero); return l; }
  public static void Schieben(IntPtr h, int x, int y) { SetWindowPos(h, IntPtr.Zero, x, y, 0, 0, 5); }
  public static void Vorn(IntPtr h) { SetWindowPos(h, new IntPtr(-1), 0, 0, 0, 0, 3); SetWindowPos(h, new IntPtr(-2), 0, 0, 0, 0, 3); SetForegroundWindow(h); }
}
'@
