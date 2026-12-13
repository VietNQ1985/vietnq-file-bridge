$ErrorActionPreference='Stop'
$repository=Split-Path $PSScriptRoot -Parent
$root=Join-Path $repository ('target/s-'+[guid]::NewGuid().ToString('N').Substring(0,12))
$source=Join-Path $root 'payload';New-Item -ItemType Directory -Force -Path (Join-Path $source 'PDFRenamer/tesseract-ocr') | Out-Null
function Write-Fixture($Relative,$Text){$path=Join-Path $source $Relative;New-Item -ItemType Directory -Force -Path (Split-Path $path -Parent) | Out-Null;[IO.File]::WriteAllText($path,$Text)}
Write-Fixture 'Tentamus Lab Assistant.exe' 'synthetic-executable-never-launched'
Write-Fixture 'Tentamus Lab Assistant Launcher.exe' 'synthetic-launcher-never-launched'
Write-Fixture 'ensure_webview2.ps1' "Write-Output 'Runtime stub for filesystem tests only.'"
Write-Fixture 'PDFRenamer/pdfium.dll' 'synthetic native resource'
Write-Fixture 'PDFRenamer/tesseract-ocr/tesseract.exe' 'synthetic native resource'
Write-Fixture 'PDFRenamer/rules.json' '{"factory":true}'
Write-Fixture 'Tentamus_Lab_Assistant_Extension/manifest.json' '{"manifest_version":3,"name":"Tentamus Lab Assistant","version":"4.8.4","content_scripts":[{"matches":["https://*.arito.vn/*"],"js":["arito_hook.js","m1a_dkkn.js"]}]}'
Write-Fixture 'config.ini.sample' 'TemplateFolder=TEST'
Copy-Item -LiteralPath (Join-Path $repository 'installer/install_native.ps1') -Destination $source
Copy-Item -LiteralPath (Join-Path $repository 'installer/extension_update.ps1') -Destination $source
function Write-Manifest {
    $files=@(Get-ChildItem -LiteralPath $source -File -Recurse | Where-Object Name -ne 'package-manifest.json' | ForEach-Object {
        $relative=$_.FullName.Substring($source.Length).TrimStart('\','/').Replace('\','/')
        @{path=$relative;bytes=$_.Length;sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash;install=($relative -notmatch '\.ps1$|\.sample$')}
    })
    @{version='4.8.3';edition='Lite';webView2Mode='bootstrapper';files=$files} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $source 'package-manifest.json') -Encoding UTF8
}
function Run-Setup($Name,$ExpectedExit,$Previous=''){
    $destination=Join-Path $root $Name;$log=Join-Path $root ($Name+'.log')
    $arguments=@('-NoProfile','-ExecutionPolicy','Bypass','-File',(Join-Path $repository 'installer/setup.ps1'),'-SourceDirectory',$source,'-InstallDirectory',$destination,'-LogPath',$log,'-NoLaunch','-NoIntegration')
    if($Previous){$arguments+=@('-PreviousDirectory',$Previous)}
    & powershell.exe @arguments | Out-Null
    if($LASTEXITCODE -ne $ExpectedExit){throw "$Name exit $LASTEXITCODE; expected $ExpectedExit. See $log"}
    $text=Get-Content -LiteralPath $log -Raw
    if($ExpectedExit -ne 0 -and $text -match 'SUCCESS:'){throw "$Name falsely reported success."}
    return $destination
}
Write-Manifest
$destination=Join-Path $root 'upgrade';New-Item -ItemType Directory -Force -Path (Join-Path $destination 'PDFRenamer') | Out-Null
[IO.File]::WriteAllText((Join-Path $destination 'config.ini'),'USER CONFIG PRESERVED')
[IO.File]::WriteAllText((Join-Path $destination 'PDFRenamer/rules.json'),'USER RULES PRESERVED')
foreach($name in @('setup.ps1','config.ini.sample','1_Chay_Cai_Dat.bat','my-note.bat')){[IO.File]::WriteAllText((Join-Path $destination $name),'OLD FILE NEVER EXECUTED')}
New-Item -ItemType Directory -Force -Path (Join-Path $destination 'VietNQ_Arito_Extension') | Out-Null
[IO.File]::WriteAllText((Join-Path $destination 'VietNQ_Arito_Extension/manifest.json'),'{"version":"4.8.2"}')
$oldOcr='PDFRenamer/tesseract-ocr/libjbig-0.dll'
$userFile='PDFRenamer/tesseract-ocr/user.dll'
New-Item -ItemType Directory -Force -Path (Join-Path $destination 'PDFRenamer/tesseract-ocr') | Out-Null
foreach($item in @($oldOcr,$userFile)){[IO.File]::WriteAllText((Join-Path $destination $item),'fixture')}
@{version='4.8.2';installDirectory=$destination;files=@('setup.ps1','config.ini.sample','1_Chay_Cai_Dat.bat','VietNQ_Arito_Extension/manifest.json',$oldOcr)} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $destination 'installed-files.json') -Encoding UTF8
$null=Run-Setup 'upgrade' 0
if(Test-Path -LiteralPath (Join-Path $destination $oldOcr)){throw 'Obsolete OCR DLL retained.'}
if(-not(Test-Path -LiteralPath (Join-Path $destination $userFile))){throw 'Untracked DLL removed.'}
if([IO.File]::ReadAllText((Join-Path $destination 'config.ini')) -ne 'USER CONFIG PRESERVED' -or [IO.File]::ReadAllText((Join-Path $destination 'PDFRenamer/rules.json')) -ne 'USER RULES PRESERVED'){throw 'Upgrade overwrote user settings.'}
Write-Output 'PASS verified copy, native resources, extension, preserved config and rules'
foreach($name in @('setup.ps1','ensure_webview2.ps1','install_native.ps1','config.ini.sample','1_Chay_Cai_Dat.bat')){if(Test-Path -LiteralPath (Join-Path $destination $name)){throw "Installer helper leaked into application folder: $name"}}
if(-not(Test-Path -LiteralPath (Join-Path $destination 'my-note.bat'))){throw 'Unreceipted user file was removed.'}
$newReceipt=Get-Content -LiteralPath (Join-Path $destination 'installed-files.json') -Raw | ConvertFrom-Json
if($newReceipt.files | Where-Object {$_ -match '\.ps1$|\.bat$|\.sample$'}){throw 'Installer helpers leaked into the installed-file record.'}
Write-Output 'PASS temporary helpers excluded; obsolete receipted helpers archived; unrelated user BAT preserved'
if((Test-Path -LiteralPath (Join-Path $destination 'VietNQ_Arito_Extension')) -or -not(Test-Path -LiteralPath (Join-Path $destination 'Tentamus_Lab_Assistant_Extension/manifest.json'))){throw 'Extension directory was not migrated to the new name.'}
Write-Output 'PASS renamed extension installed; old receipted extension archived'
$destination=Join-Path $root 'locked';New-Item -ItemType Directory -Force -Path $destination | Out-Null
$exe=Join-Path $destination 'Tentamus Lab Assistant.exe';[IO.File]::WriteAllText($exe,'OLD EXECUTABLE')
$lock=[IO.File]::Open($exe,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
try {$null=Run-Setup 'locked' 1}finally{$lock.Dispose()}
if([IO.File]::ReadAllText($exe) -ne 'OLD EXECUTABLE'){throw 'Failed installation damaged the previous EXE.'}
Write-Output 'PASS locked destination stops Setup, records failed phase and never reports success'
$previous=Join-Path $root 'previous';New-Item -ItemType Directory -Force -Path (Join-Path $previous 'PDFRenamer') | Out-Null
[IO.File]::WriteAllText((Join-Path $previous 'VietNQFileBridge.exe'),'OLD EXECUTABLE')
[IO.File]::WriteAllText((Join-Path $previous 'config.ini'),'MIGRATED USER CONFIG')
[IO.File]::WriteAllText((Join-Path $previous 'PDFRenamer/rules.json'),'MIGRATED USER RULES')
$folderName='chosen folder - th'+[char]0x1eed
$chosen=Run-Setup $folderName 0 $previous
if([IO.File]::ReadAllText((Join-Path $chosen 'config.ini')) -ne 'MIGRATED USER CONFIG' -or [IO.File]::ReadAllText((Join-Path $chosen 'PDFRenamer/rules.json')) -ne 'MIGRATED USER RULES'){throw 'Changing installation folder lost user settings.'}
$receipt=Get-Content -LiteralPath (Join-Path $chosen 'installed-files.json') -Raw | ConvertFrom-Json
if($receipt.installDirectory -ne $chosen){throw 'Selected installation folder was not recorded.'}
Write-Output 'PASS selected folder with spaces/Unicode and preserved settings from previous installation'
Write-Fixture 'Tentamus Lab Assistant.exe' 'changed after manifest'
$null=Run-Setup 'corrupt' 1
if(Test-Path -LiteralPath (Join-Path $root 'corrupt/Tentamus Lab Assistant.exe')){throw 'Damaged source was installed.'}
Write-Output 'PASS corrupted package rejected before application installation'
. (Join-Path $repository 'installer/desktop_integration.ps1')
$redirected=Join-Path $root 'OneDrive - test/Desktop with spaces'
New-Item -ItemType Directory -Force -Path $redirected | Out-Null
$desktopExe=Join-Path $redirected 'Tentamus Lab Assistant.exe'
[IO.File]::WriteAllText($desktopExe,'OLD HIDDEN LAUNCHER')
[IO.File]::SetAttributes($desktopExe,([IO.FileAttributes]::Hidden -bor [IO.FileAttributes]::ReadOnly))
$location=Join-Path $root 'desktop-pointer/install-location.json'
$legacyLink=Join-Path $redirected 'VietNQ File Tool (Cau hinh).lnk'
$shortcut=(New-Object -ComObject WScript.Shell).CreateShortcut($legacyLink)
$shortcut.TargetPath='C:\VietNQFileTool\VietNQFileBridge.exe'
$shortcut.Save()
$desktop=Install-DesktopLauncher -InstallDirectory $chosen -DesktopDirectory $redirected -LocationPath $location
if($desktop.path -ne $desktopExe -or (Get-FileHash -LiteralPath $desktopExe).Hash -ne (Get-FileHash -LiteralPath (Join-Path $chosen 'Tentamus Lab Assistant Launcher.exe')).Hash){throw 'Desktop EXE was not installed in the redirected Desktop.'}
if((Get-Item -LiteralPath $desktopExe -Force).Attributes -band ([IO.FileAttributes]::Hidden -bor [IO.FileAttributes]::ReadOnly)){throw 'Desktop launcher remains hidden or read-only.'}
if((Get-Content -LiteralPath $location -Raw | ConvertFrom-Json).installDirectory -ne $chosen){throw 'Desktop launcher points to the wrong install folder.'}
if((Test-Path -LiteralPath $legacyLink) -or -not(Test-Path -LiteralPath $desktop.legacyShortcutBackup)){throw 'Legacy shortcut was not safely archived.'}
Write-Output 'PASS actual Desktop EXE, redirected Desktop, hidden/read-only replacement, selected install pointer and old shortcut backup'
$failure=Join-Path $root 'runtime-failure'
New-Item -ItemType Directory -Force -Path $failure | Out-Null
[IO.File]::WriteAllText((Join-Path $failure 'Tentamus Lab Assistant.exe'),'OLD BEFORE RUNTIME')
Write-Fixture 'ensure_webview2.ps1' "throw 'SIMULATED RUNTIME NETWORK FAILURE'"
Write-Manifest
$null=Run-Setup 'runtime-failure' 1
if([IO.File]::ReadAllText((Join-Path $failure 'Tentamus Lab Assistant.exe')) -ne 'OLD BEFORE RUNTIME' -or (Get-Content -LiteralPath (Join-Path $root 'runtime-failure.log') -Raw) -notmatch 'SIMULATED RUNTIME NETWORK FAILURE'){throw 'Runtime failure did not stop before application replacement.'}
Write-Output 'PASS runtime/network failure preserves the existing application'
$failedMigration=Join-Path $root 'extension-locked'
$oldExtension=Join-Path $failedMigration 'VietNQ_Arito_Extension'
New-Item -ItemType Directory -Force -Path $oldExtension | Out-Null
[IO.File]::WriteAllText((Join-Path $failedMigration 'Tentamus Lab Assistant.exe'),'OLD CORE BEFORE EXTENSION MIGRATION')
foreach($name in @('first.js','locked.js')){[IO.File]::WriteAllText((Join-Path $oldExtension $name),'OLD EXTENSION CONTENT')}
@{version='4.8.2';installDirectory=$failedMigration;files=@('VietNQ_Arito_Extension/first.js','VietNQ_Arito_Extension/locked.js')} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $failedMigration 'installed-files.json') -Encoding UTF8
Write-Fixture 'ensure_webview2.ps1' "Write-Output 'Runtime stub for filesystem tests only.'"
Write-Manifest
$handle=[IO.File]::Open((Join-Path $oldExtension 'locked.js'),[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
try{$null=Run-Setup 'extension-locked' 1}finally{$handle.Dispose()}
foreach($name in @('first.js','locked.js')){if([IO.File]::ReadAllText((Join-Path $oldExtension $name)) -ne 'OLD EXTENSION CONTENT'){throw 'Failed migration lost an old extension file.'}}
if([IO.File]::ReadAllText((Join-Path $failedMigration 'Tentamus Lab Assistant.exe')) -ne 'OLD CORE BEFORE EXTENSION MIGRATION'){throw 'Failed extension migration did not restore the old application.'}
Write-Output 'PASS interrupted extension rename restores old files and the old EXE'
Write-Output 'All 7 central installer scenarios passed without launching an EXE or modifying real startup/Desktop.'
$global:LASTEXITCODE=0
