@echo off
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File "%~dp0UPDATE.ps1"
if errorlevel 1 pause
