param([switch]$SkipBuild, [string]$Notes = 'Instalacion por usuario y actualizaciones desde DynamicBar.')
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
if (!$SkipBuild) {
    Push-Location $root
    try { cargo build --locked --offline --release; if ($LASTEXITCODE) { throw 'La compilacion fallo.' } }
    finally { Pop-Location }
}
$cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
if ($cargo -notmatch '(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"') { throw 'Falta una version numerica.' }
$version = $matches[1]
$source = Join-Path $root 'target\release\dynamicbar-native-preview.exe'
$info = [Diagnostics.ProcessStartInfo]::new($source, '--version')
$info.UseShellExecute = $false; $info.CreateNoWindow = $true; $info.RedirectStandardOutput = $true
$process = [Diagnostics.Process]::Start($info)
try {
    if (!$process.WaitForExit(5000)) { $process.Kill(); throw 'No se pudo comprobar la version del ejecutable.' }
    if ($process.StandardOutput.ReadToEnd().Trim() -cne $version -or $process.ExitCode -ne 0) {
        throw 'El ejecutable no corresponde a la version de Cargo.toml. Compila antes de empaquetar.'
    }
} finally { $process.Dispose() }
$output = Join-Path $root "release\$version"
$name = "DynamicBar-Native-Windows-$version.exe"
$destination = Join-Path $output $name
if ([IO.File]::Exists($destination) -and
    (Get-FileHash -LiteralPath $destination).Hash -ne (Get-FileHash -LiteralPath $source).Hash) {
    throw 'Ya hay un paquete diferente con esta version. Aumenta la version antes de publicar.'
}
$manifest = [ordered]@{
    schema=1; app='dynamicbar-native'; arch='x64'; version=$version; file=$name
    size=(Get-Item -LiteralPath $source).Length
    sha256=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant()
    notes=$Notes
}
$json = $manifest | ConvertTo-Json
. (Join-Path $root 'updates\core.ps1')
Read-Release $json | Out-Null
[IO.Directory]::CreateDirectory($output) | Out-Null
[IO.File]::Copy($source, $destination, $true)
[IO.File]::WriteAllText((Join-Path $output 'latest.json'), $json, [Text.UTF8Encoding]::new($false))
Write-Output "Paquete preparado: $output. No se ha publicado ningun archivo."
