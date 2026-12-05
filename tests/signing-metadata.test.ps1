param([Parameter(Mandatory)][string]$Binary,[string]$ExpectedVersion='0.3.0')
$ErrorActionPreference='Stop'
$info=[Diagnostics.FileVersionInfo]::GetVersionInfo((Resolve-Path -LiteralPath $Binary).Path)
$checks=0
foreach ($pair in @(@('ProductName','DynamicBar'),@('ProductVersion',$ExpectedVersion),@('FileVersion',$ExpectedVersion),@('InternalName','DynamicBar'),@('OriginalFilename','DynamicBar.exe'),@('CompanyName','Marcos0o0'))) {
    if ($info.($pair[0]) -cne $pair[1]) { throw ('Incorrect signing metadata: '+$pair[0]) }
    $checks++
}
Write-Output "Signing metadata: $checks checks passed. No signing performed."
