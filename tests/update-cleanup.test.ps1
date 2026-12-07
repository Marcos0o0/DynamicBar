$ErrorActionPreference='Stop'
. "$PSScriptRoot\..\updates\ui.ps1" -Mode Check -Source $PSCommandPath -CurrentVersion '0.4.8'
function Set-Busy([bool]$value) {$script:busy=$value}
$script:checks=0
function Assert($value,$message) {if (!$value) {throw $message};$script:checks++}
$root=Join-Path ([IO.Path]::GetTempPath()) ('nunvi-cleanup-test-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($root) | Out-Null
$file=Join-Path $root 'download-synthetic.exe'
$check=[pscustomobject]@{Enabled=$true}
$action=[pscustomobject]@{Enabled=$true}
$status=[pscustomobject]@{Text='Nunvi instalado correctamente'}
$close=[pscustomobject]@{Text='Cerrar'}
$script:installed=$true
try {
    [IO.File]::WriteAllText($file,'synthetic payload only')
    $held=[IO.File]::Open($file,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
    try {
        $script:busy=$true
        Complete-UpdateAction $file
        Assert (!$script:busy) 'Locked download left updater busy and impossible to close'
        Assert (!$check.Enabled -and !$action.Enabled) 'Successful install allowed a duplicate action'
        Assert ($status.Text -eq 'Nunvi instalado correctamente') 'Cleanup changed installation result'
        Assert ([IO.File]::Exists($file)) 'Locked fixture unexpectedly vanished'
    } finally {$held.Dispose()}
    [IO.File]::SetAttributes($file,[IO.FileAttributes]::ReadOnly)
    $script:busy=$true
    Complete-UpdateAction $file
    Assert (!$script:busy) 'Access denied left updater busy'
    [IO.File]::SetAttributes($file,[IO.FileAttributes]::Normal)
    Complete-UpdateAction $file
    Assert (![IO.File]::Exists($file)) 'Unlocked download was not removed'
    $script:installed=$false
    $script:busy=$true
    Complete-UpdateAction $null
    Assert (!$script:busy) 'Cancellation without download left updater busy'
    Write-Output "Update cleanup: $script:checks checks passed; temporary synthetic files only."
} finally {
    $absolute=[IO.Path]::GetFullPath($root)
    $tempRoot=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')+'\'
    if (!$absolute.StartsWith($tempRoot,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($absolute) -notmatch '^nunvi-cleanup-test-[a-f0-9]{32}$') {throw 'Unexpected fixture cleanup root'}
    if ([IO.File]::Exists($file)) {[IO.File]::SetAttributes($file,[IO.FileAttributes]::Normal)}
    Remove-Item -LiteralPath $absolute -Recurse -Force
}
