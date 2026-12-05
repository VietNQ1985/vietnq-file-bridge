param([string]$SourceDirectory = $PSScriptRoot)
$ErrorActionPreference = 'Stop'
function Get-WebView2Version {
    $client = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    foreach ($key in @("HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$client", "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$client", "HKCU:\Software\Microsoft\EdgeUpdate\Clients\$client")) {
        $version = (Get-ItemProperty -LiteralPath $key -Name pv -ErrorAction SilentlyContinue).pv
        if ($version -and $version -ne '0.0.0.0') { return $version }
    }
    return $null
}
function Get-VerifiedWebView2Bootstrapper([string]$Directory) {
    $installer=Join-Path $Directory 'MicrosoftEdgeWebview2Setup.exe'
    # Microsoft's documented Evergreen bootstrapper link. Its payload changes
    # over time, so verify Authenticode rather than pinning a stale file hash.
    $uri='https://go.microsoft.com/fwlink/p/?LinkId=2124703'
    $tls=[Net.ServicePointManager]::SecurityProtocol
    try {
        [Net.ServicePointManager]::SecurityProtocol=$tls -bor [Net.SecurityProtocolType]::Tls12
        $ProgressPreference='SilentlyContinue'
        Invoke-WebRequest -UseBasicParsing -Uri $uri -OutFile $installer -TimeoutSec 120 -MaximumRedirection 5
    } catch {throw ('Cannot download Microsoft WebView2. Check the Internet connection or proxy, then run Setup again. '+$_.Exception.Message)}
    finally {[Net.ServicePointManager]::SecurityProtocol=$tls}
    $signature=Get-AuthenticodeSignature -LiteralPath $installer
    if($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '(^|,\s*)O=Microsoft Corporation(,|$)'){
        throw 'Downloaded WebView2 bootstrapper signature is invalid or not Microsoft. It will not be executed.'
    }
    return $installer
}
function Install-WebView2Installer([string]$Installer) {
    $process=Start-Process -FilePath $Installer -ArgumentList '/silent','/install' -WindowStyle Hidden -PassThru
    if(-not $process.WaitForExit(600000)){
        try {$process.Kill()}catch{}
        throw 'WebView2 installation timed out after 10 minutes. Check Internet access or contact IT, then run Setup again.'
    }
    if(-not(Get-WebView2Version)){throw "WebView2 Runtime installation failed (exit $($process.ExitCode)). Check Internet access, Windows installation permissions or client policy, then run Setup again."}
}
$version=Get-WebView2Version
if($version){Write-Output "WebView2 Runtime available: $version";return}
$mode='bundled'
$manifestPath=Join-Path $SourceDirectory 'package-manifest.json'
if(Test-Path -LiteralPath $manifestPath){
    $package=Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    if($package.webView2Mode){$mode=$package.webView2Mode}
}
if($mode -eq 'system'){
    throw 'Ban Lite khong kem Microsoft Edge WebView2 Runtime. May chua co WebView2: can cai Runtime rieng roi chay lai Setup. Khong co file nao duoc tai tu dong.'
}
if($mode -eq 'bootstrapper'){
    $temporary=Join-Path ([IO.Path]::GetFullPath($SourceDirectory)) ('webview2-online-'+[guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $temporary | Out-Null
    try {
        Write-Output 'WebView2 is missing. Downloading the Microsoft bootstrapper (Internet required)...'
        $installer=Get-VerifiedWebView2Bootstrapper $temporary
        Write-Output 'Installing Microsoft WebView2 silently; the bootstrapper downloads the Runtime from Microsoft...'
        Install-WebView2Installer $installer
        Write-Output 'Microsoft WebView2 Runtime installed and detected.'
    } finally {
        $download=Join-Path $temporary 'MicrosoftEdgeWebview2Setup.exe'
        if(Test-Path -LiteralPath $download){Remove-Item -LiteralPath $download -Force -ErrorAction SilentlyContinue}
        try {[IO.Directory]::Delete($temporary,$false)}catch{}
    }
    return
}
if($mode -ne 'bundled'){throw "Unknown WebView2 installation mode: $mode"}
$webViewDirectory = Join-Path ([IO.Path]::GetFullPath($SourceDirectory)) 'WebView2'
$metadataPath = Join-Path $webViewDirectory 'runtime.json'
if (-not (Test-Path -LiteralPath $metadataPath -PathType Leaf)) { throw 'Missing WebView2 package metadata. Please extract the complete Setup package.' }
$metadata = Get-Content -LiteralPath $metadataPath -Raw | ConvertFrom-Json
$installer = Join-Path $webViewDirectory 'MicrosoftEdgeWebView2RuntimeInstallerX64.exe'
if (-not (Test-Path -LiteralPath $installer -PathType Leaf)) { throw 'Missing Microsoft WebView2 offline installer. Please extract the complete Setup package.' }
if ((Get-Item -LiteralPath $installer).Length -ne $metadata.size -or
    (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash -ne $metadata.sha256) {
    throw 'Microsoft WebView2 offline installer checksum is invalid. Please extract the complete Setup package again.'
}
$signature = Get-AuthenticodeSignature -LiteralPath $installer
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { throw 'Microsoft WebView2 offline installer signature is invalid.' }
Write-Output 'Installing Microsoft WebView2 Runtime from the bundled offline installer (no internet required)...'
Install-WebView2Installer $installer
Write-Output 'Microsoft WebView2 Runtime installed.'
