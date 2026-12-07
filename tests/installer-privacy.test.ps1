$ErrorActionPreference='Stop'
. "$PSScriptRoot\..\updates\core.ps1"
$root=Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-privacy-test-'+[guid]::NewGuid().ToString('N'))
$checks=0
function Assert($value,$message) { if (!$value) { throw $message }; $script:checks++ }
try {
    $initial=Set-LyricsPreference $root $false
    Assert (!(Get-LyricsPreference $root).Enabled) 'Installer did not persist opt-out'
    Assert ((Get-Item -LiteralPath $initial.Path).Length -eq 11) 'Unexpected preference format'
    Restore-LyricsPreference $initial
    Assert (!(Test-Path -LiteralPath $initial.Path)) 'First-install rollback changed the old profile'
    [IO.File]::WriteAllBytes($initial.Path,([Text.Encoding]::ASCII.GetBytes('DBPREFS2')+[byte]67+[byte]13))
    $legacy=[IO.File]::ReadAllBytes($initial.Path)
    $snapshot=Set-LyricsPreference $root $false
    $updated=Get-LyricsPreference $root
    Assert (!$updated.Enabled -and $updated.Flags -eq 67 -and $updated.Appearance -eq 13) 'Migration changed appearance or opt-out'
    Assert (@(Get-ChildItem -LiteralPath (Join-Path $root 'preferences-backups') -File).Count -eq 1) 'Legacy preference backup missing'
    Restore-LyricsPreference $snapshot
    Assert ([Convert]::ToBase64String([IO.File]::ReadAllBytes($initial.Path)) -ceq [Convert]::ToBase64String($legacy)) 'Rollback did not preserve the original preference bytes'
    Set-LyricsPreference $root $true | Out-Null
    Assert ((Get-LyricsPreference $root).Enabled) 'Installer opt-in failed'
    [IO.File]::WriteAllBytes($initial.Path,([Text.Encoding]::ASCII.GetBytes('DBPREFS3')+[byte]3+[byte]0+[byte]7))
    Set-LyricsPreference $root $false | Out-Null
    Assert ([IO.File]::ReadAllBytes($initial.Path)[10] -eq 6) 'Installer lost capture opt-outs'
    Set-LyricsPreference $root $true | Out-Null
    Assert ([IO.File]::ReadAllBytes($initial.Path)[10] -eq 7) 'Installer lost capture opt-outs when enabling lyrics'
    [IO.File]::WriteAllBytes($initial.Path,([Text.Encoding]::ASCII.GetBytes('DBPREFS3')+[byte]3+[byte]48+[byte]7))
    Set-LyricsPreference $root $false | Out-Null
    Assert ([IO.File]::ReadAllBytes($initial.Path)[9] -eq 48) 'Installer lost corner rounding'
    [IO.File]::WriteAllBytes($initial.Path,([Text.Encoding]::ASCII.GetBytes('DBPREFS3')+[byte]3+[byte]112+[byte]7))
    Set-LyricsPreference $root $false | Out-Null
    Assert ([IO.File]::ReadAllBytes($initial.Path)[9] -eq 112) 'Installer lost auto-hide or corner rounding'
    [IO.File]::WriteAllBytes($initial.Path,([Text.Encoding]::ASCII.GetBytes('DBPREFS3')+[byte]3+[byte]112+[byte]15))
    Set-LyricsPreference $root $false | Out-Null
    Assert ([IO.File]::ReadAllBytes($initial.Path)[10] -eq 14) 'Installer lost notification privacy or capture opt-outs'
    [IO.File]::WriteAllBytes($initial.Path,[byte[]](1,2,3))
    $failed=$false
    try { Set-LyricsPreference $root $false | Out-Null } catch { $failed=$true }
    Assert $failed 'Corrupt preferences were accepted'
    Assert ([IO.File]::ReadAllBytes($initial.Path).Length -eq 3) 'Corrupt preferences were overwritten'
    Write-Output "Installer privacy: $checks checks passed, temporary profile only."
} finally {
    $absolute=[IO.Path]::GetFullPath($root)
    $temporary=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')+'\'
    if (!$absolute.StartsWith($temporary,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($absolute) -notmatch '^dynamicbar-privacy-test-[a-f0-9]{32}$') { throw 'Unexpected fixture cleanup root' }
    if (Test-Path -LiteralPath $absolute) { Remove-Item -LiteralPath $absolute -Recurse -Force }
}
