# Builds the optimized app and copies it to ..\releases, ready to upload to GitHub Releases.
# Run from this folder:  .\release.ps1
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

# Windows can't replace a running .exe, so stop Rustclip first.
Get-Process rustclip -ErrorAction SilentlyContinue | Stop-Process -Force

cargo test
cargo build --release

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$out = Join-Path $PSScriptRoot "..\releases"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item target\release\rustclip.exe (Join-Path $out "Rustclip.exe") -Force
Compress-Archive -Path (Join-Path $out "Rustclip.exe") -DestinationPath (Join-Path $out "Rustclip-v$version-windows-x64.zip") -Force
Write-Host "Done: releases\Rustclip.exe and releases\Rustclip-v$version-windows-x64.zip"

Start-Process (Join-Path $out "Rustclip.exe")
