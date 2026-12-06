$ErrorActionPreference='Stop'
. "$PSScriptRoot\..\updates\core.ps1"
$root=Join-Path ([IO.Path]::GetTempPath()) ('nunvi-shortcut-test-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($root) | Out-Null
$checks=0
function Assert($value,$message) { if (!$value) { throw $message }; $script:checks++ }
try {
    $shell=New-Object -ComObject WScript.Shell
    $target=Join-Path $root 'DynamicBar.exe'
    $old=Join-Path $root 'DynamicBar nativo.lnk'
    $link=$shell.CreateShortcut($old);$link.TargetPath=$target;$link.Save()
    Set-AppShortcut $root $target $root
    $current=Join-Path $root 'Nunvi.lnk'
    Assert ([IO.File]::Exists($current)) 'Nunvi shortcut missing'
    Assert (![IO.File]::Exists($old)) 'Matching legacy shortcut was not migrated'
    Assert ($shell.CreateShortcut($current).TargetPath -eq $target) 'Migration changed the installed executable path'
    $other=Join-Path $root 'unrelated.exe'
    $link=$shell.CreateShortcut($old);$link.TargetPath=$other;$link.Save()
    Set-AppShortcut $root $target $root
    Assert ([IO.File]::Exists($old)) 'An unrelated shortcut was removed'
    Assert ($shell.CreateShortcut($old).TargetPath -eq $other) 'An unrelated shortcut was modified'
    Write-Output "Branding: $checks checks passed; temporary shortcuts only."
} finally {
    $absolute=[IO.Path]::GetFullPath($root)
    $temp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')+'\'
    if (!$absolute.StartsWith($temp,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($absolute) -notmatch '^nunvi-shortcut-test-[a-f0-9]{32}$') { throw 'Unexpected shortcut fixture directory' }
    Remove-Item -LiteralPath $absolute -Recurse -Force
}
