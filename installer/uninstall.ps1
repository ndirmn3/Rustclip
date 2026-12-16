# Removes Rustclip for the current Windows user. Settings > Installed apps > Uninstall runs this.
# Asks whether to also delete your saved clipboard history (skipped with -Quiet, which keeps it).
param([switch]$Quiet)
$dir = $PSScriptRoot
$data = Join-Path $env:LOCALAPPDATA "Rustclip"

Get-Process rustclip -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq (Get-Process -Id $PID).SessionId } |
    ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue; Wait-Process -Id $_.Id -Timeout 10 -ErrorAction SilentlyContinue }

Remove-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name Rustclip -ErrorAction SilentlyContinue
foreach ($folder in [Environment]::GetFolderPath("Programs"), [Environment]::GetFolderPath("Desktop")) {
    Remove-Item (Join-Path $folder "Rustclip.lnk") -ErrorAction SilentlyContinue
}
Remove-Item "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustclip" -Recurse -ErrorAction SilentlyContinue

if (-not $Quiet -and (Test-Path $data)) {
    Add-Type -AssemblyName System.Windows.Forms
    $answer = [System.Windows.Forms.MessageBox]::Show(
        "Rustclip was uninstalled.`n`nAlso delete your saved clipboard history?`n($data)",
        "Uninstall Rustclip", "YesNo", "Question", "Button2")
    if ($answer -eq "Yes") { Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue }
}

# This script lives in $dir; PowerShell has already read it, so the folder can go.
Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
