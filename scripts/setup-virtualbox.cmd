@echo off
rem Creates the VirtualBox machine "Ferrite OS" and starts it.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0create-vm.ps1" -Start
if errorlevel 1 pause
