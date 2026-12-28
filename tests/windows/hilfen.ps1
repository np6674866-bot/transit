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
