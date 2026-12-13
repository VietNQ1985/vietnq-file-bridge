param([string]$OutputDirectory=(Join-Path $PSScriptRoot '../dist'),[string]$CompilerDirectory='',[switch]$CompatibilityZip,[switch]$IncludeWebView2,[switch]$StageOnly)
$ErrorActionPreference='Stop'
$repository=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
. (Join-Path $repository 'pdf-renamer/check_tesseract.ps1')
Assert-TesseractPackage (Join-Path $repository 'target/native/PDFRenamer')
# A version-only release does not change dependency licenses.
$lock=[IO.File]::ReadAllText((Join-Path $repository 'Cargo.lock')).Replace("`r`n","`n")
$lock=$lock -creplace '(name = "vietnq-file-bridge"\nversion = )"[^"]+"','$1"APP"'
$encodedLock=[IO.MemoryStream]::new([Text.Encoding]::UTF8.GetBytes($lock))
try { $fingerprint=(Get-FileHash -InputStream $encodedLock -Algorithm SHA256).Hash }
finally { $encodedLock.Dispose() }
$rustNotices=Join-Path $repository 'assets/Rust-licenses.txt'
if (-not (Select-String -LiteralPath $rustNotices -SimpleMatch "Cargo.lock SHA-256 (application version normalized) $fingerprint" -Quiet)) {
    throw 'Rust notices missing or stale. Run python installer/collect_notices.py and review changes.'
}
$compressedUi=[IO.File]::OpenRead((Join-Path $repository 'assets/viewer_v2.html.gz'))
try{
    $decoder=New-Object IO.Compression.GZipStream($compressedUi,[IO.Compression.CompressionMode]::Decompress)
    try{$decodedUi=New-Object IO.MemoryStream;$decoder.CopyTo($decodedUi);$decodedBytes=$decodedUi.ToArray();$decodedUi.Dispose()}finally{$decoder.Dispose()}
}finally{$compressedUi.Dispose()}
if([Convert]::ToBase64String($decodedBytes) -cne [Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $repository 'assets/viewer_v2.html')))){throw 'Embedded UI gzip is stale. Rebuild it and the Rust release before packaging.'}
$version=(Select-String -LiteralPath (Join-Path $repository 'Cargo.toml') -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$binary=Join-Path $repository 'target/release/tentamus-lab-assistant.exe'
$binaryVersion=(& $binary --version | Out-String).Trim()
if($binaryVersion -ne $version){throw "Release EXE version '$binaryVersion' does not match source '$version'. Build the release before packaging."}
$setupBinary=Join-Path $repository 'target/release/tentamus-lab-assistant-setup.exe'
$setupBinaryVersion=(& $setupBinary --version | Out-String).Trim()
if($setupBinaryVersion -ne $version){throw "Release Setup worker version '$setupBinaryVersion' does not match source '$version'. Build the release before packaging."}
$updaterBinary=Join-Path $repository 'target/release/tentamus-lab-assistant-updater.exe'
if(-not(Test-Path -LiteralPath $updaterBinary -PathType Leaf)){throw 'Release Updater binary is missing. Build the release before packaging.'}
$output=[IO.Path]::GetFullPath($OutputDirectory);New-Item -ItemType Directory -Force -Path $output | Out-Null
$edition=if($IncludeWebView2){'Full'}else{'Lite'}
$payload=Join-Path $repository ('target/installer/Tentamus_Lab_Assistant_v'+$version+'_'+$edition)
# A fresh version folder avoids nesting resource directories on rebuilds.
if(Test-Path -LiteralPath $payload){
    $allowed=[IO.Path]::GetFullPath((Join-Path $repository 'target/installer')).TrimEnd('\')+'\'
    if(-not [IO.Path]::GetFullPath($payload).StartsWith($allowed,[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid installer staging path.'}
    Remove-Item -LiteralPath $payload -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $payload | Out-Null
function Copy-Tree([string]$From,[string]$To,[string[]]$Exclude=@()){
    New-Item -ItemType Directory -Force -Path $To | Out-Null
    Get-ChildItem -LiteralPath $From -File -Recurse | ForEach-Object {
        $relative=$_.FullName.Substring($From.Length).TrimStart('\','/');$target=Join-Path $To $relative
        if($Exclude -contains $relative){return}
        New-Item -ItemType Directory -Force -Path (Split-Path $target -Parent) | Out-Null
        Copy-Item -LiteralPath $_.FullName -Destination $target -Force
    }
}
Copy-Item -LiteralPath (Join-Path $repository 'target/release/tentamus-lab-assistant.exe') -Destination (Join-Path $payload 'Tentamus Lab Assistant.exe')
Copy-Item -LiteralPath (Join-Path $repository 'target/release/tentamus-lab-assistant-launcher.exe') -Destination (Join-Path $payload 'Tentamus Lab Assistant Launcher.exe')
Copy-Item -LiteralPath (Join-Path $repository 'target/release/tentamus-lab-assistant-updater.exe') -Destination (Join-Path $payload 'Tentamus Lab Assistant Updater.exe')
Copy-Item -LiteralPath $setupBinary -Destination (Join-Path $payload 'tentamus-lab-assistant-setup.exe')
Copy-Tree (Join-Path $repository 'extension') (Join-Path $payload 'Tentamus_Lab_Assistant_Extension')
# Match the exact UTF-8 bytes written by complete_tentamus_extension_update.
# A different field order, trailing newline or missing rollback flag causes a
# model-only repair to request the full App archive as well.
$readyState=[ordered]@{ready=$true;rollback=$false;version=$version} | ConvertTo-Json -Compress
[IO.File]::WriteAllText((Join-Path $payload 'Tentamus_Lab_Assistant_Extension/update-state.json'),$readyState,[Text.UTF8Encoding]::new($false))
Copy-Tree (Join-Path $repository 'target/native/PDFRenamer') (Join-Path $payload 'PDFRenamer') @('HUONG_DAN_WEB.txt','README_V13.md')
Copy-Item -LiteralPath (Join-Path $repository 'pdf-renamer/rules.json') -Destination (Join-Path $payload 'PDFRenamer/rules.json') -Force
if($IncludeWebView2){
    & (Join-Path $PSScriptRoot 'prepare_webview2.ps1')
    Copy-Tree (Join-Path $PSScriptRoot 'WebView2') (Join-Path $payload 'WebView2')
}
# Pure-Rust setup worker executes inside NSIS's temporary extraction folder (zero PowerShell scripts).
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'config.ini.sample') -Destination $payload
New-Item -ItemType Directory -Force -Path (Join-Path $payload 'NOTICES') | Out-Null
Copy-Item -LiteralPath $rustNotices -Destination (Join-Path $payload 'NOTICES/Rust-dependencies.txt')
Copy-Item -LiteralPath (Join-Path $repository 'assets/document-reader-notices.txt') -Destination (Join-Path $payload 'NOTICES/Document-Readers-LICENSES.txt')
Copy-Item -LiteralPath (Join-Path $repository 'vendor/oxidize-pdf/LICENSE') -Destination (Join-Path $payload 'NOTICES/Oxidize-PDF-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $repository 'src/rustyfiles/LICENSE') -Destination (Join-Path $payload 'NOTICES/RustyFiles-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $repository 'src/rustyfiles/PROVENANCE.md') -Destination (Join-Path $payload 'NOTICES/RustyFiles-PROVENANCE.md')
$files=@(Get-ChildItem -LiteralPath $payload -File -Recurse | ForEach-Object {
    $relative=$_.FullName.Substring($payload.Length).TrimStart('\','/').Replace('\','/')
    $install=$relative -in @('Tentamus Lab Assistant Updater.exe','Tentamus Lab Assistant.exe','Tentamus Lab Assistant Launcher.exe') -or $relative -like 'PDFRenamer/*' -or $relative -like 'Tentamus_Lab_Assistant_Extension/*' -or $relative -like 'NOTICES/*'
    [pscustomobject]@{path=$relative;bytes=$_.Length;sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash;install=$install}
})
@{version=$version;edition=$edition;webView2Mode=$(if($IncludeWebView2){'bundled'}else{'bootstrapper'});files=$files} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $payload 'package-manifest.json') -Encoding UTF8
if($StageOnly){Write-Output "Verified patch payload: $payload";return}
if(-not $CompilerDirectory){
    $CompilerDirectory=Join-Path $repository 'target/tools/nsis-3.13'
    if(-not(Test-Path -LiteralPath (Join-Path $CompilerDirectory 'makensis.exe'))){
        $tools=Split-Path $CompilerDirectory -Parent;New-Item -ItemType Directory -Force -Path $tools | Out-Null
        $archive=Join-Path $tools 'nsis-3.13.zip'
        & curl.exe --fail --location --retry 2 --connect-timeout 30 --max-time 120 --no-progress-meter --output $archive 'https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13.zip'
        if($LASTEXITCODE -ne 0){throw 'NSIS compiler download failed.'}
        if((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne 'BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8'){throw 'NSIS compiler checksum mismatch.'}
        Expand-Archive -LiteralPath $archive -DestinationPath $tools -Force
    }
}
$setup=Join-Path $output ('Tentamus_Lab_Assistant_v'+$version+'_'+$edition+'_Setup.exe')
$arguments=@('/V2','/INPUTCHARSET','UTF8',"/DPAYLOAD=$payload","/DVERSION=$version","/DOUTPUT=$setup","/DSETUP_WORKER=$setupBinary")
if($IncludeWebView2){$arguments+='/DINCLUDE_WEBVIEW2'}
& (Join-Path $CompilerDirectory 'makensis.exe') @arguments (Join-Path $PSScriptRoot 'setup.nsi')
if($LASTEXITCODE -ne 0){throw 'Single-file Setup compilation failed.'}
if($CompatibilityZip){Compress-Archive -LiteralPath $payload -DestinationPath (Join-Path $output ('Tentamus_Lab_Assistant_v'+$version+'_'+$edition+'_Setup.zip')) -Force}
Write-Output "Single-file $edition Setup: $setup"
Write-Output "Verified payload: $payload"
