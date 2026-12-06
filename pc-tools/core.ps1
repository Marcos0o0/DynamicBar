Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
function New-StartupCommand([string]$path) {
    if (![IO.Path]::IsPathRooted($path) -or $path.Contains('"') -or $path.Contains("`r") -or $path.Contains("`n") -or $path.Length -gt 250) {throw 'Ruta de inicio no valida.'}
    return '"'+$path+'"'
}
function Set-StartupEnabled([bool]$enabled,[string]$command,[scriptblock]$read,[scriptblock]$write,[scriptblock]$remove) {
    $current=& $read
    if ($null -ne $current -and $current -cne $command) {throw 'Existe otra configuracion con este nombre. No se modifico.'}
    if ($enabled -and $null -eq $current) {& $write $command} elseif (!$enabled -and $current -ceq $command) {& $remove}
    $after=& $read
    if (($enabled -and $after -cne $command) -or (!$enabled -and $null -ne $after)) {throw 'No se pudo comprobar el cambio de inicio con Windows.'}
}
function Read-StartupRegistryValue([string]$subkey='Software\Microsoft\Windows\CurrentVersion\Run') {
    $key=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($subkey,$false)
    if (!$key) {return $null}
    try {
        $value=$key.GetValue('DynamicBarNative',$null,[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if ($null -eq $value) {return $null}
        return [pscustomobject]@{Value=$value;Kind=$key.GetValueKind('DynamicBarNative')}
    } finally {$key.Dispose()}
}
function Write-StartupRegistration($snapshot) {
    $key=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Software\Microsoft\Windows\CurrentVersion\Run',$true)
    try {$key.SetValue('DynamicBarNative',$snapshot.Value,$snapshot.Kind)} finally {$key.Dispose()}
}
function Remove-StartupRegistration {
    $key=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run',$true)
    if ($key) {try {$key.DeleteValue('DynamicBarNative',$false)} finally {$key.Dispose()}}
}
function Get-StartupChoice([string]$command,[bool]$installed,$registration,$approval) {
    $reason=''
    if ($null -ne $registration -and ($registration.Value -isnot [string] -or $registration.Value -cne $command -or $registration.Kind -notin @([Microsoft.Win32.RegistryValueKind]::String,[Microsoft.Win32.RegistryValueKind]::ExpandString))) {
        $reason='Existe otra configuracion de inicio con este nombre. No se modificara.'
    } elseif ($null -ne $approval -and ($approval.Kind -ne [Microsoft.Win32.RegistryValueKind]::Binary -or $approval.Value -isnot [byte[]] -or $approval.Value.Length -ne 12 -or $approval.Value[0] -notin @(2,6))) {
        # StartupApproved belongs to Windows; never erase or rewrite its disabled/unknown state.
        $reason='Windows controla este inicio. Revisa Nunvi en Configuracion > Aplicaciones > Inicio.'
    }
    return [pscustomobject]@{Enabled=(!$reason -and ($null -ne $registration -or !$installed));CanChange=(!$reason);Reason=$reason}
}
function Restore-StartupRegistration($snapshot,[string]$command,[scriptblock]$read,[scriptblock]$write,[scriptblock]$remove) {
    $current=& $read
    if ($null -ne $current -and $current -cne $command) {throw 'El inicio cambio durante la instalacion. No se reemplazo la configuracion ajena.'}
    if ($null -eq $snapshot) {if ($null -ne $current) {& $remove}}
    else {& $write $snapshot}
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
