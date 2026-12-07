param([Parameter(Mandatory)][string]$Binary,[string]$ExpectedVersion='0.4.13')
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-package-test-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($root) | Out-Null
$absoluteRoot=[IO.Path]::GetFullPath($root)
$checks=0
function Assert($value,$message) { if (!$value) { throw $message }; $script:checks++ }
function Reject([scriptblock]$action) { $caught=$false;try{ & $action | Out-Null }catch{$caught=$true};Assert $caught 'Unsafe package operation was accepted' }
try {
    [IO.Directory]::CreateDirectory((Join-Path $root 'target\release')) | Out-Null
    [IO.Directory]::CreateDirectory((Join-Path $root 'updates')) | Out-Null
    Copy-Item -LiteralPath "$PSScriptRoot\..\package-release.ps1" -Destination (Join-Path $root 'package-release.ps1')
    Copy-Item -LiteralPath "$PSScriptRoot\..\updates\core.ps1" -Destination (Join-Path $root 'updates\core.ps1')
    $source=Join-Path $root 'target\release\dynamicbar-native-preview.exe'
    Copy-Item -LiteralPath $Binary -Destination $source
    [IO.File]::WriteAllText((Join-Path $root 'Cargo.toml'),('[package]'+[Environment]::NewLine+'version = "'+$ExpectedVersion+'"'))
    $pack=Join-Path $root 'package-release.ps1'
    & $pack -SkipBuild -Notes 'Synthetic private beta notes' | Out-Null
    $releaseDir=Join-Path $root ('release\'+$ExpectedVersion)
    $manifest=Join-Path $releaseDir 'latest.json'
    $payload=Join-Path $releaseDir ('DynamicBar-Native-Windows-'+$ExpectedVersion+'.exe')
    $release=[IO.File]::ReadAllText($manifest) | ConvertFrom-Json
    Assert ($release.version -eq $ExpectedVersion -and $release.notes -eq 'Synthetic private beta notes') 'Release metadata changed'
    Assert ((Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash.ToLowerInvariant() -eq $release.sha256) 'Packaged payload hash mismatch'
    $hash=(Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash
    $before=[IO.File]::ReadAllText($manifest)
    & $pack -SkipBuild -Notes 'Synthetic private beta notes' | Out-Null
    Assert ([IO.File]::ReadAllText($manifest) -eq $before) 'Identical package was changed'
    & $pack -SkipBuild -PreparedExecutable $source -Notes 'Synthetic private beta notes' | Out-Null
    Assert ([IO.File]::ReadAllText($manifest) -eq $before) 'Prepared executable changed release metadata'
    Reject { & $pack -PreparedExecutable $source }
    Reject { & $pack -SkipBuild -PreparedExecutable (Join-Path $root 'missing.exe') }
    Reject { & $pack -SkipBuild -Notes ('x'*2001) }
    Assert ([IO.File]::ReadAllText($manifest) -eq $before) 'Invalid notes changed the existing manifest'
    Assert ((Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash -eq $hash) 'Invalid notes changed the payload'
    $append=[IO.File]::Open($source,[IO.FileMode]::Append,[IO.FileAccess]::Write)
    try { $append.WriteByte(1) } finally { $append.Dispose() }
    Reject { & $pack -SkipBuild }
    Assert ((Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash -eq $hash) 'A different binary overwrote the same version'
    Assert ([IO.File]::ReadAllText($manifest) -eq $before) 'Rejected payload changed the manifest'
    [IO.File]::WriteAllText((Join-Path $root 'Cargo.toml'),'version = "9.9.9"')
    Reject { & $pack -SkipBuild }
    Assert (![IO.Directory]::Exists((Join-Path $root 'release\9.9.9'))) 'Version mismatch created a package'
    Write-Output "Package release: $script:checks checks passed; temporary fixture and version-only child processes."
} finally {
    $tempRoot=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')+'\'
    if (!$absoluteRoot.StartsWith($tempRoot,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($absoluteRoot) -notmatch '^dynamicbar-package-test-[a-f0-9]{32}$') { throw 'Unexpected fixture cleanup root' }
    if ([IO.Directory]::Exists($absoluteRoot)) { Remove-Item -LiteralPath $absoluteRoot -Recurse -Force }
}
