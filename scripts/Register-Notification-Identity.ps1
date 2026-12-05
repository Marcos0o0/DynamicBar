param([string]$Package, [string]$InstallDirectory)
$ErrorActionPreference='Stop'
$core=Join-Path $PSScriptRoot 'core.ps1'
if (!(Test-Path -LiteralPath $core)) { $core=Join-Path $PSScriptRoot '../updates/core.ps1' }
. $core

function Test-NotificationIdentity([string]$packagePath,[string]$directory) {
    if ([Environment]::OSVersion.Version.Build -lt 19041) { throw 'La identidad requiere Windows 10 2004 o posterior.' }
    $packagePath=(Resolve-Path -LiteralPath $packagePath).Path
    $directory=(Resolve-Path -LiteralPath $directory).Path
    $exe=Join-Path $directory 'DynamicBar.exe'
    $prepared=Join-Path (Split-Path $packagePath -Parent) 'DynamicBar.exe'
    $embedded=Get-ExecutablePackageIdentity $prepared
    if ($null -eq $embedded) { throw 'Falta el EXE preparado con identidad junto al paquete.' }
    if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Instala primero la app con DynamicBar-Setup.exe --install.' }
    $signature=Get-AuthenticodeSignature -LiteralPath $packagePath
    if ($signature.Status -ne 'Valid') { throw 'El MSIX necesita una firma de confianza. No se importan certificados ni se cambia la confianza de Windows.' }
    $exeSignature=Get-AuthenticodeSignature -LiteralPath $prepared
    if ($exeSignature.Status -ne 'Valid' -or $exeSignature.SignerCertificate.Subject -cne $signature.SignerCertificate.Subject) { throw 'El EXE preparado necesita una firma valida del mismo editor que el paquete.' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip=[IO.Compression.ZipFile]::OpenRead($packagePath)
    try {
        $entry=$zip.GetEntry('AppxManifest.xml')
        if (!$entry -or $entry.Length -gt 65536) { throw 'Manifiesto de identidad ausente o demasiado grande.' }
        $reader=[IO.StreamReader]::new($entry.Open(),[Text.Encoding]::UTF8,$true)
        try { $xml=Read-IdentityXml $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $zip.Dispose() }
    $identity=$xml.Package.Identity
    $app=$xml.Package.Applications.Application
    if ($identity.Name -cne 'DynamicBar.NativePreview' -or $app.Executable -cne 'DynamicBar.exe' -or
        $xml.Package.Properties.AllowExternalContent -cne 'true' -or
        @($xml.Package.Capabilities.ChildNodes | Where-Object { $_.GetAttribute('Name') -eq 'userNotificationListener' }).Count -ne 1) { throw 'El paquete no es la identidad de notificaciones de DynamicBar.' }
    if ($identity.Publisher -cne $signature.SignerCertificate.Subject -or
        $identity.Publisher -cne $embedded.Publisher -or $identity.Name -cne $embedded.Name -or $app.Id -cne $embedded.ApplicationId) { throw 'El firmante, el paquete y el EXE no coinciden. No se modifica la instalacion.' }
    Assert-CompatiblePackageIdentity $prepared $exe
    $version=Read-ExecutableVersion $prepared
    if (Test-NewerVersion (Read-ExecutableVersion $exe) $version) { throw 'No se permite instalar una version anterior.' }
    $assets=Join-Path (Split-Path $packagePath -Parent) 'Assets'
    foreach ($name in @('Logo44.png','Logo150.png')) {
        $source=Join-Path $assets $name
        if (!(Test-Path -LiteralPath $source -PathType Leaf) -or (Get-Item -LiteralPath $source).Length -gt 1048576) { throw 'Faltan los recursos visuales del paquete.' }
        $destination=Join-Path $directory ('Assets/'+$name)
        if ((Test-Path -LiteralPath $destination) -and (Get-FileHash -LiteralPath $source).Hash -cne (Get-FileHash -LiteralPath $destination).Hash) { throw 'Ya existen recursos visuales diferentes. Se conservan; prepara una instalacion compatible.' }
    }
    return [pscustomobject]@{ Package=$packagePath; Directory=$directory; Executable=$exe; Prepared=$prepared; Version=$version; Assets=$assets; Name=$embedded.Name; Publisher=$embedded.Publisher }
}
function Register-NotificationIdentity([string]$packagePath,[string]$directory) {
    $plan=Test-NotificationIdentity $packagePath $directory
    # Refuse a locked executable instead of closing the app or replacing it.
    $probe=[IO.File]::Open($plan.Executable,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
    $probe.Dispose()
    $assetDirectory=Join-Path $plan.Directory 'Assets'
    $createdDirectory=!(Test-Path -LiteralPath $assetDirectory)
    $created=[Collections.Generic.List[string]]::new()
    $replaced=$false
    try {
        [IO.Directory]::CreateDirectory($assetDirectory) | Out-Null
        foreach ($name in @('Logo44.png','Logo150.png')) {
            $destination=Join-Path $assetDirectory $name
            if (!(Test-Path -LiteralPath $destination)) {
                [IO.File]::Copy((Join-Path $plan.Assets $name),$destination,$false)
                $created.Add($destination)
            }
        }
        $release=[pscustomobject]@{size=(Get-Item -LiteralPath $plan.Prepared).Length;sha256=(Get-FileHash -LiteralPath $plan.Prepared -Algorithm SHA256).Hash}
        Install-Payload $plan.Prepared $plan.Executable $release
        $replaced=$true
        Add-AppxPackage -Path $plan.Package -ExternalLocation $plan.Directory -ErrorAction Stop
    } catch {
        $failure=$_
        $rollbackProblem=$null
        if ($replaced) { try { Restore-Previous $plan.Executable } catch { $rollbackProblem=$_.Exception.Message } }
        foreach ($path in $created) { if ([IO.File]::Exists($path)) { [IO.File]::Delete($path) } }
        if ($createdDirectory -and [IO.Directory]::Exists($assetDirectory) -and [IO.Directory]::GetFileSystemEntries($assetDirectory).Length -eq 0) { [IO.Directory]::Delete($assetDirectory) }
        if ($rollbackProblem) { throw ('Fallo el registro y Windows bloqueo la restauracion. Se conserva DynamicBar.exe.previous para recuperacion manual. '+$rollbackProblem) }
        throw $failure
    }
    Write-Output 'Identidad registrada para este usuario. Abre DynamicBar y activa Avisos para decidir el permiso de Windows. Este script no solicita acceso a notificaciones.'
}
if ($MyInvocation.InvocationName -eq '.') { return }
if (!$Package -or !$InstallDirectory) { throw 'Indica -Package <MSIX firmado> -InstallDirectory <carpeta instalada de DynamicBar>.' }
Register-NotificationIdentity $Package $InstallDirectory
