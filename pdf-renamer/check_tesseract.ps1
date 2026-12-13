# Required by both native staging and setup. Reject stale staging trees, including extra DLLs.
$TesseractSha256 = '77C624935B5670DF1C1E463050DF215C325BD9BC42F334016A995574E1B017E3'
function Assert-TesseractPackage([string]$Package) {
    $zipPath = Join-Path $PSScriptRoot 'tesseract-ocr.zip'
    if ((Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash -ne $TesseractSha256) {
        throw 'Tesseract archive checksum mismatch.'
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($zipPath)
    try {
        $files = @(Get-ChildItem -LiteralPath (Join-Path $Package 'tesseract-ocr') -Recurse -File -Force)
        if ($files.Count -ne $zip.Entries.Count -or ($files | Where-Object Extension -eq '.dll')) {
            throw 'Unexpected OCR files. Rebuild with pdf-renamer/build.ps1.'
        }
        foreach ($entry in $zip.Entries) {
            $stream = $entry.Open()
            try { $expected = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
            finally { $stream.Dispose() }
            $filePath = Join-Path $Package $entry.FullName
            if ((Get-FileHash -LiteralPath $filePath -Algorithm SHA256).Hash -ne $expected) {
                throw "Mismatched OCR file $filePath"
            }
        }
    } finally { $zip.Dispose() }
}
