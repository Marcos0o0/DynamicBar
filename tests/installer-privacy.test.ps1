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
    foreach ($spread in 0..3) {
        foreach ($otherFlags in 0..15) {
            foreach ($enabled in @($false,$true)) {
                $original=[Text.Encoding]::ASCII.GetBytes('DBPREFS3')+[byte]87+[byte]115+[byte](($spread -shl 4) -bor $otherFlags)
                [IO.File]::WriteAllBytes($initial.Path,$original)
                $snapshot=Set-LyricsPreference $root $enabled
                $written=[IO.File]::ReadAllBytes($initial.Path)
                Assert ($written[8] -eq 87 -and $written[9] -eq 115) 'Installer changed unrelated appearance or interaction options'
                Assert ($written[10] -eq (($original[10] -band 62) -bor [byte]$enabled)) 'Installer changed tint coverage, capture or notification privacy'
                Assert ((Get-LyricsPreference $root).Enabled -eq $enabled) 'Installer did not apply the selected lyrics choice'
                Restore-LyricsPreference $snapshot
                Assert ([Convert]::ToBase64String([IO.File]::ReadAllBytes($initial.Path)) -ceq [Convert]::ToBase64String($original)) 'Rollback changed preference bytes with tint coverage'
            }
        }
    }
    foreach ($step in 0..8) {
        foreach ($enabled in @($false,$true)) {
            $original=[Text.Encoding]::ASCII.GetBytes('DBPREFS4')+[byte]3+[byte]112+[byte]63+[byte]$step
            [IO.File]::WriteAllBytes($initial.Path,$original)
            $snapshot=Set-LyricsPreference $root $enabled
            $written=[IO.File]::ReadAllBytes($initial.Path)
            Assert ($written.Length -eq 12 -and $written[7] -eq 52 -and $written[11] -eq $step) 'Installer lost custom bar size'
            Assert ($written[10] -eq (62 -bor [byte]$enabled)) 'Installer changed privacy or tint flags in stepped preferences'
            Restore-LyricsPreference $snapshot
            Assert ([Convert]::ToBase64String([IO.File]::ReadAllBytes($initial.Path)) -ceq [Convert]::ToBase64String($original)) 'Rollback changed custom size preferences'
        }
    }
    foreach ($badStep in @(9,255)) {
        $original=[Text.Encoding]::ASCII.GetBytes('DBPREFS4')+[byte]3+[byte]0+[byte]1+[byte]$badStep
        [IO.File]::WriteAllBytes($initial.Path,$original)
        $failed=$false
        try {Set-LyricsPreference $root $true | Out-Null} catch {$failed=$true}
        Assert $failed 'Invalid bar size was accepted'
        Assert ([Convert]::ToBase64String([IO.File]::ReadAllBytes($initial.Path)) -ceq [Convert]::ToBase64String($original)) 'Invalid size preferences were overwritten'
    }
    foreach ($reserved in @(64,128,255)) {
        $original=[Text.Encoding]::ASCII.GetBytes('DBPREFS3')+[byte]3+[byte]0+[byte]$reserved
        [IO.File]::WriteAllBytes($initial.Path,$original)
        $failed=$false
        try {Set-LyricsPreference $root $true | Out-Null} catch {$failed=$true}
        Assert $failed 'Reserved preference bits were accepted'
        Assert ([Convert]::ToBase64String([IO.File]::ReadAllBytes($initial.Path)) -ceq [Convert]::ToBase64String($original)) 'Invalid preference bytes were overwritten'
    }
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
