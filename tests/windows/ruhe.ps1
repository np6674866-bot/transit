# Lässt Tabs einschlafen und weckt sie wieder. Aufruf: ruhe.ps1 <Ordner mit transit.exe>
param([string]$Ordner)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\hilfen.ps1"
$exe = (Resolve-Path "$Ordner\transit.exe").Path
$env:TRANSIT_PROFILE = "$PWD\profil"; $env:TRANSIT_PROTOKOLL = '1'
New-Item -ItemType Directory -Force profil | Out-Null
'{"updates":false,"sleep_minutes":2,"memory_limit":0,"translate":false}' | Set-Content -Encoding ascii profil\settings.json
$server = Start-Process python -ArgumentList '-m', 'http.server', '8123', '--bind', '127.0.0.1', '--directory', "`"$PSScriptRoot`"" -PassThru -WindowStyle Hidden
$p = Start-Process $exe -PassThru -RedirectStandardError protokoll.txt
Start-Sleep 12
foreach ($a in 'https://www.netflix.com/browse', 'http://localhost:8123/english.html', 'transit://start') { Start-Process $exe -ArgumentList $a -Wait; Start-Sleep 9 }
Bild 'offen'
# Reihenfolge: Start, Netflix, Testseite, Start. Nach 1 Minute angehalten, nach 2 entladen.
Start-Sleep 135; $cpu = (Get-Process -Id $p.Id).CPU; Start-Sleep 30
"Rechenzeit in 30 s Ruhe: $([Math]::Round((Get-Process -Id $p.Id).CPU - $cpu, 2)) s"; Bild 'schlafend'
[Maus]::Klick(300, 25); Start-Sleep 1; Bild 'netflix1'; Start-Sleep 14; Bild 'netflix15'
[Maus]::Klick(500, 25); Start-Sleep 6; Bild 'testseite6'
[Maus]::Klick(80, 25); Start-Sleep 3
[Maus]::Klick(300, 25); Start-Sleep 5; Bild 'netflix-wieder'
[Maus]::Klick(500, 25); Start-Sleep 5; Bild 'testseite-wieder'
Stop-Process $p, $server -ErrorAction SilentlyContinue; Start-Sleep 1
'--- Protokoll'; Get-Content protokoll.txt | Select-Object -Last 160
# Jeder angeklickte Tab muss wieder laden, und das Standbild soll rechtzeitig da gewesen sein.
$fehler = @()
foreach ($name in 'testseite6', 'testseite-wieder') {
  $bild = New-Object Drawing.Bitmap "$PWD\bilder\$name.png"
  if ($bild.GetPixel([int]($bild.Width / 2), [int]($bild.Height * .8)).GetBrightness() -lt .9) { $fehler += "$name ist leer geblieben" }
}
$text = Get-Content protokoll.txt -Raw
foreach ($id in 2, 3) { if ($text -notmatch "entladen $id") { $fehler += "Tab $id ist nicht eingeschlafen" }; if ($text -notmatch "show_cover $id waking=Some\($id\)") { $fehler += "Standbild von Tab $id kam zu spät" } }
if ($fehler) { $fehler; exit 1 }
'Schlafen und Wecken: alles in Ordnung.'
