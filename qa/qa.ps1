<#
.SYNOPSIS
  Offhand's automated QA run. Builds the release exe, starts it with --qa (this PC only, on
  another port, actions written to a log instead of done), and checks it from outside over
  HTTP. Writes shots\qa.txt. Exit code 0 = all pass.
.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File qa\qa.ps1
#>
param([switch]$NoBuild, [int]$Port = 4771)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root 'target\release\offhand.exe'
$data = Join-Path ([IO.Path]::GetTempPath()) "offhand-qa-$Port"
$log = Join-Path $data 'actions.log'
$base = "http://127.0.0.1:$Port"
$results = New-Object Collections.Generic.List[string]
$script:failed = 0

function Test-That([string]$Id, [string]$What, [bool]$Ok, [string]$Detail = '') {
  if (-not $Ok) { $script:failed++ }
  $line = '{0}  {1,-4} {2}{3}' -f $(if ($Ok) { 'PASS' } else { 'FAIL' }), $Id, $What, $(if ($Detail) { " ($Detail)" })
  $results.Add($line); Write-Host $line
}
function Send-Request([string]$Method, [string]$Path, [string]$Key = $script:key, [string]$HostName = '') {
  $a = @('-s', '-m', '5', '-X', $Method, '-H', "Authorization: Bearer $Key", '-w', '\n%{http_code}')
  if ($HostName) { $a += @('-H', "Host: $HostName") }
  $lines = @(& curl.exe @a "$base$Path")
  [pscustomobject]@{ Code = [int]$lines[-1]; Body = ($lines | Select-Object -SkipLast 1) -join "`n" }
}
function Get-Log { if (Test-Path $log) { @(Get-Content $log) } else { @() } }

if (-not $NoBuild) {
  Push-Location $root
  # cargo writes its progress to stderr, which Windows PowerShell treats as an error.
  cmd /c 'cargo build --release 2>&1'
  $built = $LASTEXITCODE
  Pop-Location
  if ($built -ne 0) { Write-Host 'FAIL  build'; exit 1 }
}
if (Test-Path $data) { Remove-Item $data -Recurse -Force }

