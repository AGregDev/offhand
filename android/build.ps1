<#
.SYNOPSIS
  Builds the Android app with the SDK's own tools: no Gradle and no libraries. The page comes from
  web\ and the version from Cargo.toml. Writes dist\Offhand-<version>.apk.
.DESCRIPTION
  Needs a JDK (11 or later) and an Android SDK with build-tools and the platform named below.
  The APK is signed with the key in %USERPROFILE%\.keys\offhand, made on the first build. Android
  only installs an update signed with the same key, so keep a copy of that folder.
#>
param(
  [string]$Sdk = $(if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:LOCALAPPDATA\Android\Sdk" }),
  [string]$Keys = "$env:USERPROFILE\.keys\offhand"
)
$ErrorActionPreference = 'Stop'
$platform = 36
$minimum = 26
$root = Split-Path $PSScriptRoot
$work = Join-Path $root 'target\android'
$android = Join-Path $Sdk "platforms\android-$platform\android.jar"
$tools = Get-ChildItem (Join-Path $Sdk 'build-tools') -Directory | Sort-Object { [version]($_.Name -replace '-.*') } |
  Select-Object -Last 1 -ExpandProperty FullName
if (-not (Test-Path $android)) { throw "The Android SDK has no platform $platform ($android)" }

function Invoke-Tool([string]$Tool, [string[]]$Arguments) {
  & $Tool @Arguments
  if ($LASTEXITCODE -ne 0) { throw "$(Split-Path $Tool -Leaf) failed ($LASTEXITCODE)" }
}

$version = [regex]::Match((Get-Content (Join-Path $root 'Cargo.toml') -Raw), '(?m)^version = "(\d+)\.(\d+)\.(\d+)"')
$name = $version.Groups[1..3].Value -join '.'
$code = [int]$version.Groups[1].Value * 10000 + [int]$version.Groups[2].Value * 100 + [int]$version.Groups[3].Value

if (Test-Path $work) { Remove-Item $work -Recurse -Force }
$assets, $java, $classes = 'assets', 'java', 'classes' | ForEach-Object { (New-Item -ItemType Directory -Force (Join-Path $work $_)).FullName }
Copy-Item (Join-Path $root 'web\index.html'), (Join-Path $root 'web\app.css'), (Join-Path $root 'web\app.js') $assets

Invoke-Tool "$tools\aapt2.exe" @('compile', '--dir', "$PSScriptRoot\res", '-o', "$work\res.zip")
Invoke-Tool "$tools\aapt2.exe" @('link', '-I', $android, '--manifest', "$PSScriptRoot\AndroidManifest.xml", '-A', $assets,
  '--java', $java, '--min-sdk-version', $minimum, '--target-sdk-version', $platform,
  '--version-name', $name, '--version-code', $code, '-o', "$work\app.apk", "$work\res.zip")
$sources = @(Get-ChildItem "$PSScriptRoot\src", $java -Recurse -Filter *.java | ForEach-Object FullName)
Invoke-Tool javac (@('--release', '11', '-Xlint:all', '-Werror', '-encoding', 'UTF-8', '-cp', $android, '-d', $classes) + $sources)
Invoke-Tool javac @('--release', '11', '-encoding', 'UTF-8', '-cp', $classes, '-d', "$work\test", "$PSScriptRoot\test\dev\agreg\offhand\PairingTest.java")
Invoke-Tool java @('-cp', "$classes;$work\test", 'dev.agreg.offhand.PairingTest')
$compiled = @(Get-ChildItem $classes -Recurse -Filter *.class | ForEach-Object FullName)
Invoke-Tool "$tools\d8.bat" (@('--release', '--min-api', $minimum, '--lib', $android, '--output', $work) + $compiled)

Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::Open("$work\app.apk", 'Update')
try { [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, "$work\classes.dex", 'classes.dex') } finally { $zip.Dispose() }

$store, $password = (Join-Path $Keys 'offhand.jks'), (Join-Path $Keys 'password.txt')
if (-not (Test-Path $store)) {
  New-Item -ItemType Directory -Force $Keys | Out-Null
  $bytes = New-Object byte[] 24
  $random = [Security.Cryptography.RandomNumberGenerator]::Create()
  $random.GetBytes($bytes); $random.Dispose()
  [IO.File]::WriteAllText($password, [BitConverter]::ToString($bytes).Replace('-', ''))
  Invoke-Tool keytool @('-genkeypair', '-keystore', $store, '-storepass:file', $password, '-alias', 'offhand',
    '-keyalg', 'RSA', '-keysize', '3072', '-validity', '18250', '-dname', 'CN=Offhand')
  Write-Host "Made a signing key in $Keys. Keep a copy: updates need the same key."
}
$apk = Join-Path (New-Item -ItemType Directory -Force (Join-Path $root 'dist')).FullName "Offhand-$name.apk"
Invoke-Tool "$tools\zipalign.exe" @('-f', '-P', '16', '4', "$work\app.apk", "$work\aligned.apk")
Invoke-Tool "$tools\apksigner.bat" @('sign', '--ks', $store, '--ks-pass', "file:$password", '--v4-signing-enabled', 'false', '--out', $apk, "$work\aligned.apk")
Invoke-Tool "$tools\apksigner.bat" @('verify', '--min-sdk-version', $minimum, $apk)
Write-Host ('{0}  {1:n0} KB' -f $apk, ((Get-Item $apk).Length / 1KB))
