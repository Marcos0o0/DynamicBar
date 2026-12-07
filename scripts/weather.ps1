param([Parameter(Mandatory)][string]$Profile,[long]$OwnerHandle=0,[long]$RootHandle=0,[string]$PreviewPath='')
$ErrorActionPreference='Stop'
function Format-WeatherConfig([bool]$enabled,$city) {
    if ($null -eq $city -or $null -eq $city.Latitude -or $null -eq $city.Longitude) {throw 'Ubicacion incompleta.'}
    $label=([string]$city.Label).Trim()
    $lat=[double]$city.Latitude;$lon=[double]$city.Longitude
    if (!$label -or $label.Length -gt 100 -or $label -match '[\x00-\x1f\x7f]' -or
        [double]::IsNaN($lat) -or [double]::IsNaN($lon) -or [double]::IsInfinity($lat) -or [double]::IsInfinity($lon) -or
        $lat -lt -90 -or $lat -gt 90 -or $lon -lt -180 -or $lon -gt 180) {throw 'Ubicacion no valida.'}
    $culture=[Globalization.CultureInfo]::InvariantCulture
    return "NUNVIWEATHER1`n$([int]$enabled)`n$label`n$($lat.ToString('F2',$culture))`n$($lon.ToString('F2',$culture))`n"
}
if ($MyInvocation.InvocationName -eq '.') {return}
Add-Type -AssemblyName System.Windows.Forms,System.Drawing,System.Net.Http
[Windows.Forms.Application]::EnableVisualStyles()
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class WeatherBridge {
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd,uint message,IntPtr w,IntPtr l);
}
'@
$handler=[Net.Http.HttpClientHandler]::new();$handler.AllowAutoRedirect=$false
$http=[Net.Http.HttpClient]::new($handler);$http.Timeout=[TimeSpan]::FromSeconds(12)
$http.MaxResponseContentBufferSize=65536
$http.DefaultRequestHeaders.UserAgent.ParseAdd('Nunvi-Weather/1')
$script:busy=$false
function Get-WeatherJson([string]$url) {
    $task=$http.GetStringAsync($url)
    while (!$task.IsCompleted) {
        [Windows.Forms.Application]::DoEvents()
        if ($form.IsDisposed) {throw 'Cancelado'}
        Start-Sleep -Milliseconds 25
    }
    return ($task.GetAwaiter().GetResult() | ConvertFrom-Json)
}
function Set-Cities($cities) {
    $list.Items.Clear()
    foreach ($city in $cities) {
        [void](Format-WeatherConfig $true $city)
        [void]$list.Items.Add($city)
    }
    if ($list.Items.Count) {$list.SelectedIndex=0}
    $save.Enabled=$list.Items.Count -gt 0
}
function Find-WeatherCity([bool]$detect) {
    if ($script:busy) {return}
    $script:busy=$true;$save.Enabled=$false;$search.Enabled=$false;$detectButton.Enabled=$false;$cityBox.Enabled=$false
    try {
        $status.Text=if ($detect) {'Buscando una zona aproximada...'} else {'Buscando ciudades...'}
        if ($detect) {
            $item=Get-WeatherJson 'https://ipwho.is/?fields=success,city,region,country,latitude,longitude'
            if (!$item.success -or !$item.city) {throw 'No pudimos detectar la zona. Escribe tu ciudad para buscarla.'}
            Set-Cities @([pscustomobject]@{Label=([string]$item.city+' · '+[string]$item.region+' · '+[string]$item.country).Substring(0,[Math]::Min(100,([string]$item.city+' · '+[string]$item.region+' · '+[string]$item.country).Length));Latitude=$item.latitude;Longitude=$item.longitude})
            $cityBox.Text=[string]$item.city
            $status.Text='¿Es tu zona? Confirma o busca otra ciudad. La IP puede señalar otra localidad.'
        } else {
            $query=$cityBox.Text.Trim()
            if ($query.Length -lt 2 -or $query.Length -gt 100) {throw 'Escribe al menos dos letras de tu ciudad.'}
            $data=Get-WeatherJson ('https://geocoding-api.open-meteo.com/v1/search?count=5&language=es&name='+[Uri]::EscapeDataString($query))
            $cities=@(foreach ($item in $data.results) {
                $label=(@($item.name,$item.admin1,$item.country) | Where-Object {$_}) -join ' · '
                [pscustomobject]@{Label=$label.Substring(0,[Math]::Min(100,$label.Length));Latitude=$item.latitude;Longitude=$item.longitude}
            })
            Set-Cities $cities
            $status.Text=if ($cities.Count) {'Elige tu ciudad y confirma. Solo lo pediremos esta vez.'} else {'No encontramos esa ciudad. Prueba con otra localidad cercana.'}
        }
    } catch {if (!$form.IsDisposed) {$status.Text='No se pudo consultar la zona. Puedes escribir tu ciudad y reintentar.'}}
    finally {if (!$form.IsDisposed) {$script:busy=$false;$search.Enabled=$true;$detectButton.Enabled=$true;$cityBox.Enabled=$true;$save.Enabled=$list.SelectedIndex -ge 0}}
}
function Save-WeatherChoice([bool]$enabled) {
    if ($script:busy) {return}
    $city=if ($list.SelectedIndex -ge 0) {$list.SelectedItem} else {[pscustomobject]@{Label='Sin configurar';Latitude=0;Longitude=0}}
    $next=$null
    try {
        $text=Format-WeatherConfig $enabled $city
        [IO.Directory]::CreateDirectory($Profile)|Out-Null
        $path=Join-Path $Profile 'weather.db'
        $next=Join-Path $Profile ('weather-'+[guid]::NewGuid().ToString('N')+'.next')
        [IO.File]::WriteAllText($next,$text,[Text.UTF8Encoding]::new($false))
        if ([IO.File]::Exists($path)) {[IO.File]::Replace($next,$path,$null)} else {[IO.File]::Move($next,$path)}
        if ($RootHandle) {[void][WeatherBridge]::PostMessage([IntPtr]::new($RootHandle),0x805b,[IntPtr]::Zero,[IntPtr]::Zero)}
        $form.Close()
    } catch {$status.Text='No se pudo guardar. Tus ajustes anteriores se conservan.'}
    finally {if ($next -and [IO.File]::Exists($next)) {[IO.File]::Delete($next)}}
}
try {
    $form=[Windows.Forms.Form]::new();$form.Text='Nunvi · Clima';$form.ClientSize=[Drawing.Size]::new(480,382)
    $form.FormBorderStyle='FixedDialog';$form.MaximizeBox=$false;$form.Font=[Drawing.Font]::new('Segoe UI',10)
    $form.BackColor=[Drawing.Color]::FromArgb(29,30,36);$form.ForeColor=[Drawing.Color]::FromArgb(239,238,234)
    $title=[Windows.Forms.Label]::new();$title.Text='Clima junto al reloj';$title.Font=[Drawing.Font]::new('Segoe UI',15,[Drawing.FontStyle]::Bold);$title.SetBounds(24,18,432,30)
    $cityBox=[Windows.Forms.TextBox]::new();$cityBox.MaxLength=100;$cityBox.SetBounds(24,62,314,28)
    $search=[Windows.Forms.Button]::new();$search.Text='Buscar';$search.SetBounds(348,60,108,32)
    $list=[Windows.Forms.ListBox]::new();$list.DisplayMember='Label';$list.SetBounds(24,106,432,92);$list.BorderStyle='None';$list.ItemHeight=24
    $status=[Windows.Forms.Label]::new();$status.SetBounds(24,208,432,46);$status.Text='Puedes detectar la zona o buscar tu ciudad.'
    $provider=[Windows.Forms.LinkLabel]::new();$provider.Text='Datos de Open-Meteo · CC BY 4.0';$provider.SetBounds(24,263,432,22)
    $provider.LinkColor=[Drawing.Color]::FromArgb(162,200,229)
    $provider.Add_LinkClicked({Start-Process 'https://open-meteo.com/'})
    $note=[Windows.Forms.Label]::new();$note.Text='Detectar consulta tu IP en ipwho.is. Open-Meteo recibe la zona elegida. No usamos GPS.';$note.SetBounds(24,286,432,34)
    $detectButton=[Windows.Forms.Button]::new();$detectButton.Text='Detectar zona';$detectButton.SetBounds(24,330,126,32)
    $disable=[Windows.Forms.Button]::new();$disable.Text='Desactivar';$disable.SetBounds(160,330,116,32)
    $save=[Windows.Forms.Button]::new();$save.Text='Confirmar';$save.Enabled=$false;$save.SetBounds(286,330,170,32)
    foreach ($button in @($search,$detectButton,$disable,$save)) {$button.FlatStyle='Flat';$button.FlatAppearance.BorderSize=0;$button.BackColor=[Drawing.Color]::FromArgb(44,45,54);$button.ForeColor=$form.ForeColor}
    $save.BackColor=$form.ForeColor;$save.ForeColor=$form.BackColor
    foreach ($input in @($cityBox,$list)) {$input.BackColor=[Drawing.Color]::FromArgb(39,40,48);$input.ForeColor=$form.ForeColor}
    $inputFrame=[Windows.Forms.Panel]::new();$inputFrame.SetBounds(24,62,314,30);$inputFrame.BackColor=$cityBox.BackColor
    $cityBox.BorderStyle='None';$cityBox.SetBounds(8,6,298,20);$inputFrame.Controls.Add($cityBox)
    foreach ($control in @($inputFrame,$search,$detectButton,$disable,$save)) {
        $pathShape=[Drawing.Drawing2D.GraphicsPath]::new();$d=14
        $pathShape.AddArc(0,0,$d,$d,180,90);$pathShape.AddArc(($control.Width-$d),0,$d,$d,270,90)
        $pathShape.AddArc(($control.Width-$d),($control.Height-$d),$d,$d,0,90);$pathShape.AddArc(0,($control.Height-$d),$d,$d,90,90)
        $pathShape.CloseFigure();$control.Region=[Drawing.Region]::new($pathShape);$pathShape.Dispose()
    }
    $list.DrawMode='OwnerDrawFixed';$list.ItemHeight=28
    $list.Add_DrawItem({param($sender,$eventArgs)
        if ($eventArgs.Index -lt 0) {return}
        $selected=($eventArgs.State -band [Windows.Forms.DrawItemState]::Selected) -ne 0
        $fill=[Drawing.SolidBrush]::new($(if ($selected) {[Drawing.Color]::FromArgb(58,61,73)} else {$sender.BackColor}))
        $ink=[Drawing.SolidBrush]::new($sender.ForeColor)
        $format=[Drawing.StringFormat]::new();$format.LineAlignment='Center';$format.Trimming='EllipsisCharacter';$format.FormatFlags='NoWrap'
        try {
            $eventArgs.Graphics.FillRectangle($fill,$eventArgs.Bounds)
            $rect=[Drawing.RectangleF]::new($eventArgs.Bounds.X+8,$eventArgs.Bounds.Y,$eventArgs.Bounds.Width-16,$eventArgs.Bounds.Height)
            $eventArgs.Graphics.DrawString([string]$sender.Items[$eventArgs.Index].Label,$eventArgs.Font,$ink,$rect,$format)
        } finally {$fill.Dispose();$ink.Dispose();$format.Dispose()}
    })
    $form.Controls.AddRange(@($title,$inputFrame,$search,$list,$status,$provider,$note,$detectButton,$disable,$save))
    $search.Add_Click({Find-WeatherCity $false});$detectButton.Add_Click({Find-WeatherCity $true})
    $cityBox.Add_KeyDown({if ($_.KeyCode -eq 'Enter') {$_.SuppressKeyPress=$true;Find-WeatherCity $false}})
    $save.Add_Click({Save-WeatherChoice $true});$disable.Add_Click({Save-WeatherChoice $false})
    $script:existing=$false
    $path=Join-Path $Profile 'weather.db'
    if ([IO.File]::Exists($path) -and (Get-Item -LiteralPath $path).Length -le 1024) {
        try {
            $lines=[IO.File]::ReadAllLines($path,[Text.Encoding]::UTF8)
            if ($lines.Length -eq 5 -and $lines[0] -eq 'NUNVIWEATHER1' -and $lines[2] -ne 'Sin configurar') {
                $culture=[Globalization.CultureInfo]::InvariantCulture
                Set-Cities @([pscustomobject]@{Label=$lines[2];Latitude=[double]::Parse($lines[3],$culture);Longitude=[double]::Parse($lines[4],$culture)})
                $cityBox.Text=($lines[2] -split ' · ')[0];$script:existing=$true
                $status.Text='Zona guardada. Puedes cambiarla o desactivar el clima.'
            }
        } catch {$status.Text='La zona guardada no se reconoce. Elige una nueva.'}
    }
    $form.Add_Shown({if (!$script:existing) {Find-WeatherCity $true}})
    if ($PreviewPath) {
        $cityBox.Text='Temuco'
        Set-Cities @([pscustomobject]@{Label='Temuco · La Araucania · Chile';Latitude=-38.74;Longitude=-72.59})
        $status.Text='¿Es tu zona? Confirma o busca otra ciudad. La IP puede señalar otra localidad.'
        $bitmap=[Drawing.Bitmap]::new($form.ClientSize.Width,$form.ClientSize.Height)
        $graphics=[Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.Clear($form.BackColor)
            foreach ($control in $form.Controls) {
                $slice=[Drawing.Bitmap]::new($control.Width,$control.Height)
                try {$control.DrawToBitmap($slice,[Drawing.Rectangle]::new(0,0,$control.Width,$control.Height));$graphics.DrawImageUnscaled($slice,$control.Left,$control.Top)} finally {$slice.Dispose()}
            }
            $bitmap.Save($PreviewPath,[Drawing.Imaging.ImageFormat]::Png)
        } finally {$graphics.Dispose();$bitmap.Dispose()}
        return
    }
    . "$PSScriptRoot/window.ps1"
    Show-NunviDialog $form $OwnerHandle
} finally {
    $http.Dispose();$handler.Dispose()
    if ($null -ne $form) {$form.Dispose()}
    $parent=[IO.Path]::GetFullPath((Split-Path $PSScriptRoot -Parent)).TrimEnd('\')
    $temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
    if ($parent -eq $temp -and (Split-Path $PSScriptRoot -Leaf) -match '^nunvi-weather-[0-9]+-[0-9]+$') {
        foreach ($name in @('weather.ps1','window.ps1')) {try {[IO.File]::Delete((Join-Path $PSScriptRoot $name))} catch {}}
        try {[IO.Directory]::Delete($PSScriptRoot)} catch {}
    }
}
