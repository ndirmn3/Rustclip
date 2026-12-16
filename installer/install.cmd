@echo off
rem Double-click to install or update Rustclip (keep Rustclip.exe next to this file).
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1"
if errorlevel 1 pause
