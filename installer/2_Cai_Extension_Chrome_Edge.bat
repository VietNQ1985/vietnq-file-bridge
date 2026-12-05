@echo off
chcp 65001 >nul
set "EXT_DIR=%~dp0Tentamus_Lab_Assistant_Extension"
echo %EXT_DIR%| clip
echo =====================================================================
echo   HUONG DAN CAI EXTENSION TENTAMUS LAB ASSISTANT LEN CHROME / EDGE
echo =====================================================================
echo.
echo Da copy san duong dan thu muc Extension:
echo   %EXT_DIR%
echo.
echo   1. Bat "Developer mode" / "Che do danh cho nha phat trien" (goc tren phai).
echo   2. Bam "Load unpacked" / "Tai tien ich da giai nen".
echo   3. Nhan Ctrl+V dan duong dan -> bam "Select Folder".
echo   (Hoac keo tha thu muc Tentamus_Lab_Assistant_Extension vua mo vao trang Tien ich!)
echo.
echo   Sau do F5 lai trang Arito!
echo =====================================================================
start "" explorer.exe /select,"%EXT_DIR%"
where chrome >nul 2>&1 && (start "" chrome "chrome://extensions") || (start "" msedge "edge://extensions")
pause
