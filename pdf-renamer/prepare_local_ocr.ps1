$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent))
$package=Join-Path $root 'target/native/PDFRenamer/local-ocr'
$cache=Join-Path $root 'target/tools/local-ocr'
New-Item -ItemType Directory -Force -Path $package,$cache | Out-Null
function Fetch-Verified([string]$Url,[string]$Name,[string]$Sha256){
    $path=Join-Path $cache $Name
    if(-not(Test-Path -LiteralPath $path) -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $Sha256){
        & curl.exe --fail --location --retry 2 --connect-timeout 30 --max-time 240 --no-progress-meter --output $path $Url
        if($LASTEXITCODE -ne 0){throw "Download failed: $Name"}
    }
    if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $Sha256){throw "Checksum mismatch: $Name"}
    return $path
}
$base='https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx/PP-OCRv5'
$det=Fetch-Verified "$base/det/ch_PP-OCRv5_det_mobile.onnx" 'ch_PP-OCRv5_det_mobile.onnx' '4D97C44A20D30A81AAD087D6A396B08F786C4635742AFC391F6621F5C6AE78AE'
$rec=Fetch-Verified "$base/rec/en_PP-OCRv5_rec_mobile.onnx" 'en_PP-OCRv5_rec_mobile.onnx' 'C3461ADD59BB4323ECBA96A492AB75E06DDA42467C9E3D0C18DB5D1D21924BE8'
$archive=Fetch-Verified 'https://github.com/microsoft/onnxruntime/releases/download/v1.24.4/onnxruntime-win-x64-1.24.4.zip' 'onnxruntime-1.24.4.zip' 'D2319FDDFB6EA4DB99CCC4B60C85C517BCD855721F5DAA6A06D40D7CB2EE2357'
$runtime=Join-Path $cache 'onnxruntime-win-x64-1.24.4'
if(-not(Test-Path -LiteralPath (Join-Path $runtime 'lib/onnxruntime.dll'))){
    Expand-Archive -LiteralPath $archive -DestinationPath $cache -Force
}
if((Get-FileHash -LiteralPath (Join-Path $PSScriptRoot 'local-ocr/en-dict.txt') -Algorithm SHA256).Hash -ne '8459E5659185F87D62195CB495F2677493BADE134182BFB8C54BF21757B28CDF'){throw 'OCR dictionary checksum mismatch.'}
Copy-Item -LiteralPath $det,$rec,(Join-Path $runtime 'lib/onnxruntime.dll'),(Join-Path $PSScriptRoot 'local-ocr/en-dict.txt') -Destination $package -Force
$digits=Fetch-Verified 'https://huggingface.co/tsilva/mnist-classifier-cnn/resolve/bfe6018dd761ae5b16b485addb66f342ef466821/model.onnx' 'digits-cnn.onnx' '6D08004733080E83D458F5A5CB61C61344D4D526EE7914B4110779B9DEBAD5EF'
Copy-Item -LiteralPath $digits -Destination (Join-Path $package 'digits-cnn.onnx') -Force
$licenses=Join-Path $package 'licenses'
New-Item -ItemType Directory -Force -Path $licenses | Out-Null
Copy-Item -LiteralPath (Join-Path $runtime 'LICENSE') -Destination (Join-Path $licenses 'ONNX-Runtime-LICENSE.txt') -Force
Copy-Item -LiteralPath (Join-Path $runtime 'ThirdPartyNotices.txt') -Destination (Join-Path $licenses 'ONNX-Runtime-ThirdPartyNotices.txt') -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'local-ocr/PROVENANCE.md'),(Join-Path $PSScriptRoot 'local-ocr/Apache-2.0.txt') -Destination $licenses -Force

Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'local-ocr/Digit-Model-Card.txt'),(Join-Path $PSScriptRoot 'local-ocr/Digit-Model-LICENSE.txt') -Destination $licenses -Force
Write-Output "Prepared local OCR resources: $package"
