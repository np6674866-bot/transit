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
}
'@
