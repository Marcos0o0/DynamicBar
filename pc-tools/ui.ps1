param([ValidateSet('Brightness','Startup')][string]$Mode='Brightness',[switch]$SelfCheck,[long]$OwnerHandle=0)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()
. "$PSScriptRoot\core.ps1"
$script:worker=$null
$script:operation=$null
$script:monitors=@()
$timer=$null
$core=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'core.ps1'))
$target=Join-Path $env:LOCALAPPDATA 'Programs\DynamicBarNative\DynamicBar.exe'
$startupCommand=New-StartupCommand $target
$script:mutex=$null
$script:ownsMutex=$false

function Read-Startup {
    $entry=Read-StartupRegistryValue
    if ($null -ne $entry) {return $entry.Value}
}
function Update-StartupView {
    $registration=Read-StartupRegistryValue
    $choice=Get-StartupChoice $startupCommand $true $registration (Read-StartupRegistryValue 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run')
    $value=if ($null -ne $registration) {$registration.Value} else {$null}
    $script:startupValue=$value
    $state.Text=if ($choice.Reason) {$choice.Reason} elseif ($choice.Enabled) {'Activado para tu usuario. Windows puede retrasar el inicio.'} else {'Desactivado. No se iniciara automaticamente.'}
    $apply.Text=if ($value -ceq $startupCommand) {'Desactivar inicio'} else {'Activar inicio'}
    $apply.Enabled=(Test-Path -LiteralPath $target -PathType Leaf) -and $choice.CanChange
    if (!(Test-Path -LiteralPath $target -PathType Leaf)) {$state.Text='Instala primero Nunvi desde Ajustes. El inicio automatico usa la instalacion fija.'}
}
function Start-Brightness($id='', [int]$level=-1) {
    if ($script:worker) {return}
    $apply.Enabled=$false;$refresh.Enabled=$false;$displays.Enabled=$false;$number.Enabled=$false
    $state.Text=if ($id) {'Aplicando y comprobando el brillo...'} else {'Detectando pantallas compatibles...'}
    $script:worker=[PowerShell]::Create()
    # The arguments enter the runspace as values; display identifiers are never script text.
    [void]$script:worker.AddScript('param($core,$id,$level) . ([scriptblock]::Create($core)); if ($id) {Set-MonitorBrightness $id $level | Out-Null}; Get-BrightnessMonitors').AddArgument($core).AddArgument($id).AddArgument($level)
    $script:operation=$script:worker.BeginInvoke()
    $timer.Start()
}
try {
    $script:mutex=[Threading.Mutex]::new($false,('Local\DynamicBar.PCTools.'+$Mode))
    try {$script:ownsMutex=$script:mutex.WaitOne(0)} catch [Threading.AbandonedMutexException] {$script:ownsMutex=$true}
    if (!$script:ownsMutex) {throw 'Este control de Nunvi ya esta abierto.'}
    $form=[Windows.Forms.Form]::new()
    $form.Text=if ($Mode -eq 'Brightness') {'Nunvi - brillo'} else {'Nunvi - inicio con Windows'}
    $form.ClientSize=[Drawing.Size]::new(500,300)
    $form.StartPosition='CenterScreen';$form.FormBorderStyle='FixedDialog';$form.MaximizeBox=$false
    $form.Font=[Drawing.Font]::new('Segoe UI',10)
    $title=[Windows.Forms.Label]::new();$title.SetBounds(22,18,456,36)
    $title.Font=[Drawing.Font]::new('Segoe UI',16,[Drawing.FontStyle]::Bold)
    $title.Text=if ($Mode -eq 'Brightness') {'Brillo de pantalla'} else {'Inicio con Windows'}
    $description=[Windows.Forms.Label]::new();$description.SetBounds(24,64,452,46)
    $description.Text=if ($Mode -eq 'Brightness') {'Selecciona una pantalla compatible. El cambio solo se aplica al pulsar Aplicar.'} else {'Abrir Nunvi al iniciar tu sesion. Puedes desactivarlo aqui cuando quieras; no requiere administrador.'}
    $displays=[Windows.Forms.ComboBox]::new();$displays.SetBounds(24,116,300,30);$displays.DropDownStyle='DropDownList'
    $number=[Windows.Forms.NumericUpDown]::new();$number.SetBounds(340,116,100,30);$number.Minimum=0;$number.Maximum=100;$number.Increment=5
    $state=[Windows.Forms.Label]::new();$state.SetBounds(24,162,452,68)
    $refresh=[Windows.Forms.Button]::new();$refresh.Text='Detectar';$refresh.SetBounds(24,246,100,32)
    $apply=[Windows.Forms.Button]::new();$apply.Text='Aplicar';$apply.SetBounds(134,246,220,32)
    $close=[Windows.Forms.Button]::new();$close.Text='Cerrar';$close.SetBounds(366,246,110,32)
    $form.Controls.AddRange(@($title,$description,$displays,$number,$state,$refresh,$apply,$close))
    $timer=[Windows.Forms.Timer]::new();$timer.Interval=100
    $timer.Add_Tick({
        if (!$script:operation -or !$script:operation.IsCompleted) {return}
        $timer.Stop()
        $selected=if ($displays.SelectedIndex -ge 0 -and $displays.SelectedIndex -lt $script:monitors.Count) {$script:monitors[$displays.SelectedIndex].id} else {''}
        try {
            $result=@($script:worker.EndInvoke($script:operation))
            if ($script:worker.HadErrors) {throw 'Consulta de brillo no disponible.'}
            $script:monitors=$result
            $displays.Items.Clear()
            for ($i=0;$i -lt $result.Count;$i++) {[void]$displays.Items.Add(('Pantalla {0} - {1}%' -f ($i+1),$result[$i].level))}
            $index=0
            for ($i=0;$i -lt $result.Count;$i++) {if ($result[$i].id -ceq $selected) {$index=$i}}
            if ($result.Count) {$displays.SelectedIndex=$index;$number.Value=$result[$index].level}
            $state.Text=if ($result.Count) {'Brillo leido de Windows. Puedes aplicar otro nivel o volver a detectar.'} else {'Esta pantalla no permite ajustar el brillo mediante Windows. Usa sus controles fisicos.'}
        } catch {
            $script:monitors=@();$displays.Items.Clear()
            $state.Text='No se pudo consultar o cambiar el brillo. La pantalla puede no ser compatible. Puedes volver a detectar.'
        } finally {
            $script:worker.Dispose();$script:worker=$null;$script:operation=$null
            $refresh.Enabled=$true;$apply.Enabled=$script:monitors.Count -gt 0
            $displays.Enabled=$script:monitors.Count -gt 0;$number.Enabled=$script:monitors.Count -gt 0
        }
    })
    $displays.Add_SelectedIndexChanged({if ($displays.SelectedIndex -ge 0 -and $displays.SelectedIndex -lt $script:monitors.Count) {$number.Value=$script:monitors[$displays.SelectedIndex].level}})
    $refresh.Add_Click({Start-Brightness})
    $apply.Add_Click({
        if ($Mode -eq 'Brightness') {
            if ($displays.SelectedIndex -ge 0 -and $displays.SelectedIndex -lt $script:monitors.Count) {Start-Brightness $script:monitors[$displays.SelectedIndex].id ([int]$number.Value)}
            return
        }
        try {
            if (!(Test-Path -LiteralPath $target -PathType Leaf)) {throw 'Instala primero DynamicBar.'}
            $choice=Get-StartupChoice $startupCommand $true (Read-StartupRegistryValue) (Read-StartupRegistryValue 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run')
            if (!$choice.CanChange) {throw $choice.Reason}
            $enable=$script:startupValue -cne $startupCommand
            Set-StartupEnabled $enable $startupCommand {Read-Startup} {
                param($value)
                Write-StartupRegistration ([pscustomobject]@{Value=$value;Kind=[Microsoft.Win32.RegistryValueKind]::String})
            } {Remove-StartupRegistration}
            Update-StartupView
        } catch {$state.Text=$_.Exception.Message}
    })
    $close.Add_Click({$form.Close()})
    if ($SelfCheck) {
        # Synthetic WMI inside the same asynchronous path. No registry, devices or visible windows.
        $core += @'

function Get-CimInstance {param($Namespace,$ClassName,$OperationTimeoutSec)
 if ($ClassName -eq 'WmiMonitorBrightness') {[pscustomobject]@{InstanceName='fixture-monitor';CurrentBrightness=42;Active=$true}}
 else {[pscustomobject]@{InstanceName='fixture-monitor'}}
}
function Invoke-CimMethod {param($InputObject,$MethodName,$Arguments,$OperationTimeoutSec)
 [pscustomobject]@{ReturnValue=0}
}
'@
        Start-Brightness
        $end=[DateTime]::UtcNow.AddSeconds(10)
        while ($script:worker -and [DateTime]::UtcNow -lt $end) {[Windows.Forms.Application]::DoEvents();Start-Sleep -Milliseconds 20}
        if ($script:worker -or $script:monitors.Count -ne 1 -or $number.Value -ne 42 -or !$apply.Enabled) {throw 'Hidden brightness fixture failed.'}
        Start-Brightness 'fixture-monitor' 50
        $end=[DateTime]::UtcNow.AddSeconds(10)
        while ($script:worker -and [DateTime]::UtcNow -lt $end) {[Windows.Forms.Application]::DoEvents();Start-Sleep -Milliseconds 20}
        if ($script:worker -or $script:monitors.Count -ne 1 -or $form.Visible) {throw 'Hidden brightness write fixture failed.'}
        Write-Output 'PC dialog: hidden asynchronous synthetic read/write passed.'
        return
    }
    if ($Mode -eq 'Startup') {
        $displays.Visible=$false;$number.Visible=$false;$refresh.Visible=$false
        Update-StartupView
    } else {
        $apply.Enabled=$false;$number.Enabled=$false;$displays.Enabled=$false
        $form.Add_Shown({Start-Brightness})
    }
    $windowScript=Join-Path $PSScriptRoot 'window.ps1'
    if (![IO.File]::Exists($windowScript)) {$windowScript=Join-Path $PSScriptRoot '../scripts/window.ps1'}
    . $windowScript
    Show-NunviDialog $form $OwnerHandle
} catch {if ($SelfCheck) {throw};[void][Windows.Forms.MessageBox]::Show($_.Exception.Message,'Nunvi','OK','Error')}
finally {
    if ($timer) {$timer.Stop();$timer.Dispose()}
    if ($script:worker) {
        # Stop only our WMI runspace; closing never starts a new write.
        $script:worker.Stop();$script:worker.Dispose()
    }
    if ($script:ownsMutex) {$script:mutex.ReleaseMutex()}
    if ($script:mutex) {$script:mutex.Dispose()}
    if ((Split-Path $PSScriptRoot -Leaf) -match '^pc-helper-[0-9]+-[0-9]+$' -and
        [IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent)) -eq [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'DynamicBarNativePreview\pc-tools'))) {
        foreach ($name in @('core.ps1','ui.ps1','window.ps1')) {try {[IO.File]::Delete((Join-Path $PSScriptRoot $name))}catch{}}
        try {[IO.Directory]::Delete($PSScriptRoot)}catch{}
    }
}
