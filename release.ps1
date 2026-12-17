# Builds the optimized app into ..\releases (exe + installer + zip for GitHub Releases),
# then installs it for you. Run from this folder:  .\release.ps1
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

# Windows can't replace a running .exe, so stop Rustclip first.
Get-Process rustclip -ErrorAction SilentlyContinue | Stop-Process -Force

cargo test
cargo build --release

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$out = Join-Path $PSScriptRoot "..\releases"
New-Item -ItemType Directory -Force $out | Out-Null
Get-ChildItem $out -Filter "Rustclip-v*-windows-x64.zip" | Remove-Item
$targetDir = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
Copy-Item (Join-Path $targetDir "release\rustclip.exe") (Join-Path $out "Rustclip.exe") -Force
Copy-Item installer\* $out -Force
$files = "Rustclip.exe", "install.cmd", "install.ps1", "uninstall.ps1" | ForEach-Object { Join-Path $out $_ }
Compress-Archive -Path $files -DestinationPath (Join-Path $out "Rustclip-v$version-windows-x64.zip") -Force
Write-Host "Done: releases\Rustclip-v$version-windows-x64.zip  (now installing it for you)"
Write-Host "Remember to update releases\notes.md."

& (Join-Path $out "install.ps1")
