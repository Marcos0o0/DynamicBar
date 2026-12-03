param([string]$Source='', [ValidateSet('Zip','Png','Jpeg')][string]$Format='Zip', [switch]$SelfCheck)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()
$core=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'core.ps1'))
$script:worker=$null;$script:pending=$null;$script:output=$null;$script:closePending=$false
$script:state=[hashtable]::Synchronized(@{Cancel=$false;Bytes=0L;Total=0L})
$timer=$null;$fixture=$null
$script:mutex=$null;$script:ownsMutex=$false

function Start-Work([string]$destination) {
    if ($script:worker) {return}
    $script:output=$null;$script:state.Cancel=$false;$script:state.Bytes=0L;$script:state.Total=0L
    $create.Enabled=$false;$folder.Enabled=$false;$close.Text='Cancelar'
    $status.Text='Procesando una copia. El original se conserva.'
    $progress.Style='Marquee'
    $script:worker=[PowerShell]::Create()
    [void]$script:worker.AddScript('param($core,$source,$destination,$format,$state) . ([scriptblock]::Create($core)); Invoke-FileAction $source $destination $format $state').AddArgument($core).AddArgument($Source).AddArgument($destination).AddArgument($Format).AddArgument($script:state)
    $script:pending=$script:worker.BeginInvoke()
    $timer.Start()
}
function Poll-Work {
    if (!$script:worker) {return}
    if ($Format -eq 'Zip' -and $script:state.Total -gt 0) {
        $progress.Style='Continuous'
        $progress.Value=[Math]::Min(100,[int]($script:state.Bytes*100.0/$script:state.Total))
    }
    if (!$script:pending.IsCompleted) {return}
    $timer.Stop()
    try {
        $result=@($script:worker.EndInvoke($script:pending))
        if ($script:worker.HadErrors) {throw $script:worker.Streams.Error[0].Exception}
        if ($result.Count -ne 1 -or ![IO.File]::Exists([string]$result[0])) {throw 'No se pudo comprobar el archivo de salida.'}
        $script:output=[string]$result[0]
        $status.Text="Resultado guardado:`n$($script:output)"
        $folder.Enabled=$true;$progress.Style='Continuous';$progress.Value=100
    } catch {
        $status.Text=if ($script:state.Cancel) {'Operacion cancelada. No se publico un resultado incompleto.'} else {$_.Exception.Message}
        $progress.Style='Continuous';$progress.Value=0
    } finally {
        $script:worker.Dispose();$script:worker=$null;$script:pending=$null
        $create.Enabled=$true;$close.Text='Cerrar'
        if ($script:closePending) {$form.Close()}
    }
}
try {
    if ($SelfCheck) {
        $fixture=Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-file-ui-'+[guid]::NewGuid())
        [IO.Directory]::CreateDirectory($fixture) | Out-Null
        $Source=Join-Path $fixture 'fixture.txt';[IO.File]::WriteAllText($Source,'synthetic file')
        $Format='Zip'
    }
    if (![IO.Path]::IsPathRooted($Source) -or ![IO.File]::Exists($Source)) {throw 'El archivo original ya no esta disponible.'}
    $script:mutex=[Threading.Mutex]::new($false,'Local\DynamicBar.FileTools')
    try {$script:ownsMutex=$script:mutex.WaitOne(0)} catch [Threading.AbandonedMutexException] {$script:ownsMutex=$true}
    if (!$script:ownsMutex) {throw 'Ya hay una ventana de acciones de archivo abierta.'}
    $form=[Windows.Forms.Form]::new();$form.Text='DynamicBar - acciones de archivo'
    $form.ClientSize=[Drawing.Size]::new(540,328);$form.StartPosition='CenterScreen';$form.FormBorderStyle='FixedDialog';$form.MaximizeBox=$false
    $form.Font=[Drawing.Font]::new('Segoe UI',10)
    $heading=[Windows.Forms.Label]::new();$heading.SetBounds(22,18,496,36);$heading.Font=[Drawing.Font]::new('Segoe UI',16,[Drawing.FontStyle]::Bold)
    $heading.Text=switch ($Format) {'Zip' {'Crear ZIP'} 'Png' {'Convertir a PNG'} 'Jpeg' {'Convertir a JPG'}}
    $sourceLabel=[Windows.Forms.TextBox]::new();$sourceLabel.ReadOnly=$true;$sourceLabel.SetBounds(24,66,492,30);$sourceLabel.Text=$Source
    $description=[Windows.Forms.Label]::new();$description.SetBounds(24,110,492,46)
    $description.Text=if ($Format -eq 'Jpeg') {'Crea una imagen nueva. Las transparencias tendran fondo blanco; el original se conserva.'} elseif ($Format -eq 'Png') {'Crea una imagen PNG nueva y conserva el original. No se copian los metadatos de la imagen.'} else {'Comprime este archivo, sin moverlo ni borrarlo. Elige donde guardar el ZIP.'}
    $status=[Windows.Forms.Label]::new();$status.SetBounds(24,166,492,80);$status.Text='Elige un nombre nuevo. No se sobrescriben archivos existentes.'
    $progress=[Windows.Forms.ProgressBar]::new();$progress.SetBounds(24,254,492,8)
    $create=[Windows.Forms.Button]::new();$create.SetBounds(24,282,160,32);$create.Text='Elegir destino…'
    $folder=[Windows.Forms.Button]::new();$folder.SetBounds(194,282,180,32);$folder.Text='Abrir carpeta';$folder.Enabled=$false
    $close=[Windows.Forms.Button]::new();$close.SetBounds(386,282,130,32);$close.Text='Cerrar'
    $form.Controls.AddRange(@($heading,$sourceLabel,$description,$status,$progress,$create,$folder,$close))
    $timer=[Windows.Forms.Timer]::new();$timer.Interval=100;$timer.Add_Tick({Poll-Work})
    $create.Add_Click({
        if ($script:worker) {return}
        $dialog=[Windows.Forms.SaveFileDialog]::new()
        try {
            $extension=switch ($Format) {'Zip' {'zip'} 'Png' {'png'} 'Jpeg' {'jpg'}}
            $dialog.Filter="Archivo $extension|*.$extension";$dialog.DefaultExt=$extension;$dialog.AddExtension=$true
            $dialog.InitialDirectory=[IO.Path]::GetDirectoryName($Source)
            $dialog.FileName=if ($Format -eq 'Zip') {[IO.Path]::GetFileName($Source)+'.zip'} else {[IO.Path]::GetFileNameWithoutExtension($Source)+'.converted.'+$extension}
            $dialog.OverwritePrompt=$false
            if ($dialog.ShowDialog($form) -eq 'OK') {
                if ([IO.File]::Exists($dialog.FileName) -or [IO.Directory]::Exists($dialog.FileName)) {$status.Text='Ese nombre ya existe. Elige otro destino; no se sobrescriben archivos.'}
                else {Start-Work $dialog.FileName}
            }
        } finally {$dialog.Dispose()}
    })
    $folder.Add_Click({
        if ($script:output -and [IO.File]::Exists($script:output)) {
            try {[void][Diagnostics.Process]::Start([IO.Path]::GetDirectoryName($script:output))} catch {$status.Text='No se pudo abrir la carpeta. El resultado sigue en la ruta indicada.'}
        }
    })
    $close.Add_Click({if ($script:worker) {$script:state.Cancel=$true;$status.Text='Cancelando… El original se conserva.'} else {$form.Close()}})
    $form.Add_FormClosing({param($sender,$eventArgs) if ($script:worker) {$eventArgs.Cancel=$true;$script:closePending=$true;$script:state.Cancel=$true;$status.Text='Cancelando antes de cerrar…'}})
    if ($SelfCheck) {
        $destination=Join-Path $fixture 'output.zip'
        Start-Work $destination
        $end=[DateTime]::UtcNow.AddSeconds(10)
        while ($script:worker -and [DateTime]::UtcNow -lt $end) {[Windows.Forms.Application]::DoEvents();Start-Sleep -Milliseconds 20}
        if ($script:worker -or $script:output -cne $destination -or !$folder.Enabled -or $form.Visible) {throw 'Hidden file dialog fixture failed.'}
        $cancelled=Join-Path $fixture 'cancelled.zip'
        Start-Work $cancelled
        $script:state.Cancel=$true
        $end=[DateTime]::UtcNow.AddSeconds(10)
        while ($script:worker -and [DateTime]::UtcNow -lt $end) {[Windows.Forms.Application]::DoEvents();Start-Sleep -Milliseconds 20}
        if ($script:worker -or $script:output -or [IO.File]::Exists($cancelled) -or !$create.Enabled) {throw 'Hidden cancellation fixture failed.'}
        Write-Output 'File dialog: hidden asynchronous temporary ZIP completed.'
        return
    }
    [void]$form.ShowDialog()
} catch {if ($SelfCheck) {throw};[void][Windows.Forms.MessageBox]::Show($_.Exception.Message,'DynamicBar','OK','Error')}
finally {
    if ($timer) {$timer.Stop();$timer.Dispose()}
    if ($script:worker) {$script:state.Cancel=$true;$script:worker.Stop();$script:worker.Dispose()}
    if ($script:ownsMutex) {$script:mutex.ReleaseMutex()}
    if ($script:mutex) {$script:mutex.Dispose()}
    if ($fixture -and [IO.Directory]::Exists($fixture)) {
        foreach ($file in [IO.Directory]::GetFiles($fixture)) {[IO.File]::Delete($file)}
        [IO.Directory]::Delete($fixture)
    }
    if ((Split-Path $PSScriptRoot -Leaf) -match '^file-helper-[0-9]+-[0-9]+$' -and
        [IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent)) -eq [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'DynamicBarNativePreview\file-tools'))) {
        foreach ($name in @('core.ps1','ui.ps1')) {try {[IO.File]::Delete((Join-Path $PSScriptRoot $name))}catch{}}
        try {[IO.Directory]::Delete($PSScriptRoot)}catch{}
    }
}
