Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Read-Release([string]$json) {
    if ($json.Length -gt 16384) { throw 'El anuncio de la version es demasiado grande.' }
    $r = $json | ConvertFrom-Json
    foreach ($field in @('schema','app','arch','version','file','size','sha256')) {
        if (!$r.PSObject.Properties[$field]) { throw 'Anuncio de version incompleto.' }
    }
    if ($r.schema -cne 1 -or $r.app -cne 'dynamicbar-native' -or $r.arch -cne 'x64') {
        throw 'Esta version no corresponde a DynamicBar nativo para Windows x64.'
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
function Test-NewerVersion([string]$candidate, [string]$current) {
    return [version]$candidate -gt [version]$current
}
function Test-Payload([string]$path, $release) {
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { return $false }
    if ((Get-Item -LiteralPath $path).Length -ne $release.size) { return $false }
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -eq $release.sha256
}
function Install-Payload([string]$source, [string]$target, $release) {
    if (!(Test-Payload $source $release)) { throw 'La descarga no coincide con su huella. La app anterior se conserva.' }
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
