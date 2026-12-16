Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Read-IdentityXml([string]$text) {
    $settings = [Xml.XmlReaderSettings]::new()
    $settings.DtdProcessing = [Xml.DtdProcessing]::Prohibit
    $settings.XmlResolver = $null
    $settings.MaxCharactersInDocument = 65536
    $reader = [Xml.XmlReader]::Create([IO.StringReader]::new($text), $settings)
    try {
        $xml = [Xml.XmlDocument]::new()
        $xml.XmlResolver = $null
        $xml.Load($reader)
        return ,$xml
    } finally { $reader.Dispose() }
}
function Get-ExecutableManifest([string]$path) {
    if (!('DynamicBarManifestResource' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class DynamicBarManifestResource {
    [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);
    [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr FindResource(IntPtr module, IntPtr name, IntPtr type);
    [DllImport("kernel32", SetLastError=true)] static extern uint SizeofResource(IntPtr module, IntPtr resource);
    [DllImport("kernel32", SetLastError=true)] static extern IntPtr LoadResource(IntPtr module, IntPtr resource);
    [DllImport("kernel32")] static extern IntPtr LockResource(IntPtr resource);
    [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr module);
    [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr BeginUpdateResource(string path, bool deleteExisting);
    [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool UpdateResource(IntPtr update, IntPtr type, IntPtr name, ushort language, byte[] bytes, uint count);
    [DllImport("kernel32", SetLastError=true)] static extern bool EndUpdateResource(IntPtr update, bool discard);
    public static void Write(string path, byte[] bytes) {
        IntPtr update=BeginUpdateResource(path,false);
        if(update==IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        bool committed=false;
        try {
            if(!UpdateResource(update,new IntPtr(24),new IntPtr(1),0,bytes,(uint)bytes.Length)) throw new Win32Exception(Marshal.GetLastWin32Error());
            committed=EndUpdateResource(update,false);
            if(!committed) throw new Win32Exception(Marshal.GetLastWin32Error());
        } finally { if(!committed) EndUpdateResource(update,true); }
    }
    public static byte[] Read(string path) {
        // DATAFILE | IMAGE_RESOURCE: inspect bytes without executing the candidate.
        IntPtr module=LoadLibraryEx(path,IntPtr.Zero,0x22);
        if(module==IntPtr.Zero) {
            int error=Marshal.GetLastWin32Error();
            if(error==193) return null;
            throw new Win32Exception(error);
        }
        try {
            IntPtr resource=FindResource(module,new IntPtr(1),new IntPtr(24));
            if(resource==IntPtr.Zero) {
                int error=Marshal.GetLastWin32Error();
                if(error==1812 || error==1813 || error==1814) return null;
                throw new Win32Exception(error);
            }
            uint size=SizeofResource(module,resource);
            if(size==0 || size>65536) throw new InvalidOperationException("Invalid executable manifest size.");
            IntPtr loaded=LoadResource(module,resource);
            IntPtr bytes=LockResource(loaded);
            if(loaded==IntPtr.Zero || bytes==IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            byte[] result=new byte[(int)size];
            Marshal.Copy(bytes,result,0,result.Length);
            return result;
        } finally {FreeLibrary(module);}
    }
}
'@
    }
    $bytes = [DynamicBarManifestResource]::Read([IO.Path]::GetFullPath($path))
    if ($null -eq $bytes) { return $null }
    $stream = [IO.MemoryStream]::new($bytes, $false)
    $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::UTF8, $true)
    try { return Read-IdentityXml $reader.ReadToEnd() } finally { $reader.Dispose() }
}
function Get-ExecutablePackageIdentity([string]$path) {
    $xml = Get-ExecutableManifest $path
    if ($null -eq $xml) { return $null }
    $nodes = $xml.SelectNodes('/*[local-name()="assembly" and namespace-uri()="urn:schemas-microsoft-com:asm.v1"]/*[local-name()="msix" and namespace-uri()="urn:schemas-microsoft-com:msix.v1"]')
    if ($nodes.Count -eq 0) { return $null }
    if ($nodes.Count -ne 1) { throw 'Identidad del ejecutable ambigua.' }
    $node = $nodes[0]
    foreach ($attribute in @('packageName','publisher','applicationId')) {
        if ([string]::IsNullOrWhiteSpace($node.GetAttribute($attribute))) { throw 'Identidad del ejecutable incompleta.' }
    }
    return [pscustomobject]@{ Name=$node.GetAttribute('packageName'); Publisher=$node.GetAttribute('publisher'); ApplicationId=$node.GetAttribute('applicationId') }
}
function Assert-CompatiblePackageIdentity([string]$source, [string]$target) {
    if (![IO.File]::Exists($target)) { return }
    $installed = Get-ExecutablePackageIdentity $target
    if ($null -eq $installed) { return }
    $candidate = Get-ExecutablePackageIdentity $source
    foreach ($field in @('Name','Publisher','ApplicationId')) {
        if ($null -eq $candidate -or $candidate.$field -cne $installed.$field) {
            throw 'La actualizacion perderia la identidad de notificaciones. La app anterior se conserva; solicita una version compatible.'
        }
    }
}
function New-AppDiagnostic([string]$source) {
    if ($null -eq (Get-ExecutablePackageIdentity $source)) { return [pscustomobject]@{Path=$source;Directory=$null} }
    $xml=Get-ExecutableManifest $source
    foreach ($node in @($xml.DocumentElement.ChildNodes | Where-Object { $_.LocalName -eq 'msix' -and $_.NamespaceURI -eq 'urn:schemas-microsoft-com:msix.v1' })) { $null=$xml.DocumentElement.RemoveChild($node) }
    $directory=Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-identity-check-'+[guid]::NewGuid().ToString('N'))
    [IO.Directory]::CreateDirectory($directory) | Out-Null
    $result=[pscustomobject]@{Path=(Join-Path $directory 'diagnostic.exe');Directory=$directory}
    try {
        [IO.File]::Copy($source,$result.Path,$false)
        # Only this disposable diagnostic copy loses identity; the update keeps its signed bytes.
        [DynamicBarManifestResource]::Write($result.Path,[Text.Encoding]::UTF8.GetBytes($xml.OuterXml))
        if ($null -ne (Get-ExecutablePackageIdentity $result.Path)) { throw 'No se pudo preparar el diagnostico sin registro.' }
        return $result
    } catch { Remove-AppDiagnostic $result; throw }
}
function Remove-AppDiagnostic($diagnostic) {
    if (!$diagnostic.Directory) { return }
    $directory=[IO.Path]::GetFullPath($diagnostic.Directory)
    $temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')+'\'
    if (!$directory.StartsWith($temp,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($directory) -notmatch '^dynamicbar-identity-check-[a-f0-9]{32}$' -or [IO.Path]::GetFullPath($diagnostic.Path) -cne (Join-Path $directory 'diagnostic.exe')) { throw 'Carpeta de diagnostico no valida.' }
    if ([IO.File]::Exists($diagnostic.Path)) { [IO.File]::Delete($diagnostic.Path) }
    [IO.Directory]::Delete($directory)
}
function Read-ExecutableVersion([string]$path) {
    $diagnostic=New-AppDiagnostic $path
    try {
        $info=[Diagnostics.ProcessStartInfo]::new($diagnostic.Path,'--version')
        $info.UseShellExecute=$false; $info.CreateNoWindow=$true; $info.RedirectStandardOutput=$true
        $process=[Diagnostics.Process]::Start($info)
        try {
            if (!$process.WaitForExit(5000)) { $process.Kill(); $process.WaitForExit(); throw 'No se pudo comprobar la version.' }
            $version=$process.StandardOutput.ReadToEnd().Trim()
            if ($process.ExitCode -ne 0 -or $version -notmatch '^\d+\.\d+\.\d+$') { throw 'Version del ejecutable no valida.' }
            return $version
        } finally { $process.Dispose() }
    } finally { Remove-AppDiagnostic $diagnostic }
}

function Set-AppShortcut([string]$programs, [string]$target, [string]$directory) {
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut((Join-Path $programs 'Nunvi.lnk'))
    $shortcut.TargetPath = $target
    $shortcut.WorkingDirectory = $directory
    $shortcut.Description = 'Nunvi - musica y tareas'
    $shortcut.Save()
    $legacy = Join-Path $programs 'DynamicBar nativo.lnk'
    if ([IO.File]::Exists($legacy)) {
        $previous = $shell.CreateShortcut($legacy)
        if ($previous.TargetPath -and [IO.Path]::GetFullPath($previous.TargetPath) -eq [IO.Path]::GetFullPath($target)) {
            [IO.File]::Delete($legacy)
        }
    }
}

function Read-Release([string]$json) {
    if ($json.Length -gt 16384) { throw 'El anuncio de la version es demasiado grande.' }
    $r = $json | ConvertFrom-Json
    foreach ($field in @('schema','app','arch','version','file','size','sha256')) {
        if (!$r.PSObject.Properties[$field]) { throw 'Anuncio de version incompleto.' }
    }
    if ($r.schema -cne 1 -or $r.app -cne 'dynamicbar-native' -or $r.arch -cne 'x64') {
        throw 'Esta version no corresponde a Nunvi para Windows x64.'
    }
    if ($r.version -isnot [string] -or $r.version -cnotmatch '^(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,3})$') {
        throw 'Numero de version no valido.'
    }
    if ($r.file -cne "DynamicBar-Native-Windows-$($r.version).exe") { throw 'Nombre de descarga no valido.' }
    if (($r.size -isnot [int] -and $r.size -isnot [long]) -or $r.size -lt 1 -or $r.size -gt 67108864) {
        throw 'Tamano de descarga no valido.'
    }
    if ($r.sha256 -isnot [string] -or $r.sha256 -cnotmatch '^[a-fA-F0-9]{64}$') { throw 'Huella de descarga no valida.' }
    if ($r.PSObject.Properties['notes'] -and ($r.notes -isnot [string] -or $r.notes.Length -gt 2000)) {
        throw 'Notas de version no validas.'
    }
    return $r
}
function Get-LyricsPreference([string]$directory) {
    $path=Join-Path $directory 'preferences.db'
    $bytes=$null; $flags=3; $appearance=0; $enabled=$true; $legacy=0; $captureFlags=0; $sizeStep=$null
    if ([IO.File]::Exists($path)) {
        if ((Get-Item -LiteralPath $path).Length -gt 12) { throw 'Ajustes no reconocidos; no se modifican.' }
        $bytes=[IO.File]::ReadAllBytes($path)
        if ($bytes.Length -lt 9) { throw 'Ajustes incompletos; no se modifican.' }
        $magic=[Text.Encoding]::ASCII.GetString($bytes,0,8)
        if ($magic -ceq 'DBPREFS1' -and $bytes.Length -eq 9) { $legacy=1 }
        elseif ($magic -ceq 'DBPREFS2' -and $bytes.Length -eq 10) { $legacy=2; $appearance=$bytes[9] }
        elseif ($magic -ceq 'DBPREFS3' -and $bytes.Length -eq 11 -and $bytes[10] -le 63) { $appearance=$bytes[9]; $enabled=($bytes[10] -band 1) -eq 1; $captureFlags=$bytes[10] -band 62 }
        elseif ($magic -ceq 'DBPREFS4' -and $bytes.Length -eq 12 -and $bytes[10] -le 63 -and $bytes[11] -le 8) { $appearance=$bytes[9]; $enabled=($bytes[10] -band 1) -eq 1; $captureFlags=$bytes[10] -band 62; $sizeStep=$bytes[11] }
        else { throw 'Ajustes no reconocidos; no se modifican.' }
        $flags=$bytes[8]
        if (($flags -band 128) -ne 0 -or (($flags -shr 4) -band 3) -eq 3 -or ($appearance -band $(if ($legacy -eq 2) {240} else {128})) -ne 0) { throw 'Opciones no reconocidas; no se modifican.' }
    }
    return [pscustomobject]@{Path=$path;Previous=$bytes;Flags=$flags;Appearance=$appearance;Enabled=$enabled;Legacy=$legacy;CaptureFlags=$captureFlags;SizeStep=$sizeStep}
}
function Write-PreferenceBytes([string]$path,[byte[]]$bytes) {
    $directory=Split-Path $path -Parent
    [IO.Directory]::CreateDirectory($directory) | Out-Null
    $temporary=Join-Path $directory ('preferences-install-'+[guid]::NewGuid().ToString('N')+'.next')
    try {
        $file=[IO.File]::Open($temporary,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
        try { $file.Write($bytes,0,$bytes.Length); $file.Flush($true) } finally { $file.Dispose() }
        if ([IO.File]::Exists($path)) {
            $backup=$temporary+'.previous'
            [IO.File]::Replace($temporary,$path,$backup)
            [IO.File]::Delete($backup)
        } else { [IO.File]::Move($temporary,$path) }
    } finally { if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) } }
}
function Set-LyricsPreference([string]$directory,[bool]$enabled) {
    $snapshot=Get-LyricsPreference $directory
    if ($snapshot.Legacy -ne 0) {
        $backups=Join-Path $directory 'preferences-backups'
        [IO.Directory]::CreateDirectory($backups) | Out-Null
        $backup=Join-Path $backups ('preferences-v'+$snapshot.Legacy+'-install-'+[guid]::NewGuid().ToString('N')+'.db')
        [IO.File]::WriteAllBytes($backup,$snapshot.Previous)
    }
    $bytes=[Text.Encoding]::ASCII.GetBytes('DBPREFS3')+[byte]$snapshot.Flags+[byte]$snapshot.Appearance+[byte]([byte]$enabled -bor $snapshot.CaptureFlags)
    if ($null -ne $snapshot.SizeStep) { $bytes[7]=[byte][char]'4'; $bytes += [byte]$snapshot.SizeStep }
    Write-PreferenceBytes $snapshot.Path $bytes
    return $snapshot
}
function Restore-LyricsPreference($snapshot) {
    if ($null -eq $snapshot.Previous) { [IO.File]::Delete($snapshot.Path) }
    else { Write-PreferenceBytes $snapshot.Path $snapshot.Previous }
}
function Test-NewerVersion([string]$candidate, [string]$current) {
    return [version]$candidate -gt [version]$current
}
function Get-UpdateFileHash([string]$path) {
    $stream=[IO.File]::OpenRead($path)
    try {
        $hasher=[Security.Cryptography.SHA256]::Create()
        try { return ([BitConverter]::ToString($hasher.ComputeHash($stream))).Replace('-','').ToLowerInvariant() }
        finally { $hasher.Dispose() }
    } finally { $stream.Dispose() }
}
function Test-Payload([string]$path, $release) {
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { return $false }
    if ((Get-Item -LiteralPath $path).Length -ne $release.size) { return $false }
    return (Get-UpdateFileHash $path) -eq $release.sha256
}
function Install-Payload([string]$source, [string]$target, $release) {
    if (!(Test-Payload $source $release)) { throw 'La descarga no coincide con su huella. La app anterior se conserva.' }
    Assert-CompatiblePackageIdentity $source $target
    $staged = $target + '.next'
    try {
        [IO.File]::Copy($source, $staged, $true)
        if (!(Test-Payload $staged $release)) { throw 'No se pudo verificar la copia.' }
        if ([IO.File]::Exists($target)) {
            [IO.File]::Replace($staged, $target, ($target + '.previous'))
        } else {
            [IO.File]::Move($staged, $target)
        }
    } finally {
        if ([IO.File]::Exists($staged)) { [IO.File]::Delete($staged) }
    }
}
function Restore-Previous([string]$target) {
    if (![IO.File]::Exists($target + '.previous')) { throw 'No hay una copia anterior.' }
    $failed = $target + '.failed'
    [IO.File]::Replace(($target + '.previous'), $target, $failed)
    [IO.File]::Delete($failed)
}
