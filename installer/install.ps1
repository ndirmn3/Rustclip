# Installs (or updates) Rustclip for the current Windows user. No admin rights needed.
# Puts it in %LOCALAPPDATA%\Programs\Rustclip, adds it to Settings > Installed apps,
# the Start menu and the desktop, then starts it. Run by install.cmd, or by Rustclip.exe itself.
# -Update (automatic updates): restart Rustclip in the tray instead of opening its window.
param([switch]$Update)
$ErrorActionPreference = "Stop"
trap {
    if (-not $Update) {
        Add-Type -AssemblyName System.Windows.Forms
        [void][System.Windows.Forms.MessageBox]::Show("Rustclip couldn't be installed:`n`n$_", "Rustclip")
    }
    exit 1
}
$src = Join-Path $PSScriptRoot "Rustclip.exe"
$dir = Join-Path $env:LOCALAPPDATA "Programs\Rustclip"
$exe = Join-Path $dir "Rustclip.exe"

# Windows can't replace a running .exe: close Rustclip first.
Get-Process rustclip -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq (Get-Process -Id $PID).SessionId } |
    ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue; Wait-Process -Id $_.Id -Timeout 10 -ErrorAction SilentlyContinue }

New-Item -ItemType Directory -Force $dir | Out-Null
# Right after Rustclip closes, Windows can keep its .exe locked for a moment: retry for ~5 s.
for ($i = 0; ; $i++) {
    try { Copy-Item $src $exe -Force; break } catch { if ($i -ge 20) { throw }; Start-Sleep -Milliseconds 250 }
}
Copy-Item (Join-Path $PSScriptRoot "uninstall.ps1") $dir -Force

# The entry in Settings > Installed apps (per-user, so no admin needed).
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustclip"
New-Item $key -Force | Out-Null
$uninstall = "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$dir\uninstall.ps1`""
$values = @{
    DisplayName     = "Rustclip"
    DisplayVersion  = (Get-Item $exe).VersionInfo.ProductVersion
    Publisher       = "Rustclip"
    DisplayIcon     = "$exe,0"
    InstallLocation = $dir
    InstallDate     = (Get-Date -Format yyyyMMdd)
    UninstallString = $uninstall
    QuietUninstallString = "$uninstall -Quiet"
}
foreach ($v in $values.GetEnumerator()) { Set-ItemProperty $key -Name $v.Key -Value $v.Value }
foreach ($v in @{ NoModify = 1; NoRepair = 1; EstimatedSize = [int]((Get-Item $exe).Length / 1KB) }.GetEnumerator()) {
    New-ItemProperty $key -Name $v.Key -Value $v.Value -PropertyType DWord -Force | Out-Null
}

# Start menu + desktop shortcuts.
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in [Environment]::GetFolderPath("Programs"), [Environment]::GetFolderPath("Desktop")) {
    $lnk = $shell.CreateShortcut((Join-Path $folder "Rustclip.lnk"))
    $lnk.TargetPath = $exe
    $lnk.WorkingDirectory = $dir
    $lnk.Description = "Clipboard history (Win + V)"
    $lnk.Save()
}

# Starting it also points "Start with Windows" at the installed copy.
if ($Update) { Start-Process $exe -ArgumentList "--background" } else { Start-Process $exe }
