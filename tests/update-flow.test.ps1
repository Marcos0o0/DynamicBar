$ErrorActionPreference='Stop'
. "$PSScriptRoot/../updates/ui.ps1" -Mode Check -Source $PSCommandPath -CurrentVersion '0.4.11'
$script:checks=0
function Assert($ok,$message) {if (!$ok) {throw $message};$script:checks++}
function Set-Busy([bool]$value) {$script:busy=$value}
function Save-Key([string]$key) {$script:saved=$key}
function Read-AppVersion {throw 'Unexpected installed app access'}
function Fetch {return ($script:fixture | ConvertTo-Json)}
$target=Join-Path ([IO.Path]::GetTempPath()) ('nunvi-missing-'+[guid]::NewGuid().ToString('N'))
$keyBox=[pscustomobject]@{Text=('synthetic-key-for-tests-only-00000000')}
$status=[pscustomobject]@{Text=''}
$progress=[pscustomobject]@{Value=30}
$action=[pscustomobject]@{Enabled=$false}
$check=[pscustomobject]@{Enabled=$true}
$script:fixture=[pscustomobject]@{schema=1;app='dynamicbar-native';arch='x64';version='0.4.12';file='DynamicBar-Native-Windows-0.4.12.exe';size=2048;sha256=('a'*64);notes='Synthetic notes'}
Find-Update
Assert (!$script:busy) 'Search remained busy'
Assert ($script:release.version -eq '0.4.12') 'New version not available for one-click update'
Assert ($script:verifiedKey -ceq $keyBox.Text) 'Verified key not retained'
Assert ($status.Text -match '0.4.12') 'Available version missing'
$script:fixture.version='0.4.11';$script:fixture.file='DynamicBar-Native-Windows-0.4.11.exe'
Find-Update
Assert ($null -eq $script:release) 'Current version still offered installation'
Assert ($status.Text -match 'al dia') 'Up-to-date state missing'
$keyBox.Text='bad'
Find-Update
Assert ($null -eq $script:verifiedKey -and $null -eq $script:release) 'Invalid key retained an installable release'
Assert (!$script:busy) 'Invalid key left search busy'
Assert (Confirm-AppInstall) 'Updating still required a second confirmation after the restart button'
$script:installed=$false
$close=[pscustomobject]@{Text='Cerrar'}
Complete-UpdateAction $null
Assert ($close.Text -eq 'Cerrar') 'Failed action changed close state'
$script:installed=$true
Complete-UpdateAction $null
Assert ($close.Text -eq 'Listo') 'Successful update did not expose a clear completion action'
Write-Output "Update flow: $script:checks checks passed; synthetic release only, no network or profile changes."
