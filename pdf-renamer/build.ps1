$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent))
$nativeRoot = Join-Path $root 'target/native'
$app = [IO.Path]::GetFullPath((Join-Path $nativeRoot 'PDFRenamer'))
if (-not $app.StartsWith($root + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid native output directory.' }
. (Join-Path $PSScriptRoot 'check_tesseract.ps1')
$archives = @{
    'tesseract-ocr.zip' = $TesseractSha256
    'pdfium-win-x64.tgz' = '7AF887B8D1644395B5B2F536C67E58C8901E6CD5D3AE78B6D1AA94E6CB92017F'
}
foreach ($name in $archives.Keys) {
    if ((Get-FileHash -LiteralPath (Join-Path $PSScriptRoot $name) -Algorithm SHA256).Hash -ne $archives[$name]) { throw "Native archive checksum mismatch: $name" }
}
New-Item -ItemType Directory -Force -Path $nativeRoot | Out-Null
$stage = [IO.Path]::GetFullPath((Join-Path $nativeRoot ('stage-' + [guid]::NewGuid().ToString('N'))))
if (-not $stage.StartsWith($nativeRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid native staging directory.' }
$pdfium = Join-Path $stage 'pdfium'
$package = Join-Path $stage 'PDFRenamer'
New-Item -ItemType Directory -Force -Path $pdfium,$package | Out-Null
Expand-Archive -LiteralPath (Join-Path $PSScriptRoot 'tesseract-ocr.zip') -DestinationPath $package
Assert-TesseractPackage $package
& tar.exe -xzf (Join-Path $PSScriptRoot 'pdfium-win-x64.tgz') -C $pdfium
if ($LASTEXITCODE -ne 0) { throw 'Cannot unpack PDFium.' }
Copy-Item -LiteralPath (Join-Path $pdfium 'bin/pdfium.dll') -Destination $package
$licenses = Join-Path $package 'licenses'
New-Item -ItemType Directory -Path $licenses | Out-Null
Copy-Item -LiteralPath (Join-Path $pdfium 'LICENSE') -Destination (Join-Path $licenses 'PDFium-LICENSE.txt')
Copy-Item -LiteralPath (Join-Path $pdfium 'licenses') -Destination (Join-Path $licenses 'pdfium-third-party') -Recurse
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'NATIVE_NOTICES.txt') -Destination $licenses
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'rules.json') -Destination $package
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'README_V13.md') -Destination $package
Copy-Item -LiteralPath (Join-Path $root 'installer/HUONG_DAN_CAI_DAT.txt') -Destination (Join-Path $package 'HUONG_DAN_WEB.txt')
$forbidden = Get-ChildItem -LiteralPath $package -Recurse -File | Where-Object { $_.Name -match '(?i)(^python.*\.(dll|exe)$|\.(py|pyc|pyd|marshal)$|^PDFRenameEngine\.exe$)' }
if ($forbidden) { throw 'Interpreter files found in native package.' }
if (Test-Path -LiteralPath $app) { Remove-Item -LiteralPath $app -Recurse -Force }
Move-Item -LiteralPath $package -Destination $app
# Both paths above are children of the checked repository target/native directory.
Remove-Item -LiteralPath $stage -Recurse -Force
Write-Output "Native PDF/OCR resources: $app"

& (Join-Path $PSScriptRoot "prepare_local_ocr.ps1")
