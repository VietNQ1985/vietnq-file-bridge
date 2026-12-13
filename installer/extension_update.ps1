function Test-TentamusExtension($Manifest) {
    if(-not $Manifest -or $Manifest.manifest_version -ne 3){return $false}
    $scripts=@($Manifest.content_scripts | ForEach-Object js)
    $urlPatterns=@($Manifest.content_scripts | ForEach-Object matches)
    return ($Manifest.name -match 'Tentamus|VietNQ') -and ($scripts -contains 'arito_hook.js') -and ($scripts -contains 'm1a_dkkn.js') -and [bool]($urlPatterns | Where-Object {$_ -match '^https?://\*\.arito\.vn/\*$'})
}
function Get-TentamusExtensionPaths {
    param([string[]]$UserDataRoots=@((Join-Path $env:LOCALAPPDATA 'Google/Chrome/User Data'),(Join-Path $env:LOCALAPPDATA 'Microsoft/Edge/User Data')))
    if(-not $PSBoundParameters.ContainsKey('UserDataRoots')){
        # Include custom user-data directories of this user's running browsers.
        # Command lines/profile contents are never logged or modified.
        try {
            $sid=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
            foreach($process in Get-CimInstance Win32_Process -Filter "Name='chrome.exe' OR Name='msedge.exe'" -ErrorAction Stop){
                if($process.CommandLine -match '--type='){continue}
                $argument=[regex]::Match([string]$process.CommandLine,'--user-data-dir(?:=|\s+)(?:"([^"]+)"|(\S+))')
                if($argument.Success -and (Invoke-CimMethod -InputObject $process -MethodName GetOwnerSid -ErrorAction Stop).Sid -eq $sid){
                    $custom=if($argument.Groups[1].Success){$argument.Groups[1].Value}else{$argument.Groups[2].Value}
                    $UserDataRoots+=@($custom)
                }
            }
        }catch{}
    }
    $found=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
    foreach($root in $UserDataRoots){
        if(-not(Test-Path -LiteralPath $root -PathType Container)){continue}
        foreach($profileDirectory in Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue){
            foreach($name in @('Preferences','Secure Preferences')){
                $preferences=Join-Path $profileDirectory.FullName $name
                if(-not(Test-Path -LiteralPath $preferences -PathType Leaf)){continue}
                try {
                    # Read only extension registrations. Never write browser preferences,
                    # enable an extension, or alter enterprise/browser security policies.
                    $json=[IO.File]::ReadAllText($preferences) | ConvertFrom-Json
                    foreach($property in $json.extensions.settings.PSObject.Properties){
                        $entry=$property.Value
                        if($entry.location -ne 4 -or -not $entry.path){continue}
                        $path=[string]$entry.path
                        if(-not [IO.Path]::IsPathRooted($path)){$path=Join-Path $profileDirectory.FullName $path}
                        $path=[IO.Path]::GetFullPath($path).TrimEnd('\')
                        if($path -eq [IO.Path]::GetPathRoot($path).TrimEnd('\')){continue}
                        $manifest=Join-Path $path 'manifest.json'
                        $owned=$false
                        if(Test-Path -LiteralPath $manifest -PathType Leaf){$owned=Test-TentamusExtension ([IO.File]::ReadAllText($manifest) | ConvertFrom-Json)}
                        elseif((Split-Path $path -Leaf) -in @('VietNQ_Arito_Extension','Tentamus_Lab_Assistant_Extension')){
                            $owned=Test-TentamusExtension $entry.manifest
                            $parent=Split-Path $path -Parent
                            $receiptPath=Join-Path $parent 'installed-files.json'
                            if(-not $owned -and (Test-Path -LiteralPath $receiptPath)){
                                $receipt=[IO.File]::ReadAllText($receiptPath) | ConvertFrom-Json
                                $owned=$receipt.installDirectory -and [IO.Path]::GetFullPath($receipt.installDirectory).TrimEnd('\').Equals($parent,[StringComparison]::OrdinalIgnoreCase) -and ($receipt.files -contains 'Tentamus_Lab_Assistant_Extension/manifest.json' -or $receipt.files -contains 'VietNQ_Arito_Extension/manifest.json')
                            }
                        }
                        if($owned){[void]$found.Add($path)}
                    }
                }catch {Write-Warning "Cannot inspect extension registration in $preferences"}
            }
        }
    }
    @($found | Sort-Object)
}
function Assert-ExtensionTarget([string]$Path) {
    $absolute=[IO.Path]::GetFullPath($Path).TrimEnd('\')
    if($absolute -eq [IO.Path]::GetPathRoot($absolute).TrimEnd('\')){throw 'Extension target cannot be a drive root.'}
    $parent=$absolute
    while($parent){
        if((Test-Path -LiteralPath $parent) -and ((Get-Item -LiteralPath $parent -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Extension path uses a junction/symlink: $parent"}
        $parent=Split-Path $parent -Parent
    }
    return $absolute
}
function Write-ExtensionFileAtomic([string]$Path,[byte[]]$Bytes) {
    $temporary=$Path+'.tentamus-'+[guid]::NewGuid().ToString('N')+'.tmp'
    try {
        [IO.File]::WriteAllBytes($temporary,$Bytes)
        if(Test-Path -LiteralPath $Path){[IO.File]::Replace($temporary,$Path,[NullString]::Value)}
        else{[IO.File]::Move($temporary,$Path)}
    }finally{if(Test-Path -LiteralPath $temporary){[IO.File]::Delete($temporary)}}
}
function Undo-TentamusExtensionUpdate($Transaction) {
    for($index=$Transaction.changes.Count-1;$index -ge 0;$index--){
        $change=$Transaction.changes[$index]
        try {
            if($change.existed){Write-ExtensionFileAtomic $change.path ([IO.File]::ReadAllBytes($change.backup))}
            elseif(Test-Path -LiteralPath $change.path){[IO.File]::Delete($change.path)}
        }catch {Write-Warning "Could not restore extension file: $($change.path)"}
    }
}
function Update-TentamusExtension {
    param([string]$SourceDirectory,[string[]]$Targets,[string]$BackupDirectory)
    $source=[IO.Path]::GetFullPath($SourceDirectory).TrimEnd('\')
    $manifest=[IO.File]::ReadAllText((Join-Path $source 'manifest.json')) | ConvertFrom-Json
    if(-not(Test-TentamusExtension $manifest)){throw 'Package is not a Tentamus Arito extension.'}
    New-Item -ItemType Directory -Force -Path $BackupDirectory | Out-Null
    $transaction=[pscustomobject]@{changes=(New-Object 'System.Collections.Generic.List[object]');targets=@();version=$manifest.version}
    try {
        foreach($candidate in ($Targets | Select-Object -Unique)){
            $target=Assert-ExtensionTarget $candidate
            New-Item -ItemType Directory -Force -Path $target | Out-Null
            $transaction.targets+=@($target)
            $existing=$null
            if(Test-Path -LiteralPath (Join-Path $target 'manifest.json')){$existing=[IO.File]::ReadAllText((Join-Path $target 'manifest.json')) | ConvertFrom-Json}
            if($existing -and -not(Test-TentamusExtension $existing)){throw "Refusing to replace another extension: $target"}
            $statePath=Join-Path $target 'update-state.json'
            $stateExisted=Test-Path -LiteralPath $statePath
            $stateBackup=Join-Path $BackupDirectory ([guid]::NewGuid().ToString('N')+'.bin')
            if($stateExisted){[IO.File]::WriteAllBytes($stateBackup,[IO.File]::ReadAllBytes($statePath))}
            Write-ExtensionFileAtomic $statePath ([Text.Encoding]::UTF8.GetBytes('{"ready":false}'))
            $transaction.changes.Add([pscustomobject]@{path=$statePath;backup=$stateBackup;existed=$stateExisted})
            # Publish the manifest last: the running extension may notice it and
            # reload immediately. All its other files must already be complete.
            $files=@(Get-ChildItem -LiteralPath $source -File -Recurse | Where-Object {$_.Name -notin @('manifest.json','update-state.json')})+@(Get-Item -LiteralPath (Join-Path $source 'manifest.json'))
            foreach($file in $files){
                $relative=$file.FullName.Substring($source.Length).TrimStart('\')
                $path=[IO.Path]::GetFullPath((Join-Path $target $relative))
                if(-not $path.StartsWith($target+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Invalid extension package path.'}
                New-Item -ItemType Directory -Force -Path (Split-Path $path -Parent) | Out-Null
                $bytes=[IO.File]::ReadAllBytes($file.FullName)
                if($relative -eq 'manifest.json' -and $existing.key -and -not $manifest.key){
                    # Preserve an explicitly assigned ID in an existing unpacked install.
                    $copy=$manifest | ConvertTo-Json -Depth 20 | ConvertFrom-Json
                    $copy | Add-Member NoteProperty key $existing.key
                    $bytes=[Text.Encoding]::UTF8.GetBytes(($copy | ConvertTo-Json -Depth 20))
                }
                $existed=Test-Path -LiteralPath $path -PathType Leaf
                $backup=Join-Path $BackupDirectory ([guid]::NewGuid().ToString('N')+'.bin')
                if($existed){[IO.File]::WriteAllBytes($backup,[IO.File]::ReadAllBytes($path))}
                Write-ExtensionFileAtomic $path $bytes
                $transaction.changes.Add([pscustomobject]@{path=$path;backup=$backup;existed=$existed})
                if([Convert]::ToBase64String([IO.File]::ReadAllBytes($path)) -cne [Convert]::ToBase64String($bytes)){throw "Extension verification failed: $path"}
            }
        }
        return $transaction
    }catch {
        Undo-TentamusExtensionUpdate $transaction
        throw
    }
}
function Complete-TentamusExtensionUpdate($Transaction,[switch]$Rollback) {
    foreach($target in $Transaction.targets){
        $bytes=[Text.Encoding]::UTF8.GetBytes(([ordered]@{ready=$true;rollback=[bool]$Rollback;version=$Transaction.version} | ConvertTo-Json -Compress))
        Write-ExtensionFileAtomic (Join-Path $target 'update-state.json') $bytes
    }
}
