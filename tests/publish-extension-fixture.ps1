param([string]$SourceDirectory,[string]$TargetDirectory,[string]$BackupDirectory,[switch]$CommitOnly)
$ErrorActionPreference='Stop'
. (Join-Path (Split-Path $PSScriptRoot -Parent) 'installer/extension_update.ps1')
if($CommitOnly){
    $manifest=[IO.File]::ReadAllText((Join-Path $SourceDirectory 'manifest.json')) | ConvertFrom-Json
    Complete-TentamusExtensionUpdate ([pscustomobject]@{targets=@($TargetDirectory);version=$manifest.version})
}else{
    $null=Update-TentamusExtension $SourceDirectory @($TargetDirectory) $BackupDirectory
}
