param([Parameter(Mandatory=$true)][string]$Root,[Parameter(Mandatory=$true)][string]$Payload)
$ErrorActionPreference='Stop'
$nativeModules=Join-Path $PSHOME 'Modules'
$env:PSModulePath=$nativeModules+';'+$env:PSModulePath
foreach($module in @('Microsoft.PowerShell.Utility','Microsoft.PowerShell.Management','Microsoft.PowerShell.Security')){Import-Module (Join-Path $nativeModules $module) -ErrorAction Stop}
. (Join-Path $PSScriptRoot 'extension_update.ps1')
$rootPath=[IO.Path]::GetFullPath($Root).TrimEnd('\')
$manifest=Get-Content -Raw -LiteralPath (Join-Path $Payload 'package-manifest.json')|ConvertFrom-Json
$receiptPath=Join-Path $rootPath 'installed-files.json'
$receipt=Get-Content -Raw -LiteralPath $receiptPath|ConvertFrom-Json
if(-not $rootPath.Equals([IO.Path]::GetFullPath($receipt.installDirectory).TrimEnd('\'),[StringComparison]::OrdinalIgnoreCase)){throw 'Wrong installation directory.'}
function Check-Path([string]$Path) {
    $cursor=[IO.FileInfo]::new([IO.Path]::GetFullPath($Path))
    while($cursor){
        if((Test-Path -LiteralPath $cursor.FullName) -and ((Get-Item -Force -LiteralPath $cursor.FullName).Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Linked file or directory: $Path"}
        if($cursor -is [IO.FileInfo]){$cursor=$cursor.Directory}else{$cursor=$cursor.Parent}
    }
}
function Program-Path([string]$relative){
    $full=[IO.Path]::GetFullPath((Join-Path $rootPath $relative))
    if(-not $full.StartsWith($rootPath+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid installation path.'}
    Check-Path $full
    return $full
}
$journal=New-Object 'System.Collections.Generic.List[object]'
$extension=$null
function Remember([string]$path){
    Check-Path $path
    $backup=$null
    if(Test-Path -LiteralPath $path -PathType Leaf){
        $backup=Join-Path $PSScriptRoot ([guid]::NewGuid().ToString()+'.bak')
        Copy-Item -LiteralPath $path -Destination $backup
    }
    $journal.Add(@{path=$path;backup=$backup})
}
try{
    foreach($entry in $manifest.files){
        if($entry.path -like 'Tentamus_Lab_Assistant_Extension/*'){continue}
        $to=Program-Path $entry.path
        $from=Join-Path $Payload $entry.path
        Remember $to
        New-Item -ItemType Directory -Force -Path (Split-Path $to -Parent)|Out-Null
        Copy-Item -LiteralPath $from -Destination $to -Force
        if((Get-FileHash -LiteralPath $to).Hash -ne $entry.sha256){throw "File verification failed: $to"}
    }
    $targets=@((Join-Path $rootPath 'Tentamus_Lab_Assistant_Extension'))+@($receipt.extensionTargets|Where-Object {$_})
    foreach($target in $targets){Check-Path $target;foreach($entry in $manifest.files|Where-Object path -like 'Tentamus_Lab_Assistant_Extension/*'){Check-Path (Join-Path $target ($entry.path.Substring('Tentamus_Lab_Assistant_Extension/'.Length)))}}
    $extension=Update-TentamusExtension -SourceDirectory (Join-Path $Payload 'Tentamus_Lab_Assistant_Extension') -Targets $targets -BackupDirectory (Join-Path $PSScriptRoot 'extension-journal')
    $files=@($manifest.files|ForEach-Object path)
    foreach($old in $receipt.files){
        if($files -contains $old){continue}
        if($old -eq 'PDFRenamer/rules.json' -or $old -eq 'Tentamus Lab Assistant Updater.exe'){$files+=@($old);continue}
        if($old -notmatch '^(NOTICES/|PDFRenamer/(licenses/|tesseract-ocr/)|Tentamus_Lab_Assistant_Extension/)'){continue}
        $destinations=if($old.StartsWith('Tentamus_Lab_Assistant_Extension/')){foreach($target in ($targets|Select-Object -Unique)){
            $targetRoot=[IO.Path]::GetFullPath($target).TrimEnd('\')+'\'
            $p=[IO.Path]::GetFullPath((Join-Path $targetRoot $old.Substring('Tentamus_Lab_Assistant_Extension/'.Length)))
            if(-not $p.StartsWith($targetRoot,[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid extension path.'}
            $p
        }}else{Program-Path $old}
        foreach($p in $destinations){if(Test-Path -LiteralPath $p -PathType Leaf){Remember $p;Remove-Item -LiteralPath $p -Force}}
    }
    if($receipt.desktopLauncher){
        $desktopExe=Join-Path ([Environment]::GetFolderPath('Desktop')) 'Tentamus Lab Assistant.exe'
        if(-not $desktopExe.Equals($receipt.desktopLauncher,[StringComparison]::OrdinalIgnoreCase)){throw 'Desktop location changed. Run Setup to repair the launcher.'}
        Remember $desktopExe
        Copy-Item -LiteralPath (Join-Path $rootPath 'Tentamus Lab Assistant Launcher.exe') -Destination $desktopExe -Force
        $receipt.desktopLauncherSha256=(Get-FileHash -LiteralPath $desktopExe).Hash
    }
    Remember $receiptPath
    $receipt.files=$files
    $receipt.version=$manifest.version
    $receipt|ConvertTo-Json -Depth 8|Set-Content -Encoding UTF8 -LiteralPath $receiptPath
    Complete-TentamusExtensionUpdate $extension -Rollback
    $uninstall='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\TentamusLabAssistant'
    if((Get-ItemProperty -LiteralPath $uninstall -ErrorAction SilentlyContinue).InstallLocation -eq $rootPath){Set-ItemProperty -LiteralPath $uninstall -Name DisplayVersion -Value $manifest.version}
}catch{
    $original=$_.Exception.Message
    if($extension){Undo-TentamusExtensionUpdate $extension}
    for($i=$journal.Count-1;$i -ge 0;$i--){
        $change=$journal[$i]
        if($change.backup){Copy-Item -LiteralPath $change.backup -Destination $change.path -Force}
        elseif(Test-Path -LiteralPath $change.path -PathType Leaf){Remove-Item -LiteralPath $change.path -Force}
    }
    throw $original
}
