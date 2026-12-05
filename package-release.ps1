param([switch]$SkipBuild, [string]$Notes = 'Instalacion por usuario y actualizaciones desde DynamicBar.', [string]$PreparedExecutable)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
. (Join-Path $root 'updates/core.ps1')
if (!$SkipBuild) {
    if ($PreparedExecutable) { throw 'Para empaquetar un ejecutable preparado utiliza -SkipBuild.' }
    Push-Location $root
    try { cargo build --locked --offline --release; if ($LASTEXITCODE) { throw 'La compilacion fallo.' } }
    finally { Pop-Location }
}
$cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
if ($cargo -notmatch '(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"') { throw 'Falta una version numerica.' }
$version = $matches[1]
$source = if ($PreparedExecutable) { (Resolve-Path -LiteralPath $PreparedExecutable).Path } else { Join-Path $root 'target\release\dynamicbar-native-preview.exe' }
if ((Read-ExecutableVersion $source) -cne $version) {
    throw 'El ejecutable no corresponde a la version de Cargo.toml. Compila antes de empaquetar.'
}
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
Read-Release $json | Out-Null
[IO.Directory]::CreateDirectory($output) | Out-Null
[IO.File]::Copy($source, $destination, $true)
[IO.File]::WriteAllText((Join-Path $output 'latest.json'), $json, [Text.UTF8Encoding]::new($false))
Write-Output "Paquete preparado: $output. No se ha publicado ningun archivo."
