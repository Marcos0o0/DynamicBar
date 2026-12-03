$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\..\updates\core.ps1"
$script:checks = 0
function Assert($condition, $message) {
    if (!$condition) { throw $message }
    $script:checks++
}
function Reject([scriptblock]$action) {
    $failed = $false
    try { & $action | Out-Null } catch { $failed = $true }
    Assert $failed 'Expected validation to reject input'
}
$root = Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-update-test-' + [guid]::NewGuid())
[IO.Directory]::CreateDirectory($root) | Out-Null
try {
    $source = Join-Path $root 'payload.exe'
    [IO.File]::WriteAllBytes($source, [byte[]](77,90,1,2,3))
    $release = @{
        schema = 1; app = 'dynamicbar-native'; arch = 'x64'; version = '0.2.0'
        file = 'DynamicBar-Native-Windows-0.2.0.exe'; size = 5
        sha256 = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash; notes = 'Prueba'
    }
    $parsed = Read-Release ($release | ConvertTo-Json -Compress)
    Assert ($parsed.version -eq '0.2.0') 'Valid native manifest rejected'
    Assert (Test-NewerVersion '0.10.0' '0.2.0') 'Versions must compare numerically'
    Assert (!(Test-NewerVersion '0.2.0' '0.2.0')) 'Same version offered again'
    Assert (!(Test-NewerVersion '0.1.9' '0.2.0')) 'Downgrade offered'
    foreach ($case in @(
        @{field='app'; value='electron'}, @{field='arch'; value='arm64'},
        @{field='schema'; value=2}, @{field='version'; value='0.3.0-beta'},
        @{field='version'; value='01.2.0'}, @{field='file'; value='../evil.exe'},
        @{field='file'; value='https://evil.test/payload.exe'},
        @{field='file'; value='DynamicBar-Native-Windows-0.3.0.exe'},
        @{field='size'; value=0}, @{field='size'; value=67108865},
        @{field='size'; value=5.5}, @{field='sha256'; value='bad'}
    )) {
        $invalid = $release.Clone(); $invalid[$case.field] = $case.value
        Reject { Read-Release ($invalid | ConvertTo-Json -Compress) }
    }
    Reject { Read-Release '{' }
    Reject { Read-Release ('x' * 20000) }
    Assert (Test-Payload $source $parsed) 'Valid download rejected'
    $target = Join-Path $root 'DynamicBar.exe'
    [IO.File]::WriteAllText($target, 'old-app')
    [IO.File]::WriteAllText((Join-Path $root 'shelf.db'), 'keep-data')
    $profileHashes = @{}
    foreach ($name in @('shelf.db','preferences.db','countdown.db','access.bin')) {
        $path = Join-Path $root $name
        if ($name -ne 'shelf.db') { [IO.File]::WriteAllText($path, ('synthetic-' + $name)) }
        $profileHashes[$name] = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    }
    [IO.File]::WriteAllBytes($source, [byte[]](77,90,9,2,3))
    Reject { Install-Payload $source $target $parsed }
    Assert ([IO.File]::ReadAllText($target) -eq 'old-app') 'Corrupt update replaced existing app'
    [IO.File]::WriteAllBytes($source, [byte[]](77,90,1,2,3))
    Install-Payload $source $target $parsed
    Assert (Test-Payload $target $parsed) 'Replacement failed'
    Assert ([IO.File]::ReadAllText($target + '.previous') -eq 'old-app') 'Backup missing'
    Assert ([IO.File]::ReadAllText((Join-Path $root 'shelf.db')) -eq 'keep-data') 'Data changed'
    Assert (!(Test-Path -LiteralPath ($target + '.next'))) 'Staging left behind'
    $backupHash = (Get-FileHash -LiteralPath ($target + '.previous') -Algorithm SHA256).Hash
    $lockedTarget = [IO.File]::Open($target,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
    try { Reject { Install-Payload $source $target $parsed } } finally { $lockedTarget.Dispose() }
    Assert (Test-Payload $target $parsed) 'A locked-file replacement changed the app'
    Assert ((Get-FileHash -LiteralPath ($target + '.previous') -Algorithm SHA256).Hash -eq $backupHash) 'A failed replacement changed the recovery copy'
    Assert (![IO.File]::Exists($target + '.next')) 'A failed replacement left staging behind'
    Restore-Previous $target
    Assert ([IO.File]::ReadAllText($target) -eq 'old-app') 'Rollback failed'
    Assert (![IO.File]::Exists($target + '.failed')) 'Rollback left a failed executable behind'
    Install-Payload $source $target $parsed
    [IO.File]::WriteAllBytes($source, [byte[]](77,90,6,7,8))
    $next = $release.Clone()
    $next.version='0.3.0'; $next.file='DynamicBar-Native-Windows-0.3.0.exe'
    $next.sha256=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
    $nextParsed=Read-Release ($next | ConvertTo-Json -Compress)
    Install-Payload $source $target $nextParsed
    Assert (Test-Payload $target $nextParsed) 'A second update failed'
    Assert (Test-Payload ($target + '.previous') $parsed) 'A second update did not retain the immediately previous app'
    Restore-Previous $target
    Assert (Test-Payload $target $parsed) 'Recovery after the second update failed'
    Assert (![IO.File]::Exists($target + '.failed')) 'Second recovery left a failed executable behind'
    foreach ($name in $profileHashes.Keys) {
        Assert ((Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash -eq $profileHashes[$name]) 'Updates or recovery changed profile data'
    }
    [IO.File]::WriteAllBytes($source, [byte[]](77,90,1,2,3))
    $fresh = Join-Path $root 'fresh.exe'
    Install-Payload $source $fresh $parsed
    Assert (Test-Payload $fresh $parsed) 'First installation failed'
    Write-Output "Updates: $script:checks checks passed (temporary fixtures only)."
} finally {
    # Only files created above in this unique fixture directory.
    Get-ChildItem -LiteralPath $root -File | Remove-Item -Force
    Remove-Item -LiteralPath $root
}
