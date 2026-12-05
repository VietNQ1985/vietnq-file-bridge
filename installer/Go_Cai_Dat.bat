@echo off
chcp 65001 >nul
title Go cai dat Tentamus Lab Assistant
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0uninstall.ps1" -InstallDirectory "%~dp0."
pause