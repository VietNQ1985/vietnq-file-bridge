param(
    [string]$SourceDirectory=$PSScriptRoot,
    [string]$InstallDirectory='C:\Tentamus Lab Assistant',
    [string]$PreviousDirectory='',
    [string]$LogPath=(Join-Path $env:LOCALAPPDATA ('VietNQFileTool-SetupLogs/setup-'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'.log')),
    [switch]$NoLaunch,[switch]$NoIntegration
)
$ErrorActionPreference='Stop'
$source=[IO.Path]::GetFullPath($SourceDirectory).TrimEnd('\')
$destination=[IO.Path]::GetFullPath($InstallDirectory).TrimEnd('\')
$phase='Preparing installation';$rollback=$null;$startedProcess=$null;$targetExe=Join-Path $destination 'Tentamus Lab Assistant.exe'
$warnings=New-Object 'System.Collections.Generic.List[string]'
$archivedFiles=@()
$extensionTransaction=$null
$registeredExtensionPaths=@()
function Write-SetupLog([string]$Message) {
    $line=(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')+' '+$Message
    Write-Output $line
    Add-Content -LiteralPath $LogPath -Value $line -Encoding UTF8
}
function Get-ChildPath([string]$Root,[string]$Relative) {
    $path=[IO.Path]::GetFullPath((Join-Path $Root $Relative))
    if(-not $path.StartsWith($Root+'\',[StringComparison]::OrdinalIgnoreCase)){throw "Invalid package path: $Relative"}
    return $path
}
function Copy-Checked([string]$Relative,[string]$ExpectedHash) {
    $from=Get-ChildPath $source $Relative;$to=Get-ChildPath $destination $Relative
    New-Item -ItemType Directory -Force -Path (Split-Path $to -Parent) | Out-Null
    if(Test-Path -LiteralPath $to -PathType Leaf){(Get-Item -LiteralPath $to).IsReadOnly=$false}
    try { Copy-Item -LiteralPath $from -Destination $to -Force -ErrorAction Stop }
    catch {throw "Cannot copy [$from] to [$to]: $($_.Exception.Message)"}
    if(-not(Test-Path -LiteralPath $to -PathType Leaf)){throw "File disappeared after copying: $to. Check the client's security software or Windows policy."}
    if((Get-FileHash -LiteralPath $to -Algorithm SHA256).Hash -ne $ExpectedHash){throw "Installed file verification failed: $to"}
}
try {
    New-Item -ItemType Directory -Force -Path (Split-Path $LogPath -Parent) | Out-Null
    Write-SetupLog "User=$([Environment]::UserName); source=$source; destination=$destination"
    $phase='Loading built-in Windows PowerShell modules'
    $nativeModules=Join-Path $PSHOME 'Modules'
    $env:PSModulePath=$nativeModules+';'+$env:PSModulePath
    foreach($module in @('Microsoft.PowerShell.Utility','Microsoft.PowerShell.Management','Microsoft.PowerShell.Security')){Import-Module (Join-Path $nativeModules $module) -ErrorAction Stop}
    Write-SetupLog "PowerShell=$($PSVersionTable.PSVersion); 64-bit=$([Environment]::Is64BitProcess)"
    if($source.Equals($destination,[StringComparison]::OrdinalIgnoreCase)){throw 'Run Setup from its package, not from the installed application folder.'}
    if($destination.Equals([IO.Path]::GetPathRoot($destination).TrimEnd('\'),[StringComparison]::OrdinalIgnoreCase)){throw 'Choose a dedicated application folder, not a drive root.'}
    $phase='Validating the complete package'
    $manifest=Get-Content -LiteralPath (Join-Path $source 'package-manifest.json') -Raw | ConvertFrom-Json
    foreach($entry in $manifest.files){
        $path=Get-ChildPath $source $entry.path
        if(-not(Test-Path -LiteralPath $path -PathType Leaf)){throw "Missing package file: $path"}
        if((Get-Item -LiteralPath $path).Length -ne $entry.bytes -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $entry.sha256){throw "Damaged package file: $path"}
    }
    if(-not($manifest.files | Where-Object path -eq 'Tentamus Lab Assistant.exe')){throw 'Package does not contain the Rust application.'}
    $applicationFiles=@($manifest.files | Where-Object {$_.install -ne $false -and $_.path -notlike 'WebView2/*'})
    $oldReceipt=$null
    $receiptPath=Join-Path $destination 'installed-files.json'
    if(Test-Path -LiteralPath $receiptPath){
        $candidate=Get-Content -LiteralPath $receiptPath -Raw | ConvertFrom-Json
        if($candidate.installDirectory -and [IO.Path]::GetFullPath($candidate.installDirectory).TrimEnd('\').Equals($destination,[StringComparison]::OrdinalIgnoreCase)){$oldReceipt=$candidate}
    }
    $phase='Checking installation folder write access'
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    $probe=Get-ChildPath $destination ('.setup-write-'+[guid]::NewGuid().ToString()+'.tmp')
    try {[IO.File]::WriteAllText($probe,'write test')} finally {if(Test-Path -LiteralPath $probe){Remove-Item -LiteralPath $probe -Force}}
    if(-not $PreviousDirectory -and -not $NoIntegration){
        $registered=(Get-ItemProperty -LiteralPath 'HKCU:\Software\VietNQFileTool' -Name InstallDir -ErrorAction SilentlyContinue).InstallDir
        $location=Join-Path $env:LOCALAPPDATA 'VietNQFileTool-SetupLogs/install-location.json'
        if(Test-Path -LiteralPath $location){try {$registered=(Get-Content -LiteralPath $location -Raw | ConvertFrom-Json).installDirectory}catch{}}
        $PreviousDirectory=if($registered){$registered}elseif(Test-Path -LiteralPath 'C:\VietNQFileTool\VietNQFileBridge.exe'){'C:\VietNQFileTool'}else{Join-Path $env:LOCALAPPDATA 'VietNQFileTool'}
        try {
            $live=Invoke-RestMethod -Uri 'http://127.0.0.1:47892/api/ping' -TimeoutSec 2
            $liveFolder=if($live.installDirectory){$live.installDirectory}elseif($live.extDir){Split-Path $live.extDir -Parent}else{$null}
            if($live.ok -and $live.engine -eq 'rust' -and $liveFolder){
                $liveExecutables=@('Tentamus Lab Assistant.exe','VietNQFileBridge.exe') | ForEach-Object {Join-Path ([IO.Path]::GetFullPath($liveFolder)) $_}
                $owner=Get-Process -Name 'Tentamus Lab Assistant',VietNQFileBridge -ErrorAction SilentlyContinue | Where-Object {$_.Path -and $liveExecutables -contains $_.Path}
                if($owner){$PreviousDirectory=$liveFolder;Write-SetupLog "Detected running application in: $liveFolder"}
            }
        }catch {Write-SetupLog 'No running Bridge was detected before installation.'}
    }
    $previous=if($PreviousDirectory){[IO.Path]::GetFullPath($PreviousDirectory).TrimEnd('\')}else{$destination}
    $previousExecutables=@('Tentamus Lab Assistant.exe','VietNQFileBridge.exe') | ForEach-Object {Join-Path $previous $_}
    $knownPrevious=@($previousExecutables | Where-Object {Test-Path -LiteralPath $_ -PathType Leaf}).Count -gt 0
    . (Join-Path $source 'extension_update.ps1')
    if(-not $NoIntegration){
        $registeredExtensionPaths=@(Get-TentamusExtensionPaths)
        $priorTargets=@($oldReceipt.extensionTargets)
        $previousReceiptPath=Join-Path $previous 'installed-files.json'
        if($knownPrevious -and (Test-Path -LiteralPath $previousReceiptPath)){
            $previousReceipt=[IO.File]::ReadAllText($previousReceiptPath) | ConvertFrom-Json
            if($previousReceipt.installDirectory -and [IO.Path]::GetFullPath($previousReceipt.installDirectory).TrimEnd('\').Equals($previous,[StringComparison]::OrdinalIgnoreCase)){$priorTargets+=@($previousReceipt.extensionTargets)}
        }
        foreach($candidate in @((Join-Path $previous 'Tentamus_Lab_Assistant_Extension'),(Join-Path $previous 'VietNQ_Arito_Extension'))+$priorTargets){
            if(-not $candidate){continue}
            $candidateManifest=Join-Path $candidate 'manifest.json'
            if((Test-Path -LiteralPath $candidateManifest) -and (Test-TentamusExtension ([IO.File]::ReadAllText($candidateManifest) | ConvertFrom-Json))){$registeredExtensionPaths+=@($candidate)}
        }
    }
    $phase='Checking or installing Microsoft WebView2'
    & (Join-Path $source 'ensure_webview2.ps1') -SourceDirectory $source | ForEach-Object {Write-SetupLog $_}
    $previousSnapshot=$null
    $worker=Join-Path $source 'Tentamus Lab Assistant Updater.exe'
    $backupRoot=if($oldReceipt -and (Test-Path -LiteralPath $targetExe)){$destination}else{$previous}
    if((Test-Path -LiteralPath (Join-Path $backupRoot 'installed-files.json')) -and (Test-Path -LiteralPath (Join-Path $backupRoot 'Tentamus Lab Assistant.exe')) -and (Test-Path -LiteralPath $worker)){
        $phase='Saving the previous installed version'
        $previousSnapshot=(& $worker --snapshot $backupRoot $destination | Out-String).Trim()
        if($LASTEXITCODE -ne 0 -or $previousSnapshot -notmatch '^[0-9a-f]{64}$'){throw 'Could not save the previous installed version. Its files have been left in place.'}
        Write-SetupLog "Previous version saved in [$destination\VersionHistory]."
    }
    $phase='Stopping the installed application and waiting for file release'
    Get-Process -Name 'Tentamus Lab Assistant',VietNQFileBridge -ErrorAction SilentlyContinue | Where-Object {
        $_.Path -and ([IO.Path]::GetFullPath($_.Path).Equals($targetExe,[StringComparison]::OrdinalIgnoreCase) -or
            ($knownPrevious -and $previousExecutables -contains [IO.Path]::GetFullPath($_.Path)))
    } | ForEach-Object {Stop-Process -Id $_.Id -Force -ErrorAction Stop;if(-not $_.WaitForExit(15000)){throw "Installed application did not stop (PID $($_.Id))."}}
    if(Test-Path -LiteralPath $targetExe){
        $rollback=Get-ChildPath $destination ('Tentamus Lab Assistant.previous-'+[guid]::NewGuid().ToString()+'.exe')
        Copy-Item -LiteralPath $targetExe -Destination $rollback -ErrorAction Stop
    }
    $phase='Preserving configuration when changing the installation folder'
    if($knownPrevious -and -not $previous.Equals($destination,[StringComparison]::OrdinalIgnoreCase) -and
        -not(Test-Path -LiteralPath (Join-Path $destination 'config.ini'))){
        foreach($relative in @('config.ini','PDFRenamer/rules.json','rename_undo.json')){
            $from=Get-ChildPath $previous $relative;$to=Get-ChildPath $destination $relative
            if((Test-Path -LiteralPath $from -PathType Leaf) -and -not(Test-Path -LiteralPath $to)){
                New-Item -ItemType Directory -Force -Path (Split-Path $to -Parent) | Out-Null
                Copy-Item -LiteralPath $from -Destination $to -ErrorAction Stop
                Write-SetupLog "Preserved $relative from the previous installation."
            }
        }
    }
    $fresh=-not(Test-Path -LiteralPath (Join-Path $destination 'config.ini'))
    $phase='Installing native PDF and OCR resources'
    & (Join-Path $source 'install_native.ps1') -SourceDirectory $source -InstallDirectory $destination | ForEach-Object {Write-SetupLog $_}
    $phase='Copying and verifying application and Chrome/Edge extension'
    foreach($entry in $applicationFiles){
        if($entry.path -like 'PDFRenamer/*' -or $entry.path -like 'Tentamus_Lab_Assistant_Extension/*'){continue}
        Copy-Checked $entry.path $entry.sha256
    }
    $phase='Updating extension in the folders registered with Chrome/Edge'
    $targets=@((Join-Path $destination 'Tentamus_Lab_Assistant_Extension'))+$registeredExtensionPaths
    $extensionTransaction=Update-TentamusExtension -SourceDirectory (Join-Path $source 'Tentamus_Lab_Assistant_Extension') -Targets $targets -BackupDirectory (Join-Path $source ('extension-rollback-'+[guid]::NewGuid().ToString('N')))
    foreach($path in $extensionTransaction.targets){Write-SetupLog "Extension updated in place: $path"}
    # Native installer preserves the user's rules. Verify every other native file too.
    foreach($entry in $applicationFiles | Where-Object {$_.path -like 'PDFRenamer/*' -and $_.path -ne 'PDFRenamer/rules.json'}){
        $path=Get-ChildPath $destination $entry.path
        if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $entry.sha256){throw "Installed native resource verification failed: $path"}
    }
    if($fresh){Copy-Item -LiteralPath (Join-Path $source 'config.ini.sample') -Destination (Join-Path $destination 'config.ini') -ErrorAction Stop}
    $installedFiles=@($applicationFiles | ForEach-Object path)
    $receipt=[pscustomobject]@{version=$manifest.version;edition=$manifest.edition;installDirectory=$destination;files=$installedFiles}
    $receipt | Add-Member NoteProperty extensionTargets $extensionTransaction.targets
    if(-not $NoLaunch){
        $phase='Starting the installed Rust application'
        $startedProcess=Start-Process -FilePath $targetExe -ArgumentList '--background' -WorkingDirectory $destination -WindowStyle Hidden -PassThru -ErrorAction Stop
        $deadline=(Get-Date).AddSeconds(20);$ready=$false
        do {
            try {$ping=Invoke-RestMethod -Uri 'http://127.0.0.1:47892/api/ping' -TimeoutSec 1;if($ping.ok -and $ping.version -eq $manifest.version -and $ping.installDirectory -and [IO.Path]::GetFullPath($ping.installDirectory).TrimEnd('\').Equals($destination,[StringComparison]::OrdinalIgnoreCase)){$ready=$true;break}}catch{}
            Start-Sleep -Milliseconds 200
        } while((Get-Date) -lt $deadline)
        if(-not $ready){throw "The installed application did not start in [$destination]. Port 47892 reports [$($ping.installDirectory)]. See the Setup log."}
    }
    if(-not $NoIntegration){
        try {New-Item -Path 'HKCU:\Software\VietNQFileTool' -Force | Out-Null;Set-ItemProperty -LiteralPath 'HKCU:\Software\VietNQFileTool' -Name InstallDir -Value $destination -ErrorAction Stop}
        catch {$warnings.Add('Could not save installation folder preference: '+$_.Exception.Message)}
        $phase='Creating user shortcuts and preserving startup preference'
        try {
            . (Join-Path $source 'desktop_integration.ps1')
            $desktop=Install-DesktopLauncher -InstallDirectory $destination
            $desktopExe=$desktop.path
            $desktopHash=$desktop.sha256
            $receipt|Add-Member -NotePropertyName desktopLauncher -NotePropertyValue $desktopExe -Force
            $receipt|Add-Member -NotePropertyName desktopLauncherSha256 -NotePropertyValue $desktopHash -Force
            Write-SetupLog "Desktop EXE created and verified: $desktopExe"
        } catch {throw ('Desktop EXE could not be created: '+$_.Exception.Message)}
        try {
            $key='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
            $existing=(Get-ItemProperty -LiteralPath $key -Name VietNQFileBridge -ErrorAction SilentlyContinue).VietNQFileBridge
            $branded=(Get-ItemProperty -LiteralPath $key -Name 'Tentamus Lab Assistant' -ErrorAction SilentlyContinue).'Tentamus Lab Assistant'
            if($fresh -or $existing -or $branded){New-Item -Path $key -Force | Out-Null;Set-ItemProperty -LiteralPath $key -Name 'Tentamus Lab Assistant' -Value ('"'+$targetExe+'" --background') -ErrorAction Stop;Remove-ItemProperty -LiteralPath $key -Name VietNQFileBridge -ErrorAction SilentlyContinue}
        } catch {$warnings.Add('Windows startup was not changed (policy/permission): '+$_.Exception.Message)}
    }
    $phase='Archiving obsolete installer, OCR and extension files'
    $obsolete=@('1_Chay_Cai_Dat.bat','2_Cai_Extension_Chrome_Edge.bat','Go_Cai_Dat.bat','setup.ps1','desktop_integration.ps1','uninstall.ps1','ensure_webview2.ps1','install_native.ps1','config.ini.sample','HUONG_DAN_CAI_DAT.txt','PDFRenamer/HUONG_DAN_WEB.txt','PDFRenamer/README_V13.md')
    if($oldReceipt){
        $obsolete+=@($oldReceipt.files | Where-Object {
            $_ -like 'VietNQ_Arito_Extension/*' -or $_ -match '^PDFRenamer/tesseract-ocr/[^/\\:]+\.dll$'
        })
    }
    foreach($relative in $obsolete){
        if(-not $oldReceipt -or $oldReceipt.files -notcontains $relative -or $installedFiles -contains $relative){continue}
        $oldFile=Get-ChildPath $destination $relative
        if(@($registeredExtensionPaths | Where-Object {$oldFile.StartsWith($_.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)}).Count){continue}
        if(Test-Path -LiteralPath $oldFile -PathType Leaf){
            $backup=Join-Path (Split-Path $LogPath -Parent) ('legacy-install-files/'+[guid]::NewGuid().ToString()+'/'+$relative)
            New-Item -ItemType Directory -Force -Path (Split-Path $backup -Parent) | Out-Null
            Move-Item -LiteralPath $oldFile -Destination $backup -ErrorAction Stop
            $archivedFiles+=@{original=$oldFile;backup=$backup}
            Write-SetupLog "Archived obsolete program file: $relative"
        }
    }
    $oldExtension=Get-ChildPath $destination 'VietNQ_Arito_Extension'
    if($oldReceipt -and (Test-Path -LiteralPath $oldExtension -PathType Container)){
        # Empty-directory deletion only; preserve any unrecorded user files.
        try {[IO.Directory]::Delete($oldExtension,$false)}catch{}
    }
    $receipt | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $receiptPath -Encoding UTF8
    Complete-TentamusExtensionUpdate $extensionTransaction
    foreach($warning in $warnings){Write-SetupLog ('WARNING: '+$warning)}
    if($rollback -and (Test-Path -LiteralPath $rollback)){Remove-Item -LiteralPath $rollback -Force}
    Write-SetupLog "SUCCESS: version $($manifest.version) installed and verified. Extension: $(Join-Path $destination 'Tentamus_Lab_Assistant_Extension')"
    Write-SetupLog "Setup log: $LogPath"
    exit 0
} catch {
    $message="FAILED during [$phase]: $($_.Exception.Message)"
    try {Write-SetupLog $message;Write-SetupLog 'Setup did not complete. No success message will be shown. Configuration and rules were preserved.'}catch{Write-Output $message}
    if($extensionTransaction){Undo-TentamusExtensionUpdate $extensionTransaction}
    for($index=$archivedFiles.Count-1;$index -ge 0;$index--){
        $archived=$archivedFiles[$index]
        if((Test-Path -LiteralPath $archived.backup) -and -not(Test-Path -LiteralPath $archived.original)){
            try {
                New-Item -ItemType Directory -Force -Path (Split-Path $archived.original -Parent) | Out-Null
                Move-Item -LiteralPath $archived.backup -Destination $archived.original -ErrorAction Stop
            }catch {Write-Output ('Restore archived file: '+$_.Exception.Message)}
        }
    }
    if($rollback -and (Test-Path -LiteralPath $rollback)){
        if($startedProcess -and -not $startedProcess.HasExited){try{Stop-Process -Id $startedProcess.Id -Force -ErrorAction Stop;$startedProcess.WaitForExit()}catch{Write-Output $_.Exception.Message}}
        try {Copy-Item -LiteralPath $rollback -Destination $targetExe -Force -ErrorAction Stop;Remove-Item -LiteralPath $rollback -Force;Write-SetupLog 'Restored the previous application EXE.'}catch{Write-Output ('Rollback: '+$_.Exception.Message)}
    }
    if($previousSnapshot -and $rollback -and $backupRoot -eq $destination){
        & $worker --restore-stopped $destination $previousSnapshot | Out-Null
        if($LASTEXITCODE -eq 0){Write-SetupLog 'Restored saved application files and extension.'}else{Write-SetupLog 'Could not restore every application file. The saved version is available in VersionHistory.'}
    }
    Write-Output "Log: $LogPath"
    exit 1
}
