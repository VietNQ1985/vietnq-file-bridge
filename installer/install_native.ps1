param([string]$SourceDirectory = $PSScriptRoot, [string]$InstallDirectory = (Join-Path $env:LOCALAPPDATA 'VietNQFileTool'))
$ErrorActionPreference = 'Stop'
$webViewSetup = Join-Path ([IO.Path]::GetFullPath($SourceDirectory)) 'ensure_webview2.ps1'
if (Test-Path -LiteralPath $webViewSetup) { & $webViewSetup -SourceDirectory $SourceDirectory }
$source = Join-Path ([IO.Path]::GetFullPath($SourceDirectory)) 'PDFRenamer'
$installRoot = [IO.Path]::GetFullPath($InstallDirectory).TrimEnd('\')
$destination = [IO.Path]::GetFullPath((Join-Path $installRoot 'PDFRenamer'))
if (-not $destination.StartsWith($installRoot + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid PDFRenamer destination.' }
if (-not (Test-Path -LiteralPath (Join-Path $source 'pdfium.dll'))) { throw 'Missing native PDFium package.' }
if (-not (Test-Path -LiteralPath (Join-Path $source 'tesseract-ocr/tesseract.exe'))) { throw 'Missing native OCR package.' }
Get-Process -Name PDFRenameEngine,LocalPDFRenamer -ErrorAction SilentlyContinue | Where-Object {
    $_.Path -and $_.Path.StartsWith($destination + '\', [StringComparison]::OrdinalIgnoreCase)
} | ForEach-Object { Stop-Process -Id $_.Id -Force; $_.WaitForExit() }
New-Item -ItemType Directory -Force -Path $destination | Out-Null
Get-ChildItem -LiteralPath $source -File -Recurse | ForEach-Object {
    $relative = $_.FullName.Substring($source.Length).TrimStart('\','/')
    $target = Join-Path $destination $relative
    if ($relative -ne 'rules.json' -or -not (Test-Path -LiteralPath $target)) {
        New-Item -ItemType Directory -Force -Path (Split-Path $target -Parent) | Out-Null
        Copy-Item -LiteralPath $_.FullName -Destination $target -Force
    }
}
# Remove only named legacy runtime artifacts within the verified PDFRenamer folder.
# Editable rules, undo journals, CSV exports, and user PDFs are not enumerated for deletion.
foreach ($legacyName in @('_internal','__pycache__','PDFRenameEngine.exe','LocalPDFRenamer.exe','open_local_pdf_renamer.bat','bridge_worker.py','extract_v13.py','test_worker.py','v13_engine.marshal','requirements-build.txt')) {
    $legacy = [IO.Path]::GetFullPath((Join-Path $destination $legacyName))
    if (-not $legacy.StartsWith($destination + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid legacy runtime path.' }
    if (Test-Path -LiteralPath $legacy) { Remove-Item -LiteralPath $legacy -Recurse -Force }
}
Write-Output 'Native Rust PDF/OCR installed; legacy interpreter runtime removed.'
