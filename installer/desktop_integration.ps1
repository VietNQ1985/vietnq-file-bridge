function Install-DesktopLauncher {
    param(
        [Parameter(Mandatory=$true)][string]$InstallDirectory,
        [string]$DesktopDirectory='',
        [string]$LocationPath=(Join-Path $env:LOCALAPPDATA 'VietNQFileTool-SetupLogs/install-location.json')
    )
    # The shell knows the actual Desktop, including OneDrive/domain redirection.
    # Do not assume USERPROFILE\Desktop or the administrator's Desktop.
    if(-not $DesktopDirectory){
        try {$DesktopDirectory=(New-Object -ComObject WScript.Shell).SpecialFolders.Item('Desktop')}catch{}
        if(-not $DesktopDirectory){$DesktopDirectory=[Environment]::GetFolderPath('DesktopDirectory')}
    }
    if(-not $DesktopDirectory){throw 'Windows did not return the current user Desktop folder.'}
    $desktop=[IO.Path]::GetFullPath($DesktopDirectory)
    New-Item -ItemType Directory -Force -Path $desktop | Out-Null
    $launcher=Join-Path $InstallDirectory 'Tentamus Lab Assistant Launcher.exe'
    $desktopExe=Join-Path $desktop 'Tentamus Lab Assistant.exe'
    if(Test-Path -LiteralPath $desktopExe){[IO.File]::SetAttributes($desktopExe,[IO.FileAttributes]::Normal)}
    Copy-Item -LiteralPath $launcher -Destination $desktopExe -Force -ErrorAction Stop
    # An overwritten hidden launcher must become visible again in Explorer.
    [IO.File]::SetAttributes($desktopExe,[IO.FileAttributes]::Archive)
    $hash=(Get-FileHash -LiteralPath $desktopExe -Algorithm SHA256).Hash
    if($hash -ne (Get-FileHash -LiteralPath $launcher -Algorithm SHA256).Hash){throw 'Desktop EXE verification failed.'}
    New-Item -ItemType Directory -Force -Path (Split-Path $LocationPath -Parent) | Out-Null
    @{installDirectory=$InstallDirectory} | ConvertTo-Json | Set-Content -LiteralPath $LocationPath -Encoding UTF8
    # Replace the old program shortcut only after the new EXE is verified.
    # Keep a backup and never touch similarly named links to another program.
    $legacyBackup=$null
    $legacyLink=Join-Path $desktop 'VietNQ File Tool (Cau hinh).lnk'
    if(Test-Path -LiteralPath $legacyLink){
        try {
            $shortcut=(New-Object -ComObject WScript.Shell).CreateShortcut($legacyLink)
            $target=[IO.Path]::GetFullPath($shortcut.TargetPath)
            $knownFolders=@($InstallDirectory,'C:\VietNQFileTool',(Join-Path $env:LOCALAPPDATA 'VietNQFileTool'))
            $owned=@($knownFolders | ForEach-Object {Join-Path $_ 'VietNQFileBridge.exe'})
            if($owned -contains $target){
                $backupFolder=Join-Path (Split-Path $LocationPath -Parent) 'legacy-shortcuts'
                New-Item -ItemType Directory -Force -Path $backupFolder | Out-Null
                $legacyBackup=Join-Path $backupFolder ('VietNQ File Tool-'+[guid]::NewGuid().ToString()+'.lnk')
                Move-Item -LiteralPath $legacyLink -Destination $legacyBackup -ErrorAction Stop
            }
        }catch {Write-Warning ('Old application shortcut could not be archived: '+$_.Exception.Message)}
    }
    [pscustomobject]@{path=$desktopExe;sha256=$hash;legacyShortcutBackup=$legacyBackup}
}
