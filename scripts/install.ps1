<#
.SYNOPSIS
  Installs Offhand for this Windows account: copies the program, starts it at sign-in, adds a
  Start menu entry, and lets devices on your own network reach it through Windows' firewall
  (Windows asks for permission for that part only). Run it again to update.
.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File install.ps1
#>
param([string]$Exe)
$ErrorActionPreference = 'Stop'
$port = 4770

if (-not $Exe) {
  $Exe = @((Join-Path $PSScriptRoot 'offhand.exe'), (Join-Path $PSScriptRoot '..\target\release\offhand.exe')) |
    Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Exe -or -not (Test-Path $Exe)) { throw 'offhand.exe was not found. Build it first: cargo build --release' }

$dir = Join-Path $env:LOCALAPPDATA 'Programs\Offhand'
$target = Join-Path $dir 'offhand.exe'

Get-Process offhand -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $target } | ForEach-Object {
  Stop-Process -Id $_.Id -Force
  $_.WaitForExit(5000) | Out-Null
}
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item $Exe $target -Force
Copy-Item (Join-Path $PSScriptRoot 'uninstall.ps1') $dir -Force
Unblock-File $target, (Join-Path $dir 'uninstall.ps1')

# One inbound rule: this program, this port, the local network only. A rule Windows made itself
# after an earlier "Allow access?" question is removed, since a blocking one would win.
# An update finds its rule in place and asks nothing.
function Test-Rule {
  $rules = @(Get-NetFirewallApplicationFilter -Program $target -ErrorAction SilentlyContinue | Get-NetFirewallRule)
  if ($rules.Count -ne 1 -or $rules[0].Name -ne 'Offhand' -or $rules[0].Enabled -ne 'True' -or $rules[0].Action -ne 'Allow') { return $false }
  ($rules[0] | Get-NetFirewallPortFilter).LocalPort -eq $port -and ($rules[0] | Get-NetFirewallAddressFilter).RemoteAddress -eq 'LocalSubnet'
}
$quoted = $target.Replace("'", "''")
$rule = @"
`$ErrorActionPreference = 'Stop'
try {
  Get-NetFirewallApplicationFilter -Program '$quoted' -ErrorAction SilentlyContinue | Get-NetFirewallRule | Remove-NetFirewallRule
  Get-NetFirewallRule -Name 'Offhand' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
  New-NetFirewallRule -Name 'Offhand' -DisplayName 'Offhand' -Direction Inbound -Action Allow -Program '$quoted' -Protocol TCP -LocalPort $port -RemoteAddress LocalSubnet -Profile Any | Out-Null
} catch { exit 1 }
"@
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($rule))
if (-not (Test-Rule)) {
  Write-Host 'Windows will ask for permission to add a firewall rule for Offhand.'
  try {
    $p = Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ArgumentList '-NoProfile', '-EncodedCommand', $encoded
    if ($p.ExitCode -ne 0) { throw 'the rule could not be added' }
  } catch {
    throw "Offhand was not set up, because your phone could not reach it without the firewall rule ($($_.Exception.Message)). Run this again to retry."
  }
}

Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Offhand' -Value "`"$target`" --background"
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Offhand.lnk'))
$link.TargetPath = $target
$link.IconLocation = "$env:SystemRoot\System32\shell32.dll,27"
$link.Description = 'Pair a phone with this PC'
$link.Save()

Start-Process $target
Write-Host 'Offhand is installed. Scan the code in your browser with your phone.'
