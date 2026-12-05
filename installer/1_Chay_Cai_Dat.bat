@echo off
chcp 65001 >nul
title Cai dat Tentamus Lab Assistant
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0setup.ps1" -SourceDirectory "%~dp0."
if errorlevel 1 (
    echo.
    echo CAI DAT CHUA HOAN TAT. Xem loi ben tren va log Setup.
    pause
    exit /b 1
)
echo.
echo DA CAI VA KIEM TRA TENTAMUS LAB ASSISTANT THANH CONG.
echo Mo Tentamus Lab Assistant.exe tren Desktop.
pause