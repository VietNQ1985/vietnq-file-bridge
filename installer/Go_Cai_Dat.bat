@echo off
chcp 65001 >nul
title Go cai dat VietNQ File Tool
set "DST=%LOCALAPPDATA%\VietNQFileTool"

echo Dang dung VietNQFileBridge...
taskkill /F /IM VietNQFileBridge.exe >nul 2>&1
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v "VietNQFileBridge" /f >nul 2>&1
del /F /Q "%USERPROFILE%\Desktop\VietNQ File Tool (Cau hinh).lnk" >nul 2>&1

set /p ANS=Ban co muon xoa luon thu muc %DST% (bao gom config.ini)? (Y/N): 
if /I "%ANS%"=="Y" (
    rmdir /S /Q "%DST%"
    echo Da xoa sach %DST%.
) else (
    echo Da go tu khoi dong va Shortcut Desktop (van giu lai config.ini).
)
echo.
echo Neu muon go Extension: vao chrome://extensions (hoac edge://extensions) bam Remove.
pause
