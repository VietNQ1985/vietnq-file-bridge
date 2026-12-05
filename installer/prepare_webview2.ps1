param([string]$OutputDirectory = (Join-Path $PSScriptRoot 'WebView2'))
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$metadataPath = Join-Path $PSScriptRoot 'WebView2/runtime.json'
$metadata = Get-Content -LiteralPath $metadataPath -Raw | ConvertFrom-Json
$outputRoot = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force -Path $outputRoot | Out-Null
$installer = Join-Path $outputRoot $metadata.fileName

function Test-OfflineInstaller([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    if ((Get-Item -LiteralPath $Path).Length -ne $metadata.size) { return $false }
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $metadata.sha256) { return $false }
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    return ($signature.Status -eq 'Valid' -and $signature.SignerCertificate.Subject -match 'O=Microsoft Corporation')
}

if (-not (Test-OfflineInstaller $installer)) {
    $download = $installer + '.download'
    try {
        Write-Output 'Downloading the complete Microsoft WebView2 offline installer (build machine only)...'
        # curl.exe ships with supported Windows and avoids legacy PowerShell TLS/proxy defaults.
        & curl.exe --fail --location --retry 2 --connect-timeout 30 --max-time 600 --no-progress-meter --output $download $metadata.downloadUrl
        if ($LASTEXITCODE -ne 0) { throw "WebView2 offline download failed (curl exit $LASTEXITCODE)." }
        if (-not (Test-OfflineInstaller $download)) { throw 'WebView2 offline installer checksum or Microsoft signature is invalid.' }
        Move-Item -LiteralPath $download -Destination $installer -Force
    } finally {
        if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download -Force }
    }
}
$outputMetadata = Join-Path $outputRoot 'runtime.json'
if (-not [IO.Path]::GetFullPath($metadataPath).Equals($outputMetadata, [StringComparison]::OrdinalIgnoreCase)) {
    Copy-Item -LiteralPath $metadataPath -Destination $outputMetadata -Force
}
Write-Output "Verified WebView2 offline installer: $installer"
