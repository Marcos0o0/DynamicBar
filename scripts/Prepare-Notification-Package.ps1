param(
    [Parameter(Mandatory)][ValidatePattern('^CN=.+')][string]$Publisher,
    [string]$Executable,
    [switch]$Pack,
    [string]$OutputDirectory
)
$ErrorActionPreference='Stop'
$projectRoot=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
. (Join-Path $projectRoot 'updates/core.ps1')
if (!$Executable) { $Executable=Join-Path $projectRoot 'target/release/dynamicbar-native-preview.exe' }
$source=(Resolve-Path -LiteralPath $Executable).Path
if ([IO.Path]::GetExtension($source) -ne '.exe') { throw 'Selecciona el ejecutable compilado de DynamicBar.' }
if ((Get-AuthenticodeSignature -LiteralPath $source).Status -ne 'NotSigned') { throw 'Prepara la identidad antes de firmar el EXE; no se modifica un binario ya firmado.' }
$null=[Security.Cryptography.X509Certificates.X500DistinguishedName]::new($Publisher)
if ($Publisher.Length -gt 1024 -or $Publisher -match '[\r\n\x00]') { throw 'Publisher no valido.' }
$sdk=Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
$tools=Get-ChildItem -LiteralPath $sdk -Directory | Where-Object { $_.Name -match '^10\.0\.\d+\.0$' } | Sort-Object { [version]$_.Name } -Descending
$toolDirectory=$tools | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'x64/mt.exe') } | Select-Object -First 1
if (!$toolDirectory) { throw 'Se necesita mt.exe del SDK de Windows para incorporar la identidad al EXE.' }
$mt=Join-Path $toolDirectory.FullName 'x64/mt.exe'
$makeAppx=Join-Path $toolDirectory.FullName 'x64/makeappx.exe'
if ($Pack -and !(Test-Path -LiteralPath $makeAppx)) { throw 'No se encontro MakeAppx en el SDK de Windows.' }
$fusion=Get-ExecutableManifest $source
if ($null -eq $fusion) { throw 'El EXE no contiene un manifiesto Win32.' }
$cargo=Get-Content -LiteralPath (Join-Path $projectRoot 'Cargo.toml') -Raw -Encoding UTF8
if ($cargo -notmatch '(?m)^version = "(\d+\.\d+\.\d+)"') { throw 'Falta la versión del proyecto.' }
$packageVersion=$Matches[1]+'.0'
$candidateRoot=if ($OutputDirectory) { [IO.Path]::GetFullPath($OutputDirectory) } else { Join-Path $projectRoot ('test-output/notification-package-'+[guid]::NewGuid().ToString('N')) }
if (Test-Path -LiteralPath $candidateRoot) { throw 'La carpeta de salida ya existe; no se sobrescribe una candidata.' }
$manifest=Get-Content -LiteralPath (Join-Path $projectRoot 'packaging\notifications.appxmanifest') -Raw -Encoding UTF8
$manifest=$manifest.Replace('{{PUBLISHER}}',[Security.SecurityElement]::Escape($Publisher)).Replace('{{VERSION}}',$packageVersion)
[xml]$validated=$manifest
if ($validated.Package.Capabilities.ChildNodes.Name -notcontains 'userNotificationListener') { throw 'Falta la capacidad de escucha.' }
$identity=$validated.Package.Identity
$application=$validated.Package.Applications.Application
foreach ($old in @($fusion.DocumentElement.ChildNodes | Where-Object { $_.LocalName -eq 'msix' -and $_.NamespaceURI -eq 'urn:schemas-microsoft-com:msix.v1' })) { $null=$fusion.DocumentElement.RemoveChild($old) }
$msix=$fusion.CreateElement('msix','urn:schemas-microsoft-com:msix.v1')
$msix.SetAttribute('publisher',$Publisher)
$msix.SetAttribute('packageName',$identity.Name)
$msix.SetAttribute('applicationId',$application.Id)
$null=$fusion.DocumentElement.AppendChild($msix)
$stage=Join-Path $candidateRoot 'identity'
[IO.Directory]::CreateDirectory($stage) | Out-Null
$target=Join-Path $candidateRoot 'DynamicBar.exe'
[IO.File]::Copy($source,$target,$false)
[IO.File]::Copy($source,(Join-Path $candidateRoot 'DynamicBar-Setup.exe'),$false)
$fusionPath=Join-Path $candidateRoot 'application.manifest'
$fusion.Save($fusionPath)
& $mt '-nologo' '-manifest' $fusionPath ('-outputresource:'+ $target +';#1')
if ($LASTEXITCODE -ne 0) { throw 'No se pudo incorporar la identidad al EXE copiado.' }
$embedded=Get-ExecutablePackageIdentity $target
if ($embedded.Name -cne $identity.Name -or $embedded.Publisher -cne $Publisher -or $embedded.ApplicationId -cne $application.Id) { throw 'El EXE y el paquete no tienen la misma identidad.' }
[IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'),$manifest,[Text.UTF8Encoding]::new($false))
[IO.Directory]::CreateDirectory((Join-Path $candidateRoot 'Assets')) | Out-Null
Add-Type -AssemblyName System.Drawing
foreach ($size in @(44,150)) {
    $bitmap=[Drawing.Bitmap]::new($size,$size)
    $graphics=[Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.Clear([Drawing.Color]::FromArgb(255,28,29,34))
        $brush=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(255,229,227,220))
        try { $graphics.FillEllipse($brush,[single]($size*.2),[single]($size*.3),[single]($size*.6),[single]($size*.4)) } finally { $brush.Dispose() }
        $bitmap.Save((Join-Path $candidateRoot "Assets\Logo$size.png"),[Drawing.Imaging.ImageFormat]::Png)
    } finally { $graphics.Dispose();$bitmap.Dispose() }
}
if ($Pack) {
    & $makeAppx pack /d $stage /nv /p (Join-Path $candidateRoot 'DynamicBar-Identity-unsigned.msix')
    if ($LASTEXITCODE -ne 0) { throw 'MakeAppx rechazó el manifiesto o los archivos.' }
}
Copy-Item -LiteralPath (Join-Path $projectRoot 'updates/core.ps1') -Destination (Join-Path $candidateRoot 'core.ps1')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Register-Notification-Identity.ps1') -Destination (Join-Path $candidateRoot 'Register-Notification-Identity.ps1')
Copy-Item -LiteralPath (Join-Path $projectRoot 'packaging/NOTIFICATIONS.md') -Destination (Join-Path $candidateRoot 'LEER-PRIMERO.md')
Write-Output "Candidato de prueba preparado: $candidateRoot"
Write-Output 'EXE copiado e identidad MSIX sin firma. No se instala, registra, solicita permiso ni publica. Firma despues de preparar y conserva este Publisher en futuras actualizaciones.'