$clock = [Diagnostics.Stopwatch]::StartNew()
$app = Start-Process $exe -ArgumentList '--qa', '--port', $Port -PassThru
try {
  while ($clock.ElapsedMilliseconds -lt 5000 -and (Send-Request GET '/hello' 'x').Body -ne 'offhand') { Start-Sleep -Milliseconds 20 }
  Test-That S1 'answers after it starts' ((Send-Request GET '/hello' 'x').Body -eq 'offhand') "$($clock.ElapsedMilliseconds) ms"
  $script:key = (Get-Content (Join-Path $data 'key.txt') -Raw).Trim()
  Test-That S2 'made a 128-bit key' ($key -match '^[0-9a-f]{32}$')
  $listen = @(Get-NetTCPConnection -OwningProcess $app.Id -State Listen)
  Test-That S3 'a QA run listens on this PC only' ($listen.Count -eq 1 -and $listen[0].LocalAddress -eq '127.0.0.1')

  foreach ($f in '/', '/app.css', '/app.js', '/icon.png') { Test-That W1 "serves $f" ((Send-Request GET $f '').Code -eq 200) }
  Test-That W2 'the page holds no key' (-not (Send-Request GET '/' '').Body.Contains($key))
  Test-That W3 'unknown pages are 404' ((Send-Request GET '/../Cargo.toml' '').Code -eq 404)

  Test-That K1 'no key, no state' ((Send-Request GET '/api/state' '').Code -eq 401)
  Test-That K2 'wrong key, no shutdown' ((Send-Request POST '/api/power/shutdown?in=0' ('0' * 32)).Code -eq 401)
  Test-That K3 'a GET never shuts down' ((Send-Request GET '/api/power/shutdown?in=0').Code -eq 404)
  Test-That K4 'the pairing page shows the code here' ((Send-Request GET '/pair' '').Body.Contains($key))
  Test-That K5 'the pairing page is refused under another name' ((Send-Request GET '/pair' '' 'evil.example').Code -eq 404)

  $s = (Send-Request GET '/api/state').Body | ConvertFrom-Json
  Test-That A1 'state is valid JSON, nothing pending' ($s.name -eq 'QA-PC' -and $null -eq $s.pending -and $null -eq $s.failed)
  $s = (Send-Request POST '/api/volume?to=65').Body | ConvertFrom-Json
  Test-That A2 'volume' ($s.sound.level -eq 65)
  $s = (Send-Request POST '/api/mute?to=1').Body | ConvertFrom-Json
  Test-That A3 'mute' ($s.sound.muted -eq $true)
  foreach ($m in 'previous', 'play', 'next') { [void](Send-Request POST "/api/media/$m") }
  [void](Send-Request POST '/api/lock')
  Test-That A4 'media keys and lock' (((Get-Log) -join '|') -eq 'volume 65|mute true|media Previous|media Play|media Next|lock')
  Test-That A5 'bad values are refused' ((Send-Request POST '/api/volume?to=101').Code -eq 400 -and (Send-Request POST '/api/power/sleep').Code -eq 400)

  $s = (Send-Request POST '/api/power/shutdown?in=0').Body | ConvertFrom-Json
  Test-That P1 'shut down now leaves 10 seconds' ($s.pending.action -eq 'shutdown' -and $s.pending.left -in 9, 10)
  $s = (Send-Request POST '/api/cancel').Body | ConvertFrom-Json
  # While that wait runs: more silent connections than there are places. The server must come
  # back by itself.
  $idle = 1..40 | ForEach-Object { New-Object Net.Sockets.TcpClient('127.0.0.1', $Port) }
  Start-Sleep -Seconds 6
  Test-That R1 'recovers from 40 silent connections' ((Send-Request GET '/api/state').Code -eq 200)
  $idle | ForEach-Object { $_.Dispose() }
  Start-Sleep -Seconds 5
  Test-That P2 'a cancelled shutdown never happens' ($null -eq $s.pending -and -not ((Get-Log) -like 'power*'))
  $s = (Send-Request POST '/api/power/restart?in=60').Body | ConvertFrom-Json
  Test-That P3 'restart in an hour' ($s.pending.action -eq 'restart' -and $s.pending.left -in 3599, 3600)
  [void](Send-Request POST '/api/power/sleep?in=0')
  Start-Sleep -Seconds 4
  Test-That P4 'sleep takes its place and happens once' (((@(Get-Log) -like 'power*') -join '|') -eq 'power sleep')
  [void](Send-Request POST '/api/power/shutdown?in=0')
  Start-Sleep -Seconds 8
  $early = @(@(Get-Log) -eq 'power shutdown').Count
  Start-Sleep -Seconds 3
  Test-That P5 'shut down happens after 10 seconds, not before' ($early -eq 0 -and @(@(Get-Log) -eq 'power shutdown').Count -eq 1)

  $c = New-Object Net.Sockets.TcpClient('127.0.0.1', $Port)
  $junk = New-Object byte[] 20000
  try { $c.GetStream().Write($junk, 0, $junk.Length) } catch { Write-Verbose 'The server hung up first.' }
  $c.Dispose()
  Test-That R2 'survives 20 kB of junk' ((Send-Request GET '/api/state').Code -eq 200)

  $second = Start-Process $exe -ArgumentList '--qa', '--background', '--port', $Port -PassThru
  Test-That R3 'a second start leaves the first one running' ($second.WaitForExit(5000) -and $second.ExitCode -eq 0 -and -not $app.HasExited)

  Start-Sleep -Seconds 1
  $app.Refresh(); $before = $app.TotalProcessorTime
  Start-Sleep -Seconds 5
  $app.Refresh(); $cpu = ($app.TotalProcessorTime - $before).TotalMilliseconds
  $private = [math]::Round($app.PrivateMemorySize64 / 1MB, 1)
  $working = [math]::Round($app.WorkingSet64 / 1MB, 1)
  Test-That F1 'no CPU while idle' ($cpu -eq 0) "$cpu ms in 5 s"
  Test-That F2 'under 10 MB of private memory' ($private -lt 10) "$private MB private, $working MB working set"
  $size = [math]::Round((Get-Item $exe).Length / 1KB)
  Test-That F3 'under 1 MB on disk' ($size -lt 1024) "$size KB"
} finally {
  if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
}

$shots = Join-Path $root 'shots'
New-Item -ItemType Directory -Force $shots | Out-Null
$summary = '{0} of {1} passed' -f ($results.Count - $script:failed), $results.Count
$results.Add($summary); Write-Host $summary
$results | Set-Content (Join-Path $shots 'qa.txt')
exit [int]($script:failed -gt 0)
