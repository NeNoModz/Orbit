@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0GPU-Capture.ps1" -RgpMarkers
if errorlevel 1 pause
