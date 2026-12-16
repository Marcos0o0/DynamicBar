param(
    [ValidateSet('Install','Check','Shortcut')][string]$Mode = 'Check',
    [Parameter(Mandatory=$true)][string]$Source,
    [Parameter(Mandatory=$true)][string]$CurrentVersion,
    [long]$OwnerHandle = 0
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\core.ps1"
$startupCore=Join-Path $PSScriptRoot 'startup.ps1'
if (![IO.File]::Exists($startupCore)) {$startupCore=Join-Path $PSScriptRoot '..\pc-tools\core.ps1'}
. $startupCore
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, System.Net.Http, System.Security
[Windows.Forms.Application]::EnableVisualStyles()
$script:busy = $false
$script:cancelled = $false
$script:installed = $false
$script:release = $null
$script:verifiedKey = $null
$base = 'https://dynamicbar-updates.marcos-godoy00001.workers.dev/'
$stateDir = Join-Path $env:LOCALAPPDATA 'DynamicBarNativePreview\updates'
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\DynamicBarNative'
$target = Join-Path $installDir 'DynamicBar.exe'
$startupCommand=if ($Mode -eq 'Install') {New-StartupCommand $target} else {''}
$profileLock = Join-Path $env:LOCALAPPDATA 'DynamicBarNativePreview\profile\instance.lock'
$lock = $null
$download = $null
$client = $null

function Assert-UpdateActive {
    [Windows.Forms.Application]::DoEvents()
    if ($script:cancelled) { throw 'Operacion cancelada. La app anterior se conserva.' }
}
function Wait-Task($task) {
    while (!$task.IsCompleted) {
        [Windows.Forms.Application]::DoEvents()
        if ($script:cancelled) { throw 'Operacion cancelada. La app anterior se conserva.' }
        Start-Sleep -Milliseconds 20
    }
    return $task.GetAwaiter().GetResult()
}
function Fetch([string]$name, [string]$key, [long]$limit, [string]$destination = '') {
    Assert-UpdateActive
    $request = [Net.Http.HttpRequestMessage]::new([Net.Http.HttpMethod]::Get, ($base + $name))
    $response = $null; $inputStream = $null; $outputStream = $null
    $createdDestination = $false; $complete = $false
    $timeout = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(180))
    try {
        $request.Headers.Authorization = [Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', $key)
        $response = Wait-Task ($client.SendAsync($request, [Net.Http.HttpCompletionOption]::ResponseHeadersRead, $timeout.Token))
        Assert-UpdateActive
        $code = [int]$response.StatusCode
        if ($code -eq 401 -or $code -eq 403) { throw 'Revisa la clave de la beta e intenta buscar otra vez.' }
        if ($code -eq 404) { throw 'Todavia no hay una version nativa publicada en el canal.' }
        if ($code -ne 200) { throw "El canal no esta disponible (HTTP $code). Intenta mas tarde." }
        if ($response.Content.Headers.ContentLength -gt $limit) { throw 'La descarga supera el tamano permitido.' }
        $inputStream = Wait-Task ($response.Content.ReadAsStreamAsync())
        Assert-UpdateActive
        if ($destination) {
            $outputStream = [IO.File]::Open($destination, [IO.FileMode]::CreateNew)
            $createdDestination = $true
        }
        else { $outputStream = [IO.MemoryStream]::new() }
        $buffer = New-Object byte[] 32768
        $total = 0L
        while ($true) {
            $read = Wait-Task ($inputStream.ReadAsync($buffer, 0, $buffer.Length, $timeout.Token))
            Assert-UpdateActive
            if ($read -eq 0) { break }
            $total += $read
            if ($total -gt $limit) { throw 'La descarga supera el tamano permitido.' }
            $outputStream.Write($buffer, 0, $read)
            if ($destination) {
                $progress.Value = [Math]::Min(100, [int]($total * 100 / $limit))
                $status.Text = "Descargando Nunvi $($script:release.version)... $($progress.Value)%"
            }
        }
        $outputStream.Flush()
        $complete = $true
        if (!$destination) { return [Text.Encoding]::UTF8.GetString($outputStream.ToArray()) }
    } finally {
        $timeout.Cancel(); $timeout.Dispose(); $request.Dispose()
        try {
            if ($outputStream) { $outputStream.Dispose() }
        } finally {
            try {
                if ($inputStream) { $inputStream.Dispose() }
                if ($response) { $response.Dispose() }
            } finally {
                # Remove only a destination created by this failed transfer, after closing its handle.
                if ($createdDestination -and !$complete -and [IO.File]::Exists($destination)) { [IO.File]::Delete($destination) }
            }
        }
    }
}
function Set-UpdateProgress([bool]$indeterminate) {
    $bar=Get-Variable -Name progress -ValueOnly -ErrorAction SilentlyContinue
    if ($null -ne $bar -and $bar.PSObject.Properties['Style']) {
        $bar.Style=if ($indeterminate) {'Marquee'} else {'Continuous'}
        if ($bar.PSObject.Properties['MarqueeAnimationSpeed']) {$bar.MarqueeAnimationSpeed=if ($indeterminate) {30} else {0}}
    }
}
function Set-UpdateStage([string]$message,[bool]$indeterminate=$true) {
    $status.Text=$message
    Set-UpdateProgress $indeterminate
}
function Set-DisplayedVersion([string]$version) {
    $label=Get-Variable -Name versionLabel -ValueOnly -ErrorAction SilentlyContinue
    if ($null -ne $label) {$label.Text="Version actual: $version - Windows x64"}
}
function Set-UpdateFailure([string]$message) {
    Set-UpdateProgress $false
    $bar=Get-Variable -Name progress -ValueOnly -ErrorAction SilentlyContinue
    if ($null -ne $bar) {$bar.Value=0}
    $status.Text=$message
    if ($action.PSObject.Properties['Text']) {$action.Text=if ($Mode -eq 'Install') {'Reintentar instalacion'} else {'Reintentar actualizacion'}}
}
function Set-Busy([bool]$value) {
    $script:busy = $value
    $script:cancelled = $false
    $check.Enabled = !$value
    $action.Enabled = !$value -and ($Mode -eq 'Install' -or $null -ne $script:release)
    $keyBox.Enabled = !$value
    if ($Mode -eq 'Install') {
        $lyricsChoice.Enabled = !$value
        $startupChoice.Enabled = !$value -and $startupState.CanChange
    }
    $close.Text = if ($value) { 'Cancelar' } else { 'Cerrar' }
    if ($value -and $action.PSObject.Properties['Text']) { $action.Text=if ($Mode -eq 'Install') {'Instalar'} else {'Actualizar y reiniciar'} }
    if (!$value) {
        Set-UpdateProgress $false
        $bar=Get-Variable -Name progress -ValueOnly -ErrorAction SilentlyContinue
        if ($null -ne $bar) {$bar.Value=if ($script:installed) {100} else {0}}
    }
}
function Find-Update {
    if ($script:busy) { return }
    Set-Busy $true
    $script:release = $null; $script:verifiedKey = $null
    try {
        $key = $keyBox.Text.Trim()
        if ($key.Length -lt 32 -or $key.Length -gt 512 -or $key -match '[\r\n]') { throw 'Introduce la clave de la beta para buscar actualizaciones.' }
        Set-UpdateStage 'Buscando una version nueva...'; $progress.Value = 0
        $effectiveVersion = $CurrentVersion
        if ([IO.File]::Exists($target)) {
            $installedVersion = Read-AppVersion $target
            if (Test-NewerVersion $installedVersion $effectiveVersion) { $effectiveVersion = $installedVersion }
        }
        Set-DisplayedVersion $effectiveVersion
        $release = Read-Release (Fetch 'native/latest.json' $key 16384)
        Save-Key $key
        $script:verifiedKey = $key
        if (Test-NewerVersion $release.version $effectiveVersion) {
            $script:release = $release
            $status.Text = "Disponible: Nunvi $($release.version)."
            if ($release.PSObject.Properties['notes']) { $status.Text += "`n" + $release.notes }
        } else { $status.Text = "Estas al dia. Nunvi $effectiveVersion es tu version actual." }
    } catch { $status.Text = $_.Exception.Message }
    finally { Set-Busy $false }
}

function Save-Key([string]$key) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($key)
    try {
        $encrypted = [Security.Cryptography.ProtectedData]::Protect($bytes, $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)
        $next = Join-Path $stateDir 'access.next'
        $saved = Join-Path $stateDir 'access.bin'
        [IO.File]::WriteAllBytes($next, $encrypted)
        if ([IO.File]::Exists($saved)) {
            [IO.File]::Replace($next, $saved, ($saved + '.previous'))
            [IO.File]::Delete($saved + '.previous')
        }
        else { [IO.File]::Move($next, $saved) }
    } finally { [Array]::Clear($bytes, 0, $bytes.Length) }
}
function Remove-UpdateDownload([string]$path) {
    # Antivirus or Windows may still hold the verified temporary EXE after installation.
    if (!$path) {return}
    try {if ([IO.File]::Exists($path)) {[IO.File]::Delete($path)}} catch {}
}
function Complete-UpdateAction([string]$path) {
    try {Remove-UpdateDownload $path}
    finally {
        Set-Busy $false
        if ($script:installed) {$check.Enabled=$false;$action.Enabled=$false;$close.Text='Listo'}
    }
}
function Validate-App([string]$path, [string]$expectedVersion = '') {
    $diagnostic = New-AppDiagnostic $path
    try {
    $path = $diagnostic.Path
    Set-UpdateStage 'Comprobando la nueva app... Puede tardar unos minutos; puedes cancelar.'
    $info = [Diagnostics.ProcessStartInfo]::new($path, '--self-check')
    $info.UseShellExecute = $false; $info.CreateNoWindow = $true
    $process = [Diagnostics.Process]::Start($info)
    try {
        $end = [DateTime]::UtcNow.AddSeconds(180)
        while (!$process.HasExited) {
            [Windows.Forms.Application]::DoEvents()
            if ($script:cancelled -or [DateTime]::UtcNow -gt $end) {
                # Only the self-check process started here; never the user's app.
                $process.Kill()
                $process.WaitForExit()
                throw 'No se pudo completar la comprobacion. No se reemplazo la app.'
            }
            Start-Sleep -Milliseconds 30
        }
        if ($process.ExitCode -ne 0) { throw 'La nueva app no supero la comprobacion. No se reemplazo la app.' }
    } finally { $process.Dispose() }
    if ($expectedVersion -and (Read-AppVersion $path) -cne $expectedVersion) {
        throw 'La version del ejecutable no coincide con el anuncio. No se reemplazo la app.'
    }
    } finally { Remove-AppDiagnostic $diagnostic }
}
function Wait-AppExit {
    Set-UpdateStage 'Cerrando Nunvi para actualizar...'
    Assert-UpdateActive
    # A dedicated registered message closes only the non-demo Nunvi root.
    [NativeUpdateExit]::Request()
    $end = [DateTime]::UtcNow.AddSeconds(60)
    while ([IO.File]::Exists($profileLock)) {
        Assert-UpdateActive
        try {
            $probe = [IO.File]::Open($profileLock, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
            $probe.Dispose()
            Assert-UpdateActive
            return
        } catch [IO.IOException] {
            $status.Text = 'Cerrando Nunvi para actualizar... Si tienes una ventana de edición abierta, ciérrala para continuar.'
        }
        [Windows.Forms.Application]::DoEvents()
        if ($script:cancelled -or [DateTime]::UtcNow -gt $end) {
            throw 'Cierra Nunvi desde su bandeja y vuelve a intentar. La app anterior se conserva.'
        }
        Start-Sleep -Milliseconds 100
        [NativeUpdateExit]::Request()
    }
    Assert-UpdateActive
}
function Read-AppVersion([string]$path) {
    return Read-ExecutableVersion $path
}
function Confirm-AppInstall {
    # The update button explicitly authorizes downloading and restarting. First install keeps its consent dialog.
    if ($Mode -eq 'Check') { return $true }
    return [Windows.Forms.MessageBox]::Show(
        "Se reiniciara Nunvi. Guarda antes cualquier texto que aun no hayas anadido a Guardados.`n`nTus archivos guardados, recordatorios y ajustes se conservan.",
        'Instalar Nunvi', 'OKCancel', 'Information') -eq 'OK'
}
function Install-App([string]$payload, $release) {
    Assert-UpdateActive
    Set-UpdateStage 'Verificando la descarga...'
    if (!(Test-Payload $payload $release)) { throw 'La descarga no coincide con su huella. La app anterior se conserva.' }
    Assert-CompatiblePackageIdentity $payload $target
    if ([IO.File]::Exists($target) -and (Test-NewerVersion (Read-AppVersion $target) $release.version)) {
        throw 'Ya tienes una version posterior instalada. No se permite bajar de version.'
    }
    if (!(Confirm-AppInstall)) { return }
    Validate-App $payload $release.version
    if ($script:cancelled) { throw 'Operacion cancelada.' }
    Wait-AppExit
    Assert-UpdateActive
    $hadTarget=[IO.File]::Exists($target)
    $privacySnapshot=$null; $privacyTouched=$false
    $startupSnapshot=$null; $startupTouched=$false; $startupAllowed=$false
    if ($Mode -eq 'Install') {
        $privacySnapshot=Get-LyricsPreference (Split-Path $profileLock -Parent)
        if ($startupState.CanChange) {
            $startupSnapshot=Read-StartupRegistryValue
            $approval=Read-StartupRegistryValue 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
            $startupAllowed=(Get-StartupChoice $startupCommand $hadTarget $startupSnapshot $approval).CanChange
        }
    }
    [IO.Directory]::CreateDirectory($installDir) | Out-Null
    Set-UpdateStage "Instalando Nunvi $($release.version)..."
    Install-Payload $payload $target $release
    try {
        if ($Mode -eq 'Install') {
            $privacyTouched=$true
            Set-LyricsPreference (Split-Path $profileLock -Parent) $lyricsChoice.Checked | Out-Null
            if ($startupAllowed) {
                $startupTouched=$true
                Set-StartupEnabled $startupChoice.Checked $startupCommand {
                    $entry=Read-StartupRegistryValue; if ($null -ne $entry) {return $entry.Value}
                } {param($value) Write-StartupRegistration ([pscustomobject]@{Value=$value;Kind=[Microsoft.Win32.RegistryValueKind]::String})} {Remove-StartupRegistration}
            }
        }
        Set-AppShortcut ([Environment]::GetFolderPath('Programs')) $target $installDir
        Set-UpdateStage "Iniciando Nunvi $($release.version)..."
        Start-Process -FilePath $target -WorkingDirectory $installDir | Out-Null
    } catch {
        $recoveryErrors=@()
        # Attempt every recovery even if one resource can no longer be restored.
        if ($startupTouched) {
            try {Restore-StartupRegistration $startupSnapshot $startupCommand {
                $entry=Read-StartupRegistryValue; if ($null -ne $entry) {return $entry.Value}
            } {param($snapshot) Write-StartupRegistration $snapshot} {Remove-StartupRegistration}} catch {$recoveryErrors+=$_.Exception.Message}
        }
        if ($privacyTouched) {try {Restore-LyricsPreference $privacySnapshot} catch {$recoveryErrors+=$_.Exception.Message}}
        try {
            if ($hadTarget) {Restore-Previous $target}
            else {[IO.File]::Delete($target)}
        } catch {$recoveryErrors+=$_.Exception.Message}
        if ($hadTarget -and !$recoveryErrors.Count -and ($Mode -ne 'Install' -or $lyricsChoice.Checked)) {
            try {Start-Process -FilePath $target -WorkingDirectory $installDir | Out-Null} catch {$recoveryErrors+=$_.Exception.Message}
        }
        if ($recoveryErrors.Count) {throw ('La instalacion fallo. Revisa la recuperacion: '+($recoveryErrors -join ' '))}
        throw 'La instalacion fallo. Se recuperaron la app y los ajustes anteriores.'
    }
    $script:release = $null
    Set-DisplayedVersion $release.version
    $status.Text = "Actualizacion completada: Nunvi $($release.version). Puedes cerrar esta ventana."
    $action.Enabled = $false
    $script:installed = $true
}

# Importing the functions lets offline tests exercise the real downloader without opening a window.
if ($MyInvocation.InvocationName -eq '.') { return }
try {
    if ($Mode -eq 'Shortcut') {
        if ([IO.Path]::GetFullPath($Source) -ine [IO.Path]::GetFullPath($target)) { throw 'Solo se migra el acceso de la app instalada.' }
        Set-AppShortcut ([Environment]::GetFolderPath('Programs')) $target $installDir
        return
    }
    if ($CurrentVersion -notmatch '^\d+\.\d+\.\d+$' -or !(Test-Path -LiteralPath $Source -PathType Leaf)) { throw 'Origen de instalacion no valido.' }
    [IO.Directory]::CreateDirectory($stateDir) | Out-Null
    try { $lock = [IO.File]::Open((Join-Path $stateDir 'update.lock'), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) }
    catch { throw 'Ya hay una ventana de instalacion o actualizacion abierta.' }
    $handler = [Net.Http.HttpClientHandler]::new()
    $handler.AllowAutoRedirect = $false
    $client = [Net.Http.HttpClient]::new($handler)
    $client.DefaultRequestHeaders.UserAgent.ParseAdd("Nunvi-Native/$CurrentVersion")
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class NativeUpdateExit {
    private delegate bool Visit(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] private static extern bool EnumWindows(Visit callback, IntPtr data);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern IntPtr GetProp(IntPtr hwnd, string name);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern uint RegisterWindowMessage(string name);
    [DllImport("user32.dll")] private static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll", EntryPoint="SetWindowLongPtrW")] private static extern IntPtr SetWindowLongPtr(IntPtr hwnd, int index, IntPtr value);
    public static void DetachOwner(IntPtr hwnd) {
        // Settings and the old app close during replacement; keep this updater alive.
        SetWindowLongPtr(hwnd, -8, IntPtr.Zero);
    }
    public static void Request() {
        uint message = RegisterWindowMessage("DynamicBar.NativePreview.UpdateExit.v1");
        if (message == 0) return;
        EnumWindows((hwnd, data) => {
            if (GetProp(hwnd, "DynamicBar.NativePreview.Instance.profile.v1") != IntPtr.Zero)
                PostMessage(hwnd, message, IntPtr.Zero, IntPtr.Zero);
            return true;
        }, IntPtr.Zero);
    }
}
'@
    $form = [Windows.Forms.Form]::new()
    $form.Text = 'Nunvi - actualizaciones'
    $form.ClientSize = [Drawing.Size]::new(480, 330)
    $form.FormBorderStyle = 'FixedDialog'; $form.MaximizeBox = $false
    $form.StartPosition = 'CenterScreen'
    $form.Font = [Drawing.Font]::new('Segoe UI', 10)
    $heading = [Windows.Forms.Label]::new()
    $heading.Text = if ($Mode -eq 'Install') { 'Instalar Nunvi' } else { 'Actualizaciones de Nunvi' }
    $heading.Font = [Drawing.Font]::new('Segoe UI', 15, [Drawing.FontStyle]::Bold)
    $heading.SetBounds(22, 18, 436, 32)
    $versionLabel = [Windows.Forms.Label]::new()
    $versionLabel.Text = "Version actual: $CurrentVersion - Windows x64"
    $versionLabel.SetBounds(24, 58, 430, 24)
    $keyLabel = [Windows.Forms.Label]::new()
    $keyLabel.Text = 'Clave de la beta (se guarda cifrada en este usuario)'
    $keyLabel.SetBounds(24, 94, 430, 24)
    $keyBox = [Windows.Forms.TextBox]::new()
    $keyBox.UseSystemPasswordChar = $true; $keyBox.MaxLength = 512
    $keyBox.SetBounds(24, 122, 430, 28)
    $status = [Windows.Forms.Label]::new()
    $status.SetBounds(24, 164, 430, 70)
    $status.Text = if ($Mode -eq 'Install') {
        'Se instalara para tu usuario, sin permisos de administrador. El acceso de Inicio abrira siempre la misma app.'
    } else { 'Buscaremos la version mas reciente. Actualizar reinicia Nunvi; guarda antes tus cambios pendientes.' }
    $progress = [Windows.Forms.ProgressBar]::new()
    $progress.SetBounds(24, 242, 430, 6)
    $check = [Windows.Forms.Button]::new(); $check.Text = 'Buscar'
    $check.SetBounds(24, 273, 90, 34)
    $action = [Windows.Forms.Button]::new()
    $action.Text = if ($Mode -eq 'Install') { 'Instalar' } else { 'Actualizar y reiniciar' }
    $action.SetBounds(124, 273, 204, 34)
    $action.Enabled = $Mode -eq 'Install'
    $close = [Windows.Forms.Button]::new(); $close.Text = 'Cerrar'
    $close.SetBounds(338, 273, 116, 34)
    $form.Controls.AddRange(@($heading,$versionLabel,$keyLabel,$keyBox,$status,$progress,$check,$action,$close))
    if ($Mode -eq 'Check') {
        $form.ClientSize=[Drawing.Size]::new(480,370)
        $restartNote=[Windows.Forms.Label]::new()
        $restartNote.Text='Actualizar reinicia Nunvi. Guarda antes textos y ajustes pendientes.'
        $restartNote.SetBounds(24,244,430,34)
        $form.Controls.Add($restartNote)
        $progress.SetBounds(24,286,430,6)
        $check.SetBounds(24,313,90,34);$action.SetBounds(124,313,204,34);$close.SetBounds(338,313,116,34)
        $form.AcceptButton=$action
    }

    if ($Mode -eq 'Install') {
        $form.ClientSize=[Drawing.Size]::new(480,575)
        $policy=[Windows.Forms.TextBox]::new()
        $policy.Multiline=$true; $policy.ReadOnly=$true; $policy.ScrollBars='Vertical'
        $policy.SetBounds(24,94,430,200)
        $policy.Text=@'
PRIVACIDAD DE NUNVI

La app conserva tus elementos de Guardados, recordatorios y ajustes en este equipo. Copias captura automaticamente durante la sesion y Notificaciones recibe con permiso de Windows. Puedes desactivarlas en Ajustes > Uso; ese contenido no se envia a Nunvi ni a LRCLIB.

Si permites las letras, LRCLIB recibe titulo, artista y duracion de la cancion para buscarlas. Tambien recibe la IP y los datos normales de HTTPS, con nombre/version de la app y URL de contacto. No necesita tu cuenta de musica. Desmarca la opcion inferior para evitar estas consultas; puedes cambiarla despues en Ajustes. Una consulta ya enviada puede terminar al desactivar.

Si hay una clave de beta guardada, la app instalada consulta novedades en Cloudflare al minuto de iniciar y cada seis horas. Solo muestra un aviso; descargar e instalar requiere tu accion. Tambien puedes buscar manualmente. La clave se guarda cifrada para tu usuario de Windows. Abrir archivos o enlaces los entrega a Windows y a la aplicacion asociada.

Politica y desinstalacion: https://github.com/Marcos0o0/DynamicBar/blob/main/PRIVACY.md
'@
        $lyricsChoice=[Windows.Forms.CheckBox]::new()
        $lyricsChoice.Text='Permitir consultas de letras a LRCLIB'
        $lyricsChoice.SetBounds(24,306,430,24)
        $lyricsChoice.Checked=(Get-LyricsPreference (Split-Path $profileLock -Parent)).Enabled
        $startupChoice=[Windows.Forms.CheckBox]::new()
        $startupChoice.Text='Iniciar Nunvi con Windows'
        $startupChoice.SetBounds(24,338,430,24)
        try {
            $startupState=Get-StartupChoice $startupCommand ([IO.File]::Exists($target)) (Read-StartupRegistryValue) (Read-StartupRegistryValue 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run')
        } catch {$startupState=[pscustomobject]@{Enabled=$false;CanChange=$false;Reason='No se pudo leer el inicio con Windows. No se modificara.'}}
        $startupChoice.Checked=$startupState.Enabled
        $startupChoice.Enabled=$startupState.CanChange
        $startupNote=[Windows.Forms.Label]::new()
        $startupNote.SetBounds(24,366,430,46)
        $startupNote.Text=if ($startupState.Reason) {$startupState.Reason} else {'Puedes cambiarlo despues en Ajustes > Inicio con Windows.'}
        $status.SetBounds(24,420,430,70)
        $progress.SetBounds(24,498,430,6)
        $check.SetBounds(24,529,90,34);$action.SetBounds(124,529,204,34);$close.SetBounds(338,529,116,34)
        $form.Controls.AddRange(@($policy,$lyricsChoice,$startupChoice,$startupNote))
    }
    if ($Mode -eq 'Install') { $keyBox.Visible = $false; $keyLabel.Visible = $false; $check.Visible = $false }
    $changeKey = [Windows.Forms.LinkLabel]::new()
    $changeKey.Text='Cambiar clave de beta'
    $changeKey.SetBounds(24,94,430,24)
    $changeKey.Visible=$false
    $form.Controls.Add($changeKey)
    $form.BackColor=[Drawing.Color]::FromArgb(29,30,36)
    $form.ForeColor=[Drawing.Color]::FromArgb(239,238,234)
    foreach ($button in @($check,$action,$close)) {
        $button.FlatStyle='Flat'
        $button.FlatAppearance.BorderSize=0
        $button.BackColor=[Drawing.Color]::FromArgb(44,45,54)
        $button.ForeColor=$form.ForeColor
    }
    $action.BackColor=[Drawing.Color]::FromArgb(239,238,234)
    $action.ForeColor=$form.BackColor
    $keyBox.BackColor=[Drawing.Color]::FromArgb(39,40,48)
    $keyBox.ForeColor=$form.ForeColor
    $keyBox.BorderStyle='FixedSingle'
    $changeKey.LinkColor=[Drawing.Color]::FromArgb(162,200,229)
    $changeKey.ActiveLinkColor=$changeKey.LinkColor
    $changeKey.Add_LinkClicked({
        if (!$script:busy) {
            $changeKey.Visible=$false
            $keyLabel.Visible=$true;$keyBox.Visible=$true
            $status.SetBounds(24,164,430,70)
            $keyBox.Focus();$keyBox.SelectAll()
        }
    })
    $savedKey = Join-Path $stateDir 'access.bin'
    if ([IO.File]::Exists($savedKey)) {
        try {
            $clear = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($savedKey), $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)
            $keyBox.Text = [Text.Encoding]::UTF8.GetString($clear)
            [Array]::Clear($clear, 0, $clear.Length)
        } catch { $status.Text = 'No se pudo leer la clave guardada. Introducela otra vez.' }
    }
    $script:installed = $false
    $check.Add_Click({ Find-Update })
    $keyBox.Add_TextChanged({ if (!$script:busy) { $script:release = $null; $script:verifiedKey = $null; $action.Enabled = $Mode -eq 'Install' } })
    $action.Add_Click({
        if ($script:busy) { return }
        Set-Busy $true
        try {
            [NativeUpdateExit]::DetachOwner($form.Handle)
            if ($Mode -eq 'Install') {
                $release = [pscustomobject]@{ version=$CurrentVersion; size=(Get-Item -LiteralPath $Source).Length; sha256=(Get-UpdateFileHash $Source) }
                Install-App $Source $release
            } else {
                if (!$script:release -or !$script:verifiedKey) { throw 'Busca primero una version nueva.' }
                $download = Join-Path $stateDir ('download-' + [guid]::NewGuid() + '.exe')
                Set-UpdateStage "Descargando Nunvi $($script:release.version)..." $false
                $progress.Value=0
                Fetch ('native/' + $script:release.file) $script:verifiedKey $script:release.size $download
                Install-App $download $script:release
            }
        } catch { Set-UpdateFailure $_.Exception.Message }
        finally {
            Complete-UpdateAction $download
        }
    })
    $close.Add_Click({ if ($script:busy) { $script:cancelled = $true } else { $form.Close() } })
    $form.Add_FormClosing({ param($sender, $eventArgs) if ($script:busy) { $eventArgs.Cancel = $true; $script:cancelled = $true } })
    $form.Add_Shown({
        if ($Mode -eq 'Check') {
            if ($keyBox.Text.Trim().Length -ge 32) {
                $keyLabel.Visible=$false;$keyBox.Visible=$false;$changeKey.Visible=$true
                $status.SetBounds(24,130,430,104)
                Find-Update
            } else {
                $status.Text='Introduce la clave de beta una vez y pulsa Buscar. Se recordara en este equipo.'
                $keyBox.Focus()
            }
        }
    })
    $windowScript=Join-Path $PSScriptRoot 'window.ps1'
    if (![IO.File]::Exists($windowScript)) {$windowScript=Join-Path $PSScriptRoot '../scripts/window.ps1'}
    . $windowScript
    Show-NunviDialog $form $OwnerHandle
} catch {
    [void][Windows.Forms.MessageBox]::Show($_.Exception.Message, 'Nunvi', 'OK', 'Error')
} finally {
    Remove-UpdateDownload $download
    if ($client) { $client.Dispose() }
    if ($lock) { $lock.Dispose() }
    # Only our embedded scripts, in the unique helper directory created by Rust.
    if ((Split-Path $PSScriptRoot -Leaf) -match '^helper-[0-9]+-[0-9]+$' -and
        [IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent)) -eq [IO.Path]::GetFullPath($stateDir)) {
        foreach ($name in @('ui.ps1','core.ps1','startup.ps1','window.ps1')) {
            try { [IO.File]::Delete((Join-Path $PSScriptRoot $name)) } catch {}
        }
        try { [IO.Directory]::Delete($PSScriptRoot) } catch {}
    }
}
