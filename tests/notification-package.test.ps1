param([Parameter(Mandatory)][string]$Binary)
$ErrorActionPreference='Stop'
$projectRoot=Split-Path $PSScriptRoot -Parent
$checks=0
function Assert($value,[string]$message) { if (!$value) { throw $message }; $script:checks++ }
function Reject([scriptblock]$action) { $failed=$false;try{& $action | Out-Null}catch{$failed=$true};Assert $failed 'Expected identity operation to be rejected' }
[xml]$template=Get-Content -LiteralPath (Join-Path $projectRoot 'packaging/notifications.appxmanifest') -Raw
Assert ($template.Package.Properties.AllowExternalContent -eq 'true') 'Identity packaging must preserve the external EXE installation and updater'
Assert (!$template.Package.Applications.Application.HasAttribute('EntryPoint')) 'A sparse win32App must not declare EntryPoint'
. (Join-Path $projectRoot 'updates/core.ps1')
. (Join-Path $projectRoot 'scripts/Register-Notification-Identity.ps1')
$root=Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-identity-test-'+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($root) | Out-Null
$Binary=(Resolve-Path -LiteralPath $Binary).Path
$originalHash=(Get-FileHash -LiteralPath $Binary).Hash
$publisher='CN=DynamicBar Development'
function Add-AppxPackage { param($Path,$ExternalLocation,$ErrorAction) $script:registrations++; if ($script:registrationFails) { throw 'Synthetic registration rejection' }; $script:registeredLocation=$ExternalLocation }
$script:registrations=0
try {
    $bundle=Join-Path $root 'bundle with spaces'
    & (Join-Path $projectRoot 'scripts/Prepare-Notification-Package.ps1') -Publisher $publisher -Executable $Binary -Pack -OutputDirectory $bundle | Out-Null
    Assert ((Get-FileHash -LiteralPath $Binary).Hash -ceq $originalHash) 'Packaging modified the source EXE'
    $prepared=Join-Path $bundle 'DynamicBar.exe'
    $package=Join-Path $bundle 'DynamicBar-Identity-unsigned.msix'
    $embedded=Get-ExecutablePackageIdentity $prepared
    Assert ($embedded.Publisher -ceq $publisher -and $embedded.Name -ceq 'DynamicBar.NativePreview' -and $embedded.ApplicationId -ceq 'App') 'Embedded identity mismatch'
    $versionInfo=[Diagnostics.FileVersionInfo]::GetVersionInfo($prepared)
    Assert ($versionInfo.ProductName -ceq 'DynamicBar') 'Identity packaging lost product metadata'
    Assert ($versionInfo.ProductVersion -ceq (Read-ExecutableVersion $Binary)) 'Identity packaging changed product version'
    $diagnostic=New-AppDiagnostic $prepared
    try {
        Assert ($null -eq (Get-ExecutablePackageIdentity $diagnostic.Path)) 'Diagnostic copy retained package activation'
        Assert ((Read-ExecutableVersion $prepared) -ceq (Read-ExecutableVersion $Binary)) 'Prepared EXE cannot be inspected before registration'
    } finally { Remove-AppDiagnostic $diagnostic }
    Assert (!(Test-Path -LiteralPath $diagnostic.Directory)) 'Temporary diagnostic copy leaked'
    & {
        param($fixtureBinary,$expected)
        . (Join-Path $projectRoot 'updates/ui.ps1') -Source $fixtureBinary -CurrentVersion $expected
        $status=[pscustomobject]@{Text=''}
        Validate-App $fixtureBinary $expected
    } $prepared (Read-ExecutableVersion $Binary)
    Assert ($true) 'Identity-aware updater diagnostics failed'
    Assert ((Get-ExecutableManifest $prepared).assembly.application.windowsSettings.dpiAwareness.InnerText -eq 'PerMonitorV2') 'Packaging lost the DPI manifest'
    Assert ((Get-Item -LiteralPath $package).Length -gt 0) 'MakeAppx did not produce the identity package'
    $otherBundle=Join-Path $root 'other-publisher'
    & (Join-Path $projectRoot 'scripts/Prepare-Notification-Package.ps1') -Publisher 'CN=Other Publisher' -Executable $Binary -OutputDirectory $otherBundle | Out-Null
    Reject { Assert-CompatiblePackageIdentity (Join-Path $otherBundle 'DynamicBar.exe') $prepared }
    Reject { & (Join-Path $projectRoot 'scripts/Prepare-Notification-Package.ps1') -Publisher $publisher -Executable $Binary -OutputDirectory $bundle }
    Reject { Read-IdentityXml '<!DOCTYPE x [<!ENTITY a SYSTEM "file:///C:/Windows/win.ini">]><x>&a;</x>' }
    $installed=Join-Path $root 'installed'
    [IO.Directory]::CreateDirectory($installed) | Out-Null
    $target=Join-Path $installed 'DynamicBar.exe'
    Copy-Item -LiteralPath $prepared -Destination $target
    Reject { Test-NotificationIdentity $package $installed }
    Assert ($script:registrations -eq 0) 'Unsigned package reached registration'
    $release=[pscustomobject]@{size=(Get-Item -LiteralPath $Binary).Length;sha256=(Get-FileHash -LiteralPath $Binary).Hash}
    $installedHash=(Get-FileHash -LiteralPath $target).Hash
    Reject { Install-Payload $Binary $target $release }
    Assert ((Get-FileHash -LiteralPath $target).Hash -ceq $installedHash) 'A plain EXE stripped identity'
    Assert (!(Test-Path -LiteralPath ($target+'.previous'))) 'Rejected update changed the rollback slot'
    $release=[pscustomobject]@{size=(Get-Item -LiteralPath $prepared).Length;sha256=(Get-FileHash -LiteralPath $prepared).Hash}
    Install-Payload $prepared $target $release
    Assert ((Get-ExecutablePackageIdentity $target).Publisher -ceq $publisher) 'Compatible update lost identity'
    Restore-Previous $target
    Assert ((Get-ExecutablePackageIdentity $target).Publisher -ceq $publisher) 'Rollback lost identity'

    # Only the mock below can ever be reached: no certificate, trust store or registration is changed.
    $script:signer=$publisher
    function Get-AuthenticodeSignature { param($LiteralPath) [pscustomobject]@{Status='Valid';SignerCertificate=[pscustomobject]@{Subject=$script:signer}} }
    $plan=Test-NotificationIdentity $package $installed
    Assert ($plan.Publisher -ceq $publisher) 'Matching synthetic signature was rejected'
    $script:signer='CN=Someone Else'
    Reject { Register-NotificationIdentity $package $installed }
    Assert ($script:registrations -eq 0) 'Publisher mismatch reached registration'
    $script:signer=$publisher
    Copy-Item -LiteralPath $Binary -Destination $target -Force
    $installedHash=(Get-FileHash -LiteralPath $target).Hash
    $script:registrationFails=$true
    Reject { Register-NotificationIdentity $package $installed }
    Assert (!(Test-Path -LiteralPath (Join-Path $installed 'Assets'))) 'Failed registration left newly created assets'
    Assert ((Get-FileHash -LiteralPath $target).Hash -ceq $installedHash) 'Registration failure modified the app'
    $script:registrationFails=$false
    Register-NotificationIdentity $package $installed | Out-Null
    Assert ((Get-ExecutablePackageIdentity $target).Publisher -ceq $publisher) 'Initial registration did not install the identity EXE'
    Assert ($script:registeredLocation -ceq $installed) 'Registration targeted another installation'
    Assert (Test-Path -LiteralPath (Join-Path $installed 'Assets/Logo44.png')) 'Registration omitted external assets'
    $asset=Join-Path $installed 'Assets/Logo44.png'
    [IO.File]::WriteAllText($asset,'keep-existing')
    $before=$script:registrations
    Reject { Register-NotificationIdentity $package $installed }
    Assert ($script:registrations -eq $before -and [IO.File]::ReadAllText($asset) -ceq 'keep-existing') 'Registration overwrote existing assets'
    Assert ((Get-FileHash -LiteralPath $Binary).Hash -ceq $originalHash) 'Identity checks changed the source'
    Reject { & (Join-Path $projectRoot 'scripts/Prepare-Notification-Package.ps1') -Publisher $publisher -Executable $prepared -OutputDirectory (Join-Path $root 'signed-source') }
    Write-Output "Notification package: $checks checks passed; actual resource embedding and MakeAppx, mocked trust/registration only."
} finally {
    $tempRoot=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')+'\'
    $absoluteRoot=[IO.Path]::GetFullPath($root)
    if (!$absoluteRoot.StartsWith($tempRoot,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($absoluteRoot) -notmatch '^dynamicbar-identity-test-[a-f0-9]{32}$') { throw 'Unexpected fixture cleanup root' }
    if (Test-Path -LiteralPath $absoluteRoot) { Remove-Item -LiteralPath $absoluteRoot -Recurse -Force }
}
