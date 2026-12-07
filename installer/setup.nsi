Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!ifndef PAYLOAD
!error "PAYLOAD directory is required"
!endif
!ifndef SETUP_WORKER
!error "SETUP_WORKER executable path is required"
!endif
Name "Tentamus Lab Assistant ${VERSION}"
OutFile "${OUTPUT}"
InstallDir "C:\Tentamus Lab Assistant"
RequestExecutionLevel user
CRCCheck force
SetCompressor zlib
!define MUI_ICON "..\assets\tentamus.ico"
!define MUI_UNICON "..\assets\tentamus.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "..\assets\setup-branding.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "..\assets\setup-branding.bmp"
Icon "..\assets\tentamus.ico"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Tentamus Lab Assistant"
VIAddVersionKey "FileDescription" "Tentamus Lab Assistant Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright 2026 VietNQ"
!define MUI_ABORTWARNING
!ifdef INCLUDE_WEBVIEW2
!define RUNTIME_TEXT "Đã kèm WebView2 offline."
!else
!define RUNTIME_TEXT "Bản Lite không gộp WebView2 Runtime. Máy đã có thì dùng ngay; nếu thiếu, Setup tự tải và cài từ Microsoft (cần Internet)."
!endif
!define MUI_WELCOMEPAGE_TEXT "Cài ứng dụng Rust, công cụ PDF v13 và tiện ích Chrome/Edge về một thư mục trên máy.$\r$\n$\r$\n${RUNTIME_TEXT}$\r$\nCấu hình và rules cũ được giữ lại.$\r$\n$\r$\nKhông cần chạy bằng tài khoản quản trị khác."
!define MUI_FINISHPAGE_TEXT_LARGE
!define MUI_FINISHPAGE_TEXT "Đã cài ứng dụng và tạo EXE Desktop.$\r$\nExtension cũ đã cập nhật tại chỗ, giữ ID.$\r$\n$\r$\nTừ bản cũ: mở popup extension một lần.$\r$\nMáy mới: nạp extension ở thư mục cài.$\r$\nLưu công việc rồi F5 Arito."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Tentamus Lab Assistant.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Mở Tentamus Lab Assistant"
!define MUI_DIRECTORYPAGE_TEXT_TOP "Chọn thư mục lưu ứng dụng, bộ xử lý PDF và extension Chrome/Edge.$\r$\nNên chọn thư mục mà tài khoản Windows hiện tại có quyền ghi. Cấu hình cũ được giữ khi nâng cấp."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Vietnamese"

Function .onInit
    ${If} $INSTDIR == "C:\Tentamus Lab Assistant"
        ReadRegStr $0 HKCU "Software\VietNQFileTool" "InstallDir"
        ${If} $0 != ""
            StrCpy $INSTDIR "$0"
        ${Else}
            StrCpy $R0 "0"
            ${If} ${FileExists} "$INSTDIR\*.*"
                StrCpy $R0 "1"
            ${EndIf}
            CreateDirectory "$INSTDIR"
            ClearErrors
            FileOpen $1 "$INSTDIR\.tentamus-probe.tmp" w
            ${If} ${Errors}
                ${If} $R0 == "0"
                    RMDir "$INSTDIR"
                ${EndIf}
                StrCpy $INSTDIR "$LOCALAPPDATA\Tentamus Lab Assistant"
            ${Else}
                FileClose $1
                Delete "$INSTDIR\.tentamus-probe.tmp"
                ${If} $R0 == "0"
                    RMDir "$INSTDIR"
                ${EndIf}
            ${EndIf}
        ${EndIf}
    ${EndIf}
FunctionEnd

Section "Install"
    InitPluginsDir
    SetOutPath "$PLUGINSDIR\payload"
    ClearErrors
    File /r "${PAYLOAD}\*"
    ${If} ${Errors}
        MessageBox MB_OK|MB_ICONSTOP "Không giải nén được bộ cài. Kiểm tra dung lượng và quyền ghi thư mục tạm." /SD IDOK
        SetErrorLevel 1
        IfSilent 0 +2
        Quit
        Abort
    ${EndIf}
    DetailPrint "Đang kiểm tra bộ cài, WebView2 và cài ứng dụng…"
    nsExec::ExecToLog '"$PLUGINSDIR\payload\tentamus-lab-assistant-setup.exe" install --source "$PLUGINSDIR\payload" --install-dir "$INSTDIR"'
    Pop $0
    ${If} $0 != 0
        MessageBox MB_OK|MB_ICONSTOP "Cài đặt chưa hoàn tất (mã $0).$\r$\n$\r$\nChi tiết tại:$\r$\n$LOCALAPPDATA\VietNQFileTool-SetupLogs$\r$\n$\r$\nNếu file bị từ chối truy cập hoặc bị chặn, gửi log cho IT để kiểm tra chính sách máy client." /SD IDOK
        SetErrorLevel 1
        IfSilent 0 +2
        Quit
        Abort
    ${EndIf}
    ClearErrors
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    ${If} ${Errors}
        MessageBox MB_OK|MB_ICONSTOP "Không tạo được trình gỡ cài đặt trong thư mục đã chọn." /SD IDOK
        SetErrorLevel 1
        IfSilent 0 +2
        Quit
        Abort
    ${EndIf}
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "DisplayName" "Tentamus Lab Assistant"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "Publisher" "Tentamus Vietnam"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "DisplayIcon" "$INSTDIR\Tentamus Lab Assistant.exe"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "QuietUninstallString" '$\"$INSTDIR\Uninstall.exe$\" /S'
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "NoRepair" 1
SectionEnd

Section "Uninstall"
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    File /oname=tentamus-lab-assistant-setup.exe "${SETUP_WORKER}"
    nsExec::ExecToLog '"$PLUGINSDIR\tentamus-lab-assistant-setup.exe" uninstall --install-dir "$INSTDIR" --confirmed'
    Pop $0
    ${If} $0 != 0
        MessageBox MB_OK|MB_ICONSTOP "Gỡ cài đặt chưa hoàn tất (mã $0). Cấu hình và dữ liệu vẫn được giữ lại." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
    ReadRegStr $2 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant" "InstallLocation"
    ${If} $2 == $INSTDIR
        DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant"
    ${EndIf}
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
SectionEnd
