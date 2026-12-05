# Missing-runtime scenarios are scoped simulations. Synthetic EXEs are never run.
$ErrorActionPreference='Stop'
$repository=Split-Path $PSScriptRoot -Parent
$ensureScript=Join-Path $repository 'installer/ensure_webview2.ps1'
$testRoot=Join-Path $repository ('target/wv-'+[guid]::NewGuid().ToString('N').Substring(0,12))
$script:scenarioCount=0
function Invoke-Scenario([string]$Name,[hashtable]$Options){
    $c=@{installed=$false;mode='bundled';file='valid';signature='Valid';subject='CN=Microsoft Corporation, O=Microsoft Corporation, C=US';installs=$false;exit=0;wait=$true;error='';starts=0;downloads=0;networkFailure=$false}
    foreach($key in $Options.Keys){$c[$key]=$Options[$key]}
    $source=Join-Path $testRoot $Name
    New-Item -ItemType Directory -Force -Path $source | Out-Null
    @{webView2Mode=$c.mode} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $source 'package-manifest.json') -Encoding UTF8
    $offline=Join-Path $source 'WebView2/MicrosoftEdgeWebView2RuntimeInstallerX64.exe'
    if($c.mode -eq 'bundled'){
        New-Item -ItemType Directory -Force -Path (Split-Path $offline -Parent) | Out-Null
        [IO.File]::WriteAllText($offline,'synthetic offline installer')
        @{size=(Get-Item -LiteralPath $offline).Length;sha256=(Get-FileHash -LiteralPath $offline).Hash} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $source 'WebView2/runtime.json') -Encoding UTF8
        if($c.file -eq 'missing'){Remove-Item -LiteralPath $offline}
        if($c.file -eq 'tampered'){[IO.File]::WriteAllText($offline,'synthetic offline installeX')}
    }
    $state=@{available=$c.installed;starts=@();downloads=0;process=$null}
    function Get-ItemProperty {param($LiteralPath,$Name,$ErrorAction)
        if($state.available){[pscustomobject]@{pv='158.0.4370.61'}}
    }
    function Get-AuthenticodeSignature {param($LiteralPath)
        [pscustomobject]@{Status=$c.signature;SignerCertificate=[pscustomobject]@{Subject=$c.subject}}
    }
    function Invoke-WebRequest {param($Uri,$OutFile,$TimeoutSec,$MaximumRedirection,[switch]$UseBasicParsing)
        if($Uri -ne 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -or $TimeoutSec -ne 120 -or -not $UseBasicParsing){throw 'Unexpected bootstrapper download request'}
        $state.downloads++
        [IO.File]::WriteAllText($OutFile,'synthetic bootstrapper never executed')
        if($c.networkFailure){throw 'simulated proxy/network failure'}
    }
    function Start-Process {param($FilePath,$ArgumentList,$WindowStyle,[switch]$PassThru)
        $state.starts+=@{path=$FilePath;arguments=($ArgumentList -join ' ');hidden=($WindowStyle -eq 'Hidden')}
        $state.available=$c.installs
        $p=[pscustomobject]@{ExitCode=$c.exit;waitCompletes=$c.wait;waitTimeout=0;killed=$false}
        $p | Add-Member ScriptMethod WaitForExit {param($milliseconds) $this.waitTimeout=$milliseconds;return $this.waitCompletes}
        $p | Add-Member ScriptMethod Kill {$this.killed=$true}
        $state.process=$p
        return $p
    }
    $caught=$null
    try{& $ensureScript -SourceDirectory $source | Out-Null}catch{$caught=$_.Exception.Message}
    if($c.error){if(-not $caught -or $caught -notlike ('*'+$c.error+'*')){throw "$Name expected [$($c.error)], got [$caught]"}}
    elseif($caught){throw "$Name unexpectedly failed: $caught"}
    if($state.downloads -ne $c.downloads -or $state.starts.Count -ne $c.starts){throw "$Name performed unexpected network/process work"}
    foreach($start in $state.starts){
        $validPath=if($c.mode -eq 'bundled'){$start.path -eq $offline}else{[IO.Path]::GetFileName($start.path) -eq 'MicrosoftEdgeWebview2Setup.exe' -and $start.path.StartsWith($source+'\')}
        if(-not $validPath -or $start.arguments -ne '/silent /install' -or -not $start.hidden -or $state.process.waitTimeout -ne 600000){throw "$Name did not wait for the correct silent installer"}
    }
    if($state.process -and -not $c.wait -and -not $state.process.killed){throw 'Timed-out bootstrapper was not stopped'}
    if(@(Get-ChildItem -LiteralPath $source -Directory -Filter 'webview2-online-*').Count){throw "$Name left downloaded bootstrapper files behind"}
    $script:scenarioCount++
    Write-Output "PASS $Name"
}
Invoke-Scenario 'existing-runtime-skips-installer' @{installed=$true;file='missing'}
Invoke-Scenario 'missing-offline-installer' @{file='missing';error='Missing Microsoft WebView2 offline installer'}
Invoke-Scenario 'tampered-offline-installer' @{file='tampered';error='checksum is invalid'}
Invoke-Scenario 'untrusted-offline-installer' @{signature='NotTrusted';error='signature is invalid'}
Invoke-Scenario 'missing-runtime-installs-offline' @{installs=$true;starts=1}
Invoke-Scenario 'offline-runtime-must-exist-after-install' @{starts=1;error='installation failed (exit 0)'}
Invoke-Scenario 'offline-install-fails' @{exit=1603;starts=1;error='installation failed (exit 1603)'}
Invoke-Scenario 'legacy-system-mode-existing-runtime' @{mode='system';installed=$true}
Invoke-Scenario 'legacy-system-mode-missing-runtime' @{mode='system';error='Ban Lite khong kem'}
Invoke-Scenario 'lite-existing-runtime-no-download' @{mode='bootstrapper';installed=$true}
Invoke-Scenario 'lite-download-and-install' @{mode='bootstrapper';downloads=1;starts=1;installs=$true}
Invoke-Scenario 'lite-network-failure' @{mode='bootstrapper';downloads=1;networkFailure=$true;error='Cannot download Microsoft WebView2'}
Invoke-Scenario 'lite-invalid-signature-never-executed' @{mode='bootstrapper';downloads=1;signature='NotTrusted';error='signature is invalid'}
Invoke-Scenario 'lite-other-publisher-never-executed' @{mode='bootstrapper';downloads=1;subject='CN=Other, O=Other Publisher, C=US';error='not Microsoft'}
Invoke-Scenario 'lite-install-exit-failure' @{mode='bootstrapper';downloads=1;starts=1;exit=1603;error='installation failed (exit 1603)'}
Invoke-Scenario 'lite-runtime-must-exist-after-install' @{mode='bootstrapper';downloads=1;starts=1;error='installation failed (exit 0)'}
Invoke-Scenario 'lite-install-timeout' @{mode='bootstrapper';downloads=1;starts=1;wait=$false;error='timed out after 10 minutes'}
Write-Output "All $script:scenarioCount WebView2 scenarios passed; no real installer/network/registry changes."
