Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.IO.Compression,System.IO.Compression.FileSystem,System.Drawing

function Invoke-FileAction([string]$source,[string]$destination,[ValidateSet('Zip','Png','Jpeg')][string]$format,[hashtable]$state) {
    if (![IO.Path]::IsPathRooted($source) -or ![IO.Path]::IsPathRooted($destination)) {throw 'Selecciona rutas absolutas.'}
    $source=[IO.Path]::GetFullPath($source);$destination=[IO.Path]::GetFullPath($destination)
    if ($source -ieq $destination -or [IO.File]::Exists($destination) -or [IO.Directory]::Exists($destination)) {throw 'El destino ya existe. Elige otro nombre; no se sobrescriben archivos.'}
    $extension=[IO.Path]::GetExtension($destination).ToLowerInvariant()
    if (($format -eq 'Zip' -and $extension -ne '.zip') -or ($format -eq 'Png' -and $extension -ne '.png') -or ($format -eq 'Jpeg' -and $extension -notin @('.jpg','.jpeg'))) {throw 'La extension del destino no corresponde al formato.'}
    if (![IO.File]::Exists($source)) {throw 'El archivo original no esta disponible. No se admiten carpetas.'}
    if (![IO.Directory]::Exists([IO.Path]::GetDirectoryName($destination))) {throw 'La carpeta de destino no esta disponible.'}
    if ($state.Cancel) {throw 'Operacion cancelada.'}
    $inputStream=$null;$outputStream=$null;$archive=$null;$entryStream=$null;$image=$null;$bitmap=$null;$graphics=$null;$parameters=$null;$quality=$null
    $temporary=Join-Path ([IO.Path]::GetDirectoryName($destination)) ('.dynamicbar-'+[guid]::NewGuid()+'.partial')
    $created=$false
    try {
        $inputStream=[IO.File]::Open($source,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        if ($inputStream.Length -gt 536870912) {throw 'Esta etapa admite archivos de hasta 512 MiB.'}
        $state.Total=$inputStream.Length;$state.Bytes=0L
        if ($format -ne 'Zip') {
            if ([IO.Path]::GetExtension($source).ToLowerInvariant() -notin @('.png','.jpg','.jpeg')) {throw 'La conversion admite imagenes PNG o JPG.'}
            if ($inputStream.Length -gt 104857600) {throw 'La conversion admite imagenes de hasta 100 MiB.'}
            $image=[Drawing.Image]::FromStream($inputStream,$true,$true)
            if ($image.RawFormat.Guid -ne [Drawing.Imaging.ImageFormat]::Png.Guid -and $image.RawFormat.Guid -ne [Drawing.Imaging.ImageFormat]::Jpeg.Guid) {throw 'El contenido no corresponde a una imagen PNG o JPG.'}
            if ([long]$image.Width*$image.Height -gt 40000000) {throw 'La imagen supera los 40 megapixeles admitidos.'}
            if ($image.PropertyIdList -contains 274) {
                $orientation=[BitConverter]::ToUInt16($image.GetPropertyItem(274).Value,0)
                $rotations=@{2=4;3=2;4=6;5=5;6=1;7=7;8=3}
                if ($rotations.ContainsKey([int]$orientation)) {$image.RotateFlip([Drawing.RotateFlipType]$rotations[[int]$orientation])}
            }
            $bitmap=[Drawing.Bitmap]::new($image.Width,$image.Height,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
            $graphics=[Drawing.Graphics]::FromImage($bitmap)
            $graphics.Clear($(if ($format -eq 'Jpeg') {[Drawing.Color]::White} else {[Drawing.Color]::Transparent}))
            $graphics.DrawImage($image,0,0,$image.Width,$image.Height)
            $graphics.Dispose();$graphics=$null
        }
        if ($state.Cancel) {throw 'Operacion cancelada.'}
        $outputStream=[IO.File]::Open($temporary,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
        $created=$true
        if ($format -eq 'Zip') {
            $archive=[IO.Compression.ZipArchive]::new($outputStream,[IO.Compression.ZipArchiveMode]::Create,$true,[Text.Encoding]::UTF8)
            $entry=$archive.CreateEntry([IO.Path]::GetFileName($source),[IO.Compression.CompressionLevel]::Optimal)
            $entryStream=$entry.Open()
            $buffer=New-Object byte[] 65536
            while (($count=$inputStream.Read($buffer,0,$buffer.Length)) -gt 0) {
                if ($state.Cancel) {throw 'Operacion cancelada.'}
                $entryStream.Write($buffer,0,$count);$state.Bytes+=$count
            }
            $entryStream.Dispose();$entryStream=$null;$archive.Dispose();$archive=$null
        } elseif ($format -eq 'Png') {
            $bitmap.Save($outputStream,[Drawing.Imaging.ImageFormat]::Png)
        } else {
            $encoder=[Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object {$_.MimeType -eq 'image/jpeg'} | Select-Object -First 1
            $parameters=[Drawing.Imaging.EncoderParameters]::new(1)
            $quality=[Drawing.Imaging.EncoderParameter]::new([Drawing.Imaging.Encoder]::Quality,[long]92)
            $parameters.Param[0]=$quality
            $bitmap.Save($outputStream,$encoder,$parameters)
        }
        $outputStream.Flush($true);$outputStream.Dispose();$outputStream=$null
        if ($state.Cancel) {throw 'Operacion cancelada. No se guardo el resultado.'}
        # Same-directory rename publishes a complete file and refuses a destination created meanwhile.
        [IO.File]::Move($temporary,$destination)
        $created=$false
        $state.Bytes=$state.Total
        return $destination
    } finally {
        foreach ($resource in @($entryStream,$archive,$graphics,$bitmap,$image,$quality,$parameters,$outputStream,$inputStream)) {if ($resource) {$resource.Dispose()}}
        if ($created -and [IO.File]::Exists($temporary)) {[IO.File]::Delete($temporary)}
    }
}
