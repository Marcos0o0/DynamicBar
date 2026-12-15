$ErrorActionPreference='Stop'
. "$PSScriptRoot\..\pc-tools\core.ps1"
. "$PSScriptRoot\..\updates\ui.ps1" -Mode Install -Source $PSCommandPath -CurrentVersion '0.5.0'
$script:checks=0
function Assert($ok,$message) {if (!$ok) {throw $message};$script:checks++}
Assert ($null -ne (Get-Command Confirm-AppInstall -ErrorAction SilentlyContinue)) 'Installer transaction cannot yet be exercised without a visible confirmation'
# External boundaries only: the payload, preferences and rollback below use real temporary files.
function Confirm-AppInstall {return $true}
function Validate-App {}
function Wait-AppExit {}
function Assert-CompatiblePackageIdentity {}
function Read-AppVersion {return '0.4.0'}
function Set-AppShortcut {if ($script:failure -eq 'shortcut') {throw 'synthetic shortcut failure'}}
function Start-Process {if ($script:failure -eq 'launch') {throw 'synthetic launch failure'}}
function Read-StartupRegistryValue([string]$subkey='Software\Microsoft\Windows\CurrentVersion\Run') {
    if ($Mode -ne 'Install') {throw 'Update read startup state'}
    if ($subkey -like '*StartupApproved*') {return $script:approval}
    return $script:registration
}
function Write-StartupRegistration($snapshot) {
    if ($Mode -ne 'Install') {throw 'Update wrote startup state'}
    $script:registration=$snapshot
    if ($script:failure -eq 'startup-write') {throw 'synthetic partial startup write failure'}
}
function Remove-StartupRegistration {
    if ($Mode -ne 'Install') {throw 'Update removed startup state'}
    $script:registration=$null
}
$root=Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-startup-test-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($root) | Out-Null
try {
    $payload=Join-Path $root 'payload.exe'
    [IO.File]::WriteAllText($payload,'synthetic-new-app')
    $fixtureRelease=[pscustomobject]@{version='0.5.0';size=(Get-Item -LiteralPath $payload).Length;sha256=(Get-FileHash -LiteralPath $payload -Algorithm SHA256).Hash}
    foreach ($case in @('Fresh','FreshBusy','FreshOptOut','ReinstallDisabled','ReinstallEnabled','Foreign','WindowsDisabled','Update','RollbackExisting','RollbackFresh','RollbackPartialWrite','RollbackShortcut','ReinstallTinted','RollbackTinted','ReinstallStepped','RollbackStepped')) {
        $fixture=Join-Path $root $case
        $installDir=Join-Path $fixture 'install'
        $target=Join-Path $installDir 'DynamicBar.exe'
        $profileLock=Join-Path $fixture 'profile\instance.lock'
        $profile=Split-Path $profileLock -Parent
        $startupCommand=New-StartupCommand $target
        [IO.Directory]::CreateDirectory($installDir) | Out-Null
        $existing=$case -in @('ReinstallDisabled','ReinstallEnabled','Update','RollbackExisting','RollbackPartialWrite','RollbackShortcut','ReinstallTinted','RollbackTinted','ReinstallStepped','RollbackStepped')
        if ($existing) {[IO.File]::WriteAllText($target,'synthetic-old-app')}
        $script:registration=$null;$script:approval=$null;$script:failure=''
        $Mode=if ($case -eq 'Update') {'Check'} else {'Install'}
        $startupChoice=[pscustomobject]@{Enabled=$true;Checked=($case -notin @('FreshOptOut','ReinstallDisabled','RollbackExisting'))}
        $startupState=[pscustomobject]@{CanChange=$true}
        if ($case -eq 'FreshBusy') {$startupChoice.Enabled=$false}
        $lyricsChoice=[pscustomobject]@{Checked=$false}
        if ($case -in @('ReinstallEnabled','RollbackExisting')) {$script:registration=[pscustomobject]@{Value=$startupCommand;Kind=[Microsoft.Win32.RegistryValueKind]::ExpandString}}
        if ($case -eq 'Foreign') {$script:registration=[pscustomobject]@{Value='foreign.exe';Kind=[Microsoft.Win32.RegistryValueKind]::String};$startupChoice.Enabled=$false;$startupState.CanChange=$false}
        if ($case -eq 'WindowsDisabled') {$script:registration=[pscustomobject]@{Value=$startupCommand;Kind=[Microsoft.Win32.RegistryValueKind]::String};$script:approval=[pscustomobject]@{Value=[byte[]](3,0,0,0,1,2,3,4,5,6,7,8);Kind=[Microsoft.Win32.RegistryValueKind]::Binary}}
        if ($case -in @('RollbackExisting','RollbackFresh','RollbackTinted','RollbackStepped')) {$script:failure='launch'}
        if ($case -eq 'RollbackPartialWrite') {$script:failure='startup-write'}
        if ($case -eq 'RollbackShortcut') {$script:failure='shortcut'}
        $priorPreference=$null
        if ($existing) {
            Set-LyricsPreference $profile $true | Out-Null
            if ($case -in @('ReinstallTinted','RollbackTinted','ReinstallStepped','RollbackStepped')) {
                $preferenceBytes=[Text.Encoding]::ASCII.GetBytes('DBPREFS3')+[byte]87+[byte]115+[byte]63
                if ($case -like '*Stepped') { $preferenceBytes[7]=[byte][char]'4'; $preferenceBytes += [byte]8 }
                [IO.File]::WriteAllBytes((Join-Path $profile 'preferences.db'),$preferenceBytes)
            }
            $priorPreference=[Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $profile 'preferences.db')))
        }
        [IO.Directory]::CreateDirectory($profile) | Out-Null
        $preserved=@{}
        foreach ($name in @('shelf.db','reminders.db','countdown.db','positions.db','weather.db')) {
            $bytes=[Text.Encoding]::UTF8.GetBytes(('synthetic existing data: '+$name+[Environment]::NewLine+'keep exact bytes'))
            [IO.File]::WriteAllBytes((Join-Path $profile $name),$bytes)
            $preserved[$name]=[Convert]::ToBase64String($bytes)
        }
        $beforeRegistration=$script:registration
        $status=[pscustomobject]@{Text=''};$action=[pscustomobject]@{Enabled=$true}
        $failed=$false
        try {Install-App $payload $fixtureRelease} catch {$failed=$true;Write-Output ("Observed {0}: {1}" -f $case,$_.Exception.Message)}
        if ($case -like 'Rollback*') {
            Assert $failed "$case did not fail"
            Assert (($existing -and [IO.File]::ReadAllText($target) -ceq 'synthetic-old-app') -or (!$existing -and ![IO.File]::Exists($target))) "$case failed to restore the old binary state"
            if ($null -eq $beforeRegistration) {Assert ($null -eq $script:registration) "$case left startup enabled"}
            else {Assert ($script:registration.Value -ceq $beforeRegistration.Value -and $script:registration.Kind -eq $beforeRegistration.Kind) "$case changed the prior exact startup state"}
            $preferences=Join-Path $profile 'preferences.db'
            if ($existing) {Assert ([Convert]::ToBase64String([IO.File]::ReadAllBytes($preferences)) -ceq $priorPreference) "$case lost the previous privacy bytes"}
            else {Assert (![IO.File]::Exists($preferences)) "$case left first-install privacy settings"}
        } else {
            Assert (!$failed) "$case install failed"
            Assert ([IO.File]::ReadAllText($target) -ceq 'synthetic-new-app') "$case failed to install payload"
            if ($case -in @('Fresh','FreshBusy','ReinstallEnabled','WindowsDisabled','ReinstallTinted','ReinstallStepped')) {Assert ($null -ne $script:registration -and $script:registration.Value -ceq ('"'+$target+'"')) "$case lost exact startup target"}
            elseif ($case -eq 'Foreign') {Assert ($script:registration.Value -ceq 'foreign.exe') 'Foreign entry was overwritten'}
            else {Assert ($null -eq $script:registration) "$case enabled startup unexpectedly"}
            if ($case -eq 'ReinstallEnabled') {Assert ($script:registration.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) 'Reinstall rewrote an unchanged registry kind'}
            if ($case -eq 'WindowsDisabled') {Assert ($script:approval.Value[0] -eq 3 -and $script:approval.Value[11] -eq 8) 'OS startup approval was modified'}
            if ($case -eq 'Update') {Assert ([Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $profile 'preferences.db'))) -ceq $priorPreference) 'Update changed privacy preferences'}
        }
        if ($case -in @('ReinstallTinted','ReinstallStepped')) {
            $written=[IO.File]::ReadAllBytes((Join-Path $profile 'preferences.db'))
            if ($case -eq 'ReinstallStepped') { Assert ($written.Length -eq 12 -and $written[11] -eq 8) 'Reinstall lost custom bar size' }
            Assert ($written[8] -eq 87 -and $written[9] -eq 115 -and $written[10] -eq 62) 'Reinstall changed tint, privacy or interaction choices'
        }
        foreach ($name in $preserved.Keys) {
            Assert ([Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $profile $name))) -ceq $preserved[$name]) "$case modified preserved profile data: $name"
        }
        Write-Output "PASS $case"
    }
    Write-Output "Installer startup transaction: $script:checks checks passed; temporary files and in-memory registry only."
} finally {
    $absolute=[IO.Path]::GetFullPath($root)
    $temporary=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')+'\'
    if (!$absolute.StartsWith($temporary,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($absolute) -notmatch '^dynamicbar-startup-test-[a-f0-9]{32}$') {throw 'Unexpected startup fixture cleanup root'}
    if (Test-Path -LiteralPath $absolute) {Remove-Item -LiteralPath $absolute -Recurse -Force}
}
