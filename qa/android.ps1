<#
.SYNOPSIS
  Drives the Android app on a running emulator against offhand.exe --qa on this PC. Installs
  dist\Offhand-<version>.apk, pairs, presses buttons, and checks what the PC was asked to do.
  Exit code 0 = all pass. Emulators only: it wipes the app's pairing.
#>
param([string]$Device = 'emulator-5554', [int]$Port = 4773)
$ErrorActionPreference = 'Stop'
if ($Device -notlike 'emulator-*') { throw 'This run is for an emulator.' }
$root = Split-Path $PSScriptRoot
$adb = Join-Path $env:ANDROID_HOME 'platform-tools\adb.exe'
$exe = Join-Path $root 'target\release\offhand.exe'
$data = Join-Path ([IO.Path]::GetTempPath()) "offhand-qa-$Port"
$log = Join-Path $data 'actions.log'
$apk = Get-ChildItem (Join-Path $root 'dist') -Filter 'Offhand-*.apk' | Sort-Object LastWriteTime | Select-Object -Last 1 -ExpandProperty FullName
$app = 'dev.agreg.offhand'
$shots = (New-Item -ItemType Directory -Force (Join-Path $root 'shots')).FullName
$script:failed = 0; $script:count = 0

function Test-That([string]$What, [bool]$Ok) {
  $script:count++; if (-not $Ok) { $script:failed++ }
  Write-Host ('{0}  {1}' -f $(if ($Ok) { 'PASS' } else { 'FAIL' }), $What)
}
function Get-Node([string]$Text) {
  [xml]$screen = [regex]::Match((& $adb -s $Device exec-out uiautomator dump /dev/tty) -join '', '<\?xml.*</hierarchy>').Value
  if (-not $screen) { return }
  $screen.SelectNodes('//node') | Where-Object { $_.text -like $Text -or $_.'content-desc' -like $Text } | Select-Object -First 1
}
function Wait-Node([string]$Text, [int]$Seconds = 12) {
  $end = (Get-Date).AddSeconds($Seconds)
  do { $n = Get-Node $Text } while (-not $n -and (Get-Date) -lt $end)
  $n
}
function Push-Node([string]$Text) {
  $n = Wait-Node $Text
  if (-not $n) { Save-Shot 'android-failed'; throw "FAIL  no '$Text' to tap: see shots\android-failed.png" }
  $b = [regex]::Matches($n.bounds, '\d+').Value
  & $adb -s $Device shell input tap ([int](([int]$b[0] + $b[2]) / 2)) ([int](([int]$b[1] + $b[3]) / 2))
}
function Open-Link([string]$Link) { & $adb -s $Device shell "am start -a android.intent.action.VIEW -d '$Link'" | Out-Null }
function Save-Shot([string]$Name) { cmd /c "`"$adb`" -s $Device exec-out screencap -p > `"$shots\$Name.png`"" }
function Start-Pc { Start-Process $exe -ArgumentList '--qa', '--port', $Port -PassThru }
function Get-Log { if (Test-Path $log) { @(Get-Content $log) } else { @() } }

if (Test-Path $data) { Remove-Item $data -Recurse -Force }
$pc = Start-Pc
try {
  & $adb -s $Device install -r $apk | Out-Null
  & $adb -s $Device shell pm clear $app | Out-Null
  $key = (Get-Content (Join-Path $data 'key.txt') -Raw).Trim()

  & $adb -s $Device shell am start -n "$app/.MainActivity" | Out-Null
  Test-That 'asks to pair at first' ([bool](Wait-Node 'Pair with your PC'))
  Save-Shot 'android-unpaired'
  Open-Link "offhand://8.8.8.8:$Port/$key"
  Test-That 'refuses a public address' ([bool](Wait-Node 'That is not an Offhand address*'))
  Push-Node 'OK'

  # The link as the page writes it. 10.0.2.2 is this PC, seen from the emulator.
  & $adb -s $Device shell "am start 'intent://10.0.2.2:$Port/$key#Intent;scheme=offhand;package=$app;end'" | Out-Null
  Test-That 'asks before pairing' ([bool](Wait-Node 'Pair with this PC?'))
  Push-Node 'Pair'
  Test-That 'shows the PC, connected' ((Wait-Node 'QA-PC') -and (Wait-Node 'Connected'))
  Test-That 'does not offer the app inside the app' (-not (Get-Node 'Use the Android app'))
  Save-Shot 'android-remote'

  Push-Node 'Lock'
  Push-Node 'Play or pause'
  Start-Sleep -Milliseconds 500
  Test-That 'lock and play reach the PC' (((Get-Log) -join '|') -eq 'lock|media Play')
  Push-Node 'Shut down'
  Push-Node 'In 1 hour'
  Test-That 'counts down to a shutdown' ([bool](Wait-Node 'Shutting down'))
  Push-Node 'Cancel'
  Test-That 'cancels it' ([bool](Wait-Node 'Restart'))

  Open-Link "offhand://192.168.77.77:4770/$('0' * 32)"
  Push-Node 'Cancel'
  Test-That 'a link from elsewhere does not replace the PC unless confirmed' ([bool](Wait-Node 'Connected'))

  Stop-Process -Id $pc.Id -Force
  Test-That 'says when the PC does not answer' ([bool](Wait-Node 'Your PC does not answer*' 15))
  & $adb -s $Device shell am force-stop $app
  & $adb -s $Device shell am start -n "$app/.MainActivity" | Out-Null
  Test-That 'opens without the PC, still paired' ([bool](Wait-Node 'Your PC does not answer*' 15))
  $pc = Start-Pc
  Test-That 'finds the PC again by itself' ([bool](Wait-Node 'Connected' 15))
  Push-Node 'Sleep'
  Push-Node 'Now'
  Start-Sleep -Seconds 4
  Test-That 'sleep now happens, and is the only power action' (((@(Get-Log) -like 'power*') -join '|') -eq 'power sleep')
  Test-That 'never crashed' (-not ((& $adb -s $Device logcat -d -b crash) -match [regex]::Escape($app)))
} finally {
  if (-not $pc.HasExited) { Stop-Process -Id $pc.Id -Force }
}
Write-Host ('{0} of {1} passed' -f ($script:count - $script:failed), $script:count)
exit [int]($script:failed -gt 0)
