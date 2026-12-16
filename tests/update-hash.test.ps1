$ErrorActionPreference='Stop'
. "$PSScriptRoot/../updates/core.ps1"
$root=Join-Path ([IO.Path]::GetTempPath()) ('nunvi-update-hash-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($root) | Out-Null
$checks=0
function Assert($value,$message) {if (!$value) {throw $message}; $script:checks++}
function Get-FileHash {throw 'Get-FileHash is deliberately unavailable in this fixture'}
try {
 $file=Join-Path $root 'payload [literal].exe'
 [IO.File]::WriteAllBytes($file,[Text.Encoding]::UTF8.GetBytes('abc'))
 $expected='ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'
 Assert ((Get-UpdateFileHash $file) -ceq $expected) 'Streaming SHA256 did not match the known vector'
 $release=[pscustomobject]@{size=3;sha256=$expected}
 Assert (Test-Payload $file $release) 'Valid payload requires a missing cmdlet'
 $release.sha256=$expected.ToUpperInvariant()
 Assert (Test-Payload $file $release) 'An uppercase expected hash was rejected'
 $release.sha256='0'*64
 Assert (!(Test-Payload $file $release)) 'Tampered hash was accepted'
 $release.sha256=$expected;$release.size=4
 Assert (!(Test-Payload $file $release)) 'Wrong payload length was accepted'
 Assert (!(Test-Payload (Join-Path $root 'absent.exe') $release)) 'Missing payload was accepted'
 Assert ([IO.File]::ReadAllText($file) -ceq 'abc') 'Hashing changed the payload'
 [IO.File]::Delete($file)
 Assert (![IO.File]::Exists($file)) 'Hashing left a locked stream'
 $core=Get-Content "$PSScriptRoot/../updates/core.ps1" -Raw
 $ui=Get-Content "$PSScriptRoot/../updates/ui.ps1" -Raw
 Assert ($core -notmatch 'Get-FileHash') 'Updater core still depends on Get-FileHash'
 Assert ($ui -notmatch 'Get-FileHash') 'Local installer still depends on Get-FileHash'
 Write-Output "Update hashing: $checks checks passed without Get-FileHash; known SHA256 vector and temporary payload only."
} finally {
 if ([IO.Path]::GetFullPath($root).StartsWith([IO.Path]::GetFullPath([IO.Path]::GetTempPath()),[StringComparison]::OrdinalIgnoreCase) -and [IO.Path]::GetFileName($root) -match '^nunvi-update-hash-[a-f0-9]{32}$') {if ([IO.Directory]::Exists($root)) {Remove-Item -LiteralPath $root -Recurse -Force}}
}
