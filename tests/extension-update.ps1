$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
. (Join-Path $repo 'installer/extension_update.ps1')
$root=Join-Path $repo ('target/e-'+[guid]::NewGuid().ToString('N').Substring(0,10))
$source=Join-Path $root 'src'
New-Item -ItemType Directory -Force -Path $source | Out-Null
$manifest=[pscustomobject]@{manifest_version=3;name='Tentamus Lab Assistant';version='4.8.4';content_scripts=@(@{matches=@('https://*.arito.vn/*');js=@('arito_hook.js','m1a_dkkn.js')})}
$json=$manifest | ConvertTo-Json -Depth 12
[IO.File]::WriteAllText((Join-Path $source 'manifest.json'),$json)
[IO.File]::WriteAllText((Join-Path $source 'arito_hook.js'),'NEW HOOK')
[IO.File]::WriteAllText((Join-Path $source 'm1a_dkkn.js'),'NEW M1A')
[IO.File]::WriteAllText((Join-Path $source 'update-state.json'),'{"ready":true,"version":"4.8.4"}')
function Old-Extension([string]$Name){
    $path=Join-Path $root $Name;New-Item -ItemType Directory -Force -Path $path | Out-Null
    $old=$json | ConvertFrom-Json;$old.version='4.8.3'
    $old | Add-Member NoteProperty key 'KEEP-EXISTING-ID'
    [IO.File]::WriteAllText((Join-Path $path 'manifest.json'),($old | ConvertTo-Json -Depth 12))
    [IO.File]::WriteAllText((Join-Path $path 'arito_hook.js'),'OLD HOOK')
    [IO.File]::WriteAllText((Join-Path $path 'm1a_dkkn.js'),'OLD M1A')
    return $path
}
$chrome=Old-Extension 'old';$edge=Old-Extension ('m'+[char]0x1edb+'i')
$chromeData=Join-Path $root 'Chrome';$edgeData=Join-Path $root 'Edge'
New-Item -ItemType Directory -Force -Path (Join-Path $chromeData 'Default'),(Join-Path $edgeData 'Profile 1') | Out-Null
$chromePrefs=Join-Path $chromeData 'Default/Secure Preferences'
@{extensions=@{settings=@{our=@{location=4;path=$chrome};store=@{location=1;path=$source};other=@{location=4;path=$root}}}} | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $chromePrefs -Encoding UTF8
$edgePrefs=Join-Path $edgeData 'Profile 1/Preferences'
@{extensions=@{settings=@{our=@{location=4;path=$edge}}}} | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $edgePrefs -Encoding UTF8
$before=@((Get-FileHash -LiteralPath $chromePrefs).Hash,(Get-FileHash -LiteralPath $edgePrefs).Hash)
$paths=@(Get-TentamusExtensionPaths -UserDataRoots @($chromeData,$edgeData))
if($paths.Count -ne 2 -or $paths -notcontains $chrome -or $paths -notcontains $edge){throw 'Chrome/Edge unpacked registration discovery failed'}
if((Get-FileHash -LiteralPath $chromePrefs).Hash -ne $before[0] -or (Get-FileHash -LiteralPath $edgePrefs).Hash -ne $before[1]){throw 'Browser preferences were changed'}
Write-Output 'PASS Chrome/Edge profiles, Unicode path, packaged/unrelated exclusions; preferences unchanged'
$missing=Join-Path $root 'owned-missing/VietNQ_Arito_Extension'
New-Item -ItemType Directory -Force -Path (Split-Path $missing -Parent) | Out-Null
@{installDirectory=(Split-Path $missing -Parent);files=@('Tentamus_Lab_Assistant_Extension/manifest.json')} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path (Split-Path $missing -Parent) 'installed-files.json') -Encoding UTF8
$missingData=Join-Path $root 'MissingProfile'
New-Item -ItemType Directory -Force -Path (Join-Path $missingData 'Default') | Out-Null
@{extensions=@{settings=@{owned=@{location=4;path=$missing};unknown=@{location=4;path=(Join-Path $root 'unknown/VietNQ_Arito_Extension')}}}} | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $missingData 'Default/Preferences') -Encoding UTF8
$restorable=@(Get-TentamusExtensionPaths -UserDataRoots @($missingData))
if($restorable.Count -ne 1 -or $restorable[0] -ne $missing){throw 'Missing registered directory ownership check failed'}
$restored=Update-TentamusExtension $source $restorable (Join-Path $root 'restore-backup')
Complete-TentamusExtensionUpdate $restored
if(-not (Test-Path -LiteralPath (Join-Path $missing 'manifest.json'))){throw 'Missing registered directory was not restored'}
Write-Output 'PASS missing registered directory restored only with own installation receipt'
$transaction=Update-TentamusExtension $source $paths (Join-Path $root 'backup')
foreach($path in $paths){
    $m=Get-Content -LiteralPath (Join-Path $path 'manifest.json') -Raw | ConvertFrom-Json
    if($m.version -ne '4.8.4' -or $m.key -ne 'KEEP-EXISTING-ID' -or [IO.File]::ReadAllText((Join-Path $path 'arito_hook.js')) -ne 'NEW HOOK'){throw 'In-place update or ID preservation failed'}
    if((Get-Content -LiteralPath (Join-Path $path 'update-state.json') -Raw | ConvertFrom-Json).ready){throw 'Update published before commit'}
}
Complete-TentamusExtensionUpdate $transaction
foreach($path in $paths){if(-not (Get-Content -LiteralPath (Join-Path $path 'update-state.json') -Raw | ConvertFrom-Json).ready){throw 'Commit was not published'}}
Write-Output 'PASS in-place updates, key/path preservation, publish only after commit'
Undo-TentamusExtensionUpdate $transaction
foreach($path in $paths){if([IO.File]::ReadAllText((Join-Path $path 'arito_hook.js')) -ne 'OLD HOOK' -or (Test-Path -LiteralPath (Join-Path $path 'update-state.json'))){throw 'Rollback did not restore the old directory'}}
Write-Output 'PASS explicit rollback restores prior bytes and removes newly created files'
$lock=[IO.File]::Open((Join-Path $edge 'm1a_dkkn.js'),[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
$failed=$false
try{$null=Update-TentamusExtension $source $paths (Join-Path $root 'failed')}catch{$failed=$true}finally{$lock.Dispose()}
if(-not $failed){throw 'Locked extension unexpectedly updated'}
foreach($path in $paths){if([IO.File]::ReadAllText((Join-Path $path 'arito_hook.js')) -ne 'OLD HOOK'){throw 'Multi-target failure left a partial update'}}
Write-Output 'PASS locked target rolls back all earlier target updates'
try{Assert-ExtensionTarget ([IO.Path]::GetPathRoot($root)) | Out-Null;throw 'Drive root accepted'}catch{if($_.Exception.Message -eq 'Drive root accepted'){throw}}
Write-Output 'PASS invalid target rejected; no real browser or registry modified'
$global:LASTEXITCODE=0
