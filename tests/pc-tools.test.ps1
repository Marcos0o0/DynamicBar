$ErrorActionPreference='Stop'
. "$PSScriptRoot\..\pc-tools\core.ps1"
$script:checks=0
function Assert($ok,$message) {if (!$ok) {throw $message};$script:checks++}
function Reject([scriptblock]$work) {$failed=$false;try {& $work | Out-Null}catch{$failed=$true};Assert $failed 'Expected rejection'}
Assert ((New-StartupCommand 'C:\Users\Test User\DynamicBar.exe') -eq '"C:\Users\Test User\DynamicBar.exe"') 'Startup quoting failed'
Reject {New-StartupCommand 'C:\bad"\DynamicBar.exe'}
Reject {New-StartupCommand 'relative.exe'}
$script:monitors=@([pscustomobject]@{InstanceName='screen-a';CurrentBrightness=30;Active=$true},[pscustomobject]@{InstanceName='screen-b';CurrentBrightness=70;Active=$true})
$script:methods=@([pscustomobject]@{InstanceName='screen-a'},[pscustomobject]@{InstanceName='screen-b'})
$script:lastSet=$null
function Get-CimInstance {param($Namespace,$ClassName,$OperationTimeoutSec)
 if ($ClassName -eq 'WmiMonitorBrightness') {return $script:monitors};return $script:methods
}
function Invoke-CimMethod {param($InputObject,$MethodName,$Arguments,$OperationTimeoutSec)
 $script:lastSet=@($InputObject.InstanceName,$Arguments.Brightness);[pscustomobject]@{ReturnValue=0}
}
$found=@(Get-BrightnessMonitors)
Assert ($found.Count -eq 2) 'Both monitors should be listed'
Assert ($found[1].level -eq 70) 'Wrong current brightness'
Set-MonitorBrightness 'screen-b' 40 | Out-Null
Assert ($script:lastSet[0] -eq 'screen-b' -and $script:lastSet[1] -eq 40) 'Wrong display changed'
Reject {Set-MonitorBrightness 'missing' 50}
Reject {Set-MonitorBrightness 'screen-a' 101}
Reject {Set-MonitorBrightness 'screen-a' -1}
$script:methods=@()
Reject {Set-MonitorBrightness 'screen-a' 40}
$script:monitors=@()
Assert (@(Get-BrightnessMonitors).Count -eq 0) 'Unsupported display must not be invented'
Write-Output "PC tools: $script:checks checks passed with synthetic monitors; no devices or startup changed."
$script:registration=$null
$read={return $script:registration}
$write={param($value) $script:registration=$value}
$remove={$script:registration=$null}
$command=New-StartupCommand 'C:\Users\Test User\DynamicBar.exe'
Set-StartupEnabled $true $command $read $write $remove
Assert ($script:registration -ceq $command) 'Activation did not write the exact quoted command'
Set-StartupEnabled $false $command $read $write $remove
Assert ($null -eq $script:registration) 'Deactivation did not remove our entry'
$script:registration='another-app.exe'
Reject {Set-StartupEnabled $true $command $read $write $remove}
Assert ($script:registration -ceq 'another-app.exe') 'Unrelated startup was modified'
$script:registration=$null
Reject {Set-StartupEnabled $true $command $read {} $remove}
Assert ($null -eq $script:registration) 'Failed startup write changed state'
Write-Output "PC tools total: $script:checks checks passed; startup uses a memory fixture."
