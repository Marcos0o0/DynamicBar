Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
function New-StartupCommand([string]$path) {
    if (![IO.Path]::IsPathRooted($path) -or $path.Contains('"') -or $path.Contains("`r") -or $path.Contains("`n") -or $path.Length -gt 250) {throw 'Ruta de inicio no valida.'}
    return '"'+$path+'"'
}
function Set-StartupEnabled([bool]$enabled,[string]$command,[scriptblock]$read,[scriptblock]$write,[scriptblock]$remove) {
    $current=& $read
    if ($null -ne $current -and $current -cne $command) {throw 'Existe otra configuracion con este nombre. No se modifico.'}
    if ($enabled) {& $write $command} elseif ($current -ceq $command) {& $remove}
    $after=& $read
    if (($enabled -and $after -cne $command) -or (!$enabled -and $null -ne $after)) {throw 'No se pudo comprobar el cambio de inicio con Windows.'}
}
function Get-BrightnessMonitors {
    $monitors=@(Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness -OperationTimeoutSec 3)
    foreach ($monitor in $monitors) {
        if ($monitor.Active -and $monitor.CurrentBrightness -ge 0 -and $monitor.CurrentBrightness -le 100) {
            [pscustomobject]@{id=[string]$monitor.InstanceName;level=[int]$monitor.CurrentBrightness}
        }
    }
}
function Set-MonitorBrightness([string]$id,[int]$level) {
    if ($level -lt 0 -or $level -gt 100) {throw 'El brillo debe estar entre 0 y 100.'}
    $current=@(Get-BrightnessMonitors | Where-Object {$_.id -ceq $id})
    $method=@(Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods -OperationTimeoutSec 3 | Where-Object {$_.InstanceName -ceq $id})
    if ($current.Count -ne 1 -or $method.Count -ne 1) {throw 'La pantalla ya no esta disponible. Vuelve a detectar las pantallas.'}
    $result=Invoke-CimMethod -InputObject $method[0] -MethodName WmiSetBrightness -Arguments @{Timeout=[uint32]1;Brightness=[byte]$level} -OperationTimeoutSec 3
    if ($result.ReturnValue -ne 0) {throw 'Windows no pudo aplicar el brillo.'}
    return @(Get-BrightnessMonitors | Where-Object {$_.id -ceq $id})
}
