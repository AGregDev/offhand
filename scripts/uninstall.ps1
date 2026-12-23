<#
.SYNOPSIS
  Removes Offhand: the program, its key, its start at sign-in, its Start menu entry and its
  firewall rule (Windows asks for permission for that part).
#>
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Offhand'
$target = Join-Path $dir 'offhand.exe'

Get-Process offhand -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $target } | ForEach-Object {
  Stop-Process -Id $_.Id -Force
  $_.WaitForExit(5000) | Out-Null
}
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Offhand' -ErrorAction SilentlyContinue
$leftovers = (Join-Path ([Environment]::GetFolderPath('Programs')) 'Offhand.lnk'), (Join-Path $env:LOCALAPPDATA 'Offhand'), $dir
foreach ($path in $leftovers) { if (Test-Path $path) { Remove-Item $path -Recurse -Force } }

if (Get-NetFirewallRule -Name 'Offhand' -ErrorAction SilentlyContinue) {
  try {
    Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -ArgumentList '-NoProfile', '-Command', "Remove-NetFirewallRule -Name 'Offhand'"
  } catch { Write-Warning 'The firewall rule named Offhand is still there. It does nothing without the program.' }
}
Write-Host 'Offhand is removed.'
