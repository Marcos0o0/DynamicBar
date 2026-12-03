param(
    [Parameter(Mandatory)][ValidatePattern('^CN=.+')][string]$Publisher,
    [string]$Executable,
    [switch]$Pack
)
$ErrorActionPreference='Stop'
$projectRoot=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if (!$Executable) { $Executable=Join-Path $projectRoot 'target\debug\dynamicbar-native-preview.exe' }
$source=(Resolve-Path -LiteralPath $Executable).Path
if ([IO.Path]::GetExtension($source) -ne '.exe') { throw 'Selecciona el ejecutable compilado de DynamicBar.' }
$cargo=Get-Content -LiteralPath (Join-Path $projectRoot 'Cargo.toml') -Raw -Encoding UTF8
if ($cargo -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') { throw 'Falta la versión del proyecto.' }
$packageVersion=$Matches[1]+'.0'
$candidateRoot=Join-Path $projectRoot ('test-output\notification-package-'+[guid]::NewGuid().ToString('N'))
$stage=Join-Path $candidateRoot 'payload'
[IO.Directory]::CreateDirectory((Join-Path $stage 'Assets')) | Out-Null
[IO.File]::Copy($source,(Join-Path $stage 'DynamicBar.exe'),$false)
$manifest=Get-Content -LiteralPath (Join-Path $projectRoot 'packaging\notifications.appxmanifest') -Raw -Encoding UTF8
$manifest=$manifest.Replace('{{PUBLISHER}}',[Security.SecurityElement]::Escape($Publisher)).Replace('{{VERSION}}',$packageVersion)
[xml]$validated=$manifest
if ($validated.Package.Capabilities.ChildNodes.Name -notcontains 'userNotificationListener') { throw 'Falta la capacidad de escucha.' }
[IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'),$manifest,[Text.UTF8Encoding]::new($false))
Add-Type -AssemblyName System.Drawing
foreach ($size in @(44,150)) {
    $bitmap=[Drawing.Bitmap]::new($size,$size)
    $graphics=[Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.Clear([Drawing.Color]::FromArgb(255,28,29,34))
        $brush=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(255,229,227,220))
        try { $graphics.FillEllipse($brush,[single]($size*.2),[single]($size*.3),[single]($size*.6),[single]($size*.4)) } finally { $brush.Dispose() }
        $bitmap.Save((Join-Path $stage "Assets\Logo$size.png"),[Drawing.Imaging.ImageFormat]::Png)
    } finally { $graphics.Dispose();$bitmap.Dispose() }
}
if ($Pack) {
    $makeAppx=Get-Command MakeAppx.exe -ErrorAction SilentlyContinue
    if (!$makeAppx) { throw "Los archivos están preparados en $candidateRoot. Para crear el MSIX se necesita MakeAppx del SDK de Windows." }
    & $makeAppx.Source pack /d $stage /p (Join-Path $candidateRoot 'DynamicBar-Notifications-unsigned.msix')
    if ($LASTEXITCODE -ne 0) { throw 'MakeAppx rechazó el manifiesto o los archivos.' }
}
Write-Output "Candidato de prueba preparado: $candidateRoot"
Write-Output 'No está firmado ni instalado. No cambia el canal EXE de actualizaciones. Falta validar firma, identidad y permiso de avisos en Windows.'
