param([string]$InstallDirectory=$PSScriptRoot,[switch]$Confirmed)
$ErrorActionPreference='Stop'
$nativeModules=Join-Path $PSHOME 'Modules'
$env:PSModulePath=$nativeModules+';'+$env:PSModulePath
foreach($module in @('Microsoft.PowerShell.Utility','Microsoft.PowerShell.Management','Microsoft.PowerShell.Security')){Import-Module (Join-Path $nativeModules $module) -ErrorAction Stop}
$root=[IO.Path]::GetFullPath($InstallDirectory).TrimEnd('\')
$receiptPath=Join-Path $root 'installed-files.json'
$receipt=Get-Content -LiteralPath $receiptPath -Raw | ConvertFrom-Json
if(-not [IO.Path]::GetFullPath($receipt.installDirectory).TrimEnd('\').Equals($root,[StringComparison]::OrdinalIgnoreCase) -or
    $root.Equals([IO.Path]::GetPathRoot($root).TrimEnd('\'),[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid application installation record.'}
Write-Output "Go cai dat ung dung tai: $root"
Write-Output 'Giu config.ini, rules.json, cache va du lieu nguoi dung.'
if(-not $Confirmed -and (Read-Host 'Tiep tuc? Y/N') -ne 'Y'){return}
$exe=Join-Path $root 'Tentamus Lab Assistant.exe'
$executables=@($exe,(Join-Path $root 'VietNQFileBridge.exe'))
Get-Process -Name 'Tentamus Lab Assistant',VietNQFileBridge -ErrorAction SilentlyContinue | Where-Object {$_.Path -and $executables -contains $_.Path} | ForEach-Object {Stop-Process -Id $_.Id -Force;$_.WaitForExit()}
$runKey='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
foreach($name in @('Tentamus Lab Assistant','VietNQFileBridge')){
    $run=(Get-ItemProperty -LiteralPath $runKey -Name $name -ErrorAction SilentlyContinue).$name
    foreach($installedExe in $executables){if($run -and ($run.StartsWith('"'+$installedExe+'"',[StringComparison]::OrdinalIgnoreCase) -or $run.Equals($installedExe,[StringComparison]::OrdinalIgnoreCase))){Remove-ItemProperty -LiteralPath $runKey -Name $name -ErrorAction Stop}}
}
$registered=(Get-ItemProperty -LiteralPath 'HKCU:\Software\VietNQFileTool' -Name InstallDir -ErrorAction SilentlyContinue).InstallDir
$location=Join-Path $env:LOCALAPPDATA 'VietNQFileTool-SetupLogs/install-location.json'
if(Test-Path -LiteralPath $location){try{$registered=(Get-Content -LiteralPath $location -Raw | ConvertFrom-Json).installDirectory}catch{}}
if($registered -and $registered.Equals($root,[StringComparison]::OrdinalIgnoreCase)){Remove-ItemProperty -LiteralPath 'HKCU:\Software\VietNQFileTool' -Name InstallDir}
$link=Join-Path ([Environment]::GetFolderPath('Desktop')) 'VietNQ File Tool (Cau hinh).lnk'
if(Test-Path -LiteralPath $link){$shortcut=(New-Object -ComObject WScript.Shell).CreateShortcut($link);if($shortcut.TargetPath.Equals($exe,[StringComparison]::OrdinalIgnoreCase)){Remove-Item -LiteralPath $link -Force}}
if($registered -and $registered.Equals($root,[StringComparison]::OrdinalIgnoreCase) -and $receipt.desktopLauncher -and (Test-Path -LiteralPath $receipt.desktopLauncher -PathType Leaf) -and
    (Get-FileHash -LiteralPath $receipt.desktopLauncher -Algorithm SHA256).Hash -eq $receipt.desktopLauncherSha256){Remove-Item -LiteralPath $receipt.desktopLauncher -Force}
foreach($relative in $receipt.files){
    if($relative -in @('config.ini','PDFRenamer/rules.json','uninstall.ps1','Go_Cai_Dat.bat')){continue}
    $path=[IO.Path]::GetFullPath((Join-Path $root $relative))
    if(-not $path.StartsWith($root+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid installed file path.'}
    if(Test-Path -LiteralPath $path -PathType Leaf){Remove-Item -LiteralPath $path -Force}
}
Remove-Item -LiteralPath $receiptPath -Force
Write-Output 'Da go cac file chuong trinh; giu cau hinh va du lieu. Go extension trong Chrome/Edge neu khong su dung nua.'
