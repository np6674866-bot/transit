# Installiert eine ältere Version über die Einstellungen und lässt sie sich selbst aktualisieren.
# Nur für Wegwerf-Rechner. Aufruf: update.ps1 <Ordner mit der alten Version> <erwartete neue Version>
param([string]$Ordner, [string]$Neu)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\hilfen.ps1"
$ziel = "$env:LOCALAPPDATA\Programs\Transit"
$env:TRANSIT_PROFILE = "$PWD\profil"
New-Item -ItemType Directory -Force profil | Out-Null
'{"updates":true}' | Set-Content -Encoding ascii profil\settings.json
function Laufend { Get-Process transit -ErrorAction SilentlyContinue | Select-Object -First 1 }

Start-Process (Resolve-Path "$Ordner\transit.exe").Path -ArgumentList 'transit://einstellungen'
Start-Sleep 20; Bild 'alt'
[Windows.Forms.SendKeys]::SendWait('{TAB}{TAB}{ENTER}')   # Installieren
Start-Sleep 20; Bild 'installiert'
$p = Laufend
"Läuft jetzt aus: $($p.Path)"
if (-not $p -or $p.Path -ne "$ziel\transit.exe") { throw 'Installation hat nicht geklappt' }
foreach ($link in "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Transit.lnk", "$([Environment]::GetFolderPath('Desktop'))\Transit.lnk") { if (-not (Test-Path $link)) { throw "fehlt: $link" } }
"Angemeldet als Browser: $((Get-ItemProperty HKCU:\Software\RegisteredApplications).Transit)"
$vorher = (Get-FileHash "$ziel\transit.exe").Hash

for ($i = 0; $i -lt 40 -and -not (Test-Path "$ziel\transit.exe.neu"); $i++) { Start-Sleep 5 }
Start-Sleep 5; Bild 'bereit'
if (-not (Test-Path "$ziel\transit.exe.neu")) { throw 'Kein Update geladen' }
$p = Laufend; $p.CloseMainWindow() | Out-Null
if (-not $p.WaitForExit(20000)) { throw 'Beendet sich nicht' }
if ((Get-FileHash "$ziel\transit.exe").Hash -eq $vorher) { throw 'Programm wurde nicht ausgetauscht' }
Start-Process "$ziel\transit.exe" -ArgumentList 'transit://einstellungen'
Start-Sleep 25; Bild 'neu'
$p = Laufend; if (-not $p) { throw 'Neue Version startet nicht' }
$v = (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Transit).DisplayVersion
"Version laut Windows: $v; übrig: $((Get-ChildItem $ziel).Name -join ' ')"
if ($v -ne $Neu) { throw "erwartet $Neu" }
$p.CloseMainWindow() | Out-Null
'Update: alles in Ordnung.'
