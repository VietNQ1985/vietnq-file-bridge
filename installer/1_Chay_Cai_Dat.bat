@echo off
chcp 65001 >nul
title Cai dat VietNQ File Tool + Gemini AI (v2.7)
set "SRC=%~dp0"
set "DST=%LOCALAPPDATA%\VietNQFileTool"

echo =====================================================================
echo   CAI DAT VIETNQ FILE TOOL + GEMINI AI v2.7 (KHONG CAN QUYEN ADMIN)
echo =====================================================================
echo.
echo [1/4] Dang dung ban cu (neu dang chay)...
taskkill /F /IM VietNQFileBridge.exe >nul 2>&1

echo [2/4] Dang chep chuong trinh vao %DST% ...
if not exist "%DST%" mkdir "%DST%"
if not exist "%DST%\VietNQ_Arito_Extension" mkdir "%DST%\VietNQ_Arito_Extension"

copy /Y "%SRC%VietNQFileBridge.exe" "%DST%\VietNQFileBridge.exe" >nul
copy /Y "%SRC%2_Cai_Extension_Chrome_Edge.bat" "%DST%\2_Cai_Extension_Chrome_Edge.bat" >nul
copy /Y "%SRC%HUONG_DAN_CAI_DAT.txt" "%DST%\HUONG_DAN_CAI_DAT.txt" >nul
copy /Y "%SRC%Go_Cai_Dat.bat" "%DST%\Go_Cai_Dat.bat" >nul
xcopy /E /I /Y /Q "%SRC%VietNQ_Arito_Extension\*" "%DST%\VietNQ_Arito_Extension\" >nul

if not exist "%DST%\config.ini" (
    copy /Y "%SRC%config.ini.sample" "%DST%\config.ini" >nul
)

echo [3/4] Dang bat tu khoi dong cung Windows va tao Shortcut Desktop...
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v "VietNQFileBridge" /t REG_SZ /d "\"%DST%\VietNQFileBridge.exe\"" /f >nul
powershell -NoProfile -Command "$s=(New-Object -COM WScript.Shell).CreateShortcut([Environment]::GetFolderPath('Desktop')+'\VietNQ File Tool (Cau hinh).lnk'); $s.TargetPath='%DST%\VietNQFileBridge.exe'; $s.WorkingDirectory='%DST%'; $s.Description='VietNQ File Bridge v2.7 - Nhan dup de mo Cau hinh'; $s.Save()" >nul 2>&1

echo [4/4] Dang khoi chay VietNQ File Bridge v2.7...
start "" "%DST%\VietNQFileBridge.exe"

echo %DST%\VietNQ_Arito_Extension| clip
echo.
echo =====================================================================
echo   DA CAI XONG PHAN MEM NEN (BIEU TUONG CHU V XANH O GOC PHAI DUOI)!
echo =====================================================================
echo.
echo BUOC CUOI - CAI EXTENSION LEN CHROME / EDGE (CHI LAM 1 LAN - 10 GIAY):
echo   Duong dan Extension da duoc COPY SAN vao Clipboard:
echo   %DST%\VietNQ_Arito_Extension
echo.
echo   1. Nhan phim bat ky de mo trang Tien ich cua trinh duyet.
echo   2. Bat cong tac "Che do danh cho nha phat trien" (Developer mode) goc tren phai.
echo   3. Bam "Tai tien ich da giai nen" (Load unpacked) -> nhan Ctrl+V -> Select Folder.
echo   4. F5 lai trang Arito la xong!
echo.
pause
call "%DST%\2_Cai_Extension_Chrome_Edge.bat"
