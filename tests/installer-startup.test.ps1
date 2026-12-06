$ErrorActionPreference='Stop'
. "$PSScriptRoot\..\pc-tools\core.ps1"
$script:checks=0
function Assert($ok,$message) {if (!$ok) {throw $message};$script:checks++}
function Reject([scriptblock]$work) {$failed=$false;try {& $work | Out-Null}catch{$failed=$true};Assert $failed 'Expected startup rejection'}
Assert ($null -ne (Get-Command Get-StartupChoice -ErrorAction SilentlyContinue)) 'Installer startup defaults are not implemented'
$command='"C:\Users\Test User\AppData\Local\Programs\DynamicBarNative\DynamicBar.exe"'
$own=[pscustomobject]@{Value=$command;Kind=[Microsoft.Win32.RegistryValueKind]::ExpandString}
$foreign=[pscustomobject]@{Value='"C:\Other\app.exe"';Kind=[Microsoft.Win32.RegistryValueKind]::String}
$choice=Get-StartupChoice $command $false $null $null
Assert ($choice.Enabled -and $choice.CanChange) 'Fresh install did not default to startup enabled'
$choice=Get-StartupChoice $command $true $null $null
Assert (!$choice.Enabled -and $choice.CanChange) 'Reinstall re-enabled a missing startup entry'
$choice=Get-StartupChoice $command $true $own $null
Assert ($choice.Enabled -and $choice.CanChange) 'Reinstall lost an enabled startup choice'
$choice=Get-StartupChoice $command $false $foreign $null
Assert (!$choice.Enabled -and !$choice.CanChange -and $choice.Reason) 'Foreign same-named registration was offered for replacement'
foreach ($code in @(3,7,255)) {
    $approval=[pscustomobject]@{Value=([byte[]]@($code,0,0,0,1,2,3,4,5,6,7,8));Kind=[Microsoft.Win32.RegistryValueKind]::Binary}
    foreach ($registration in @($null,$own)) {
        $choice=Get-StartupChoice $command $false $registration $approval
        Assert (!$choice.Enabled -and !$choice.CanChange -and $choice.Reason) 'Windows-disabled or unknown startup state was re-enabled'
    }
}
foreach ($code in @(2,6)) {
    $approval=[pscustomobject]@{Value=([byte[]]@($code,0,0,0,0,0,0,0,0,0,0,0));Kind=[Microsoft.Win32.RegistryValueKind]::Binary}
    Assert (Get-StartupChoice $command $true $own $approval).Enabled 'Windows-enabled startup state was lost'
}
$badApproval=[pscustomobject]@{Value=[byte[]](2);Kind=[Microsoft.Win32.RegistryValueKind]::Binary}
Assert (!(Get-StartupChoice $command $false $null $badApproval).CanChange) 'Malformed OS approval was accepted'
$script:registration=$own
$read={if ($null -eq $script:registration) {return $null};return $script:registration.Value}
$write={param($value) $script:registration=[pscustomobject]@{Value=$value;Kind=[Microsoft.Win32.RegistryValueKind]::String}}
$remove={$script:registration=$null}
Set-StartupEnabled $true $command $read {throw 'Existing enabled startup was unnecessarily rewritten'} $remove
Assert ($script:registration.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) 'Unchanged startup kind was lost'
Set-StartupEnabled $false $command $read $write $remove
Restore-StartupRegistration $own $command $read {param($snapshot) $script:registration=$snapshot} $remove
Assert ($script:registration.Value -ceq $command -and $script:registration.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) 'Rollback lost exact previous startup value or kind'
$script:registration=$foreign
Reject {Restore-StartupRegistration $own $command $read {param($snapshot) $script:registration=$snapshot} $remove}
Assert ($script:registration.Value -ceq '"C:\Other\app.exe"') 'Rollback replaced a foreign startup registration'
Write-Output "Installer startup defaults: $script:checks checks passed; in-memory registry only."
