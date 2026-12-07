$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
$source=Get-Content "$PSScriptRoot/../updates/ui.ps1" -Raw
$match=[regex]::Match($source,"(?s)Add-Type -TypeDefinition @'\r?\n(.*?)\r?\n'@")
if (!$match.Success) {throw 'Updater window bridge missing'}
Add-Type -TypeDefinition $match.Groups[1].Value
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class OwnerFixture {
 [DllImport("user32.dll",EntryPoint="SetWindowLongPtrW")] public static extern IntPtr SetOwner(IntPtr hwnd,int index,IntPtr value);
 [DllImport("user32.dll",EntryPoint="GetWindowLongPtrW")] public static extern IntPtr GetOwner(IntPtr hwnd,int index);
 [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hwnd);
}
'@
$owner=[Windows.Forms.Form]::new()
$updater=[Windows.Forms.Form]::new()
try {
 $parentHandle=$owner.Handle;$updateHandle=$updater.Handle
 [void][OwnerFixture]::SetOwner($updateHandle,-8,$parentHandle)
 if ([OwnerFixture]::GetOwner($updateHandle,-8) -ne $parentHandle) {throw 'Fixture ownership not established'}
 [NativeUpdateExit]::DetachOwner($updateHandle)
 if ([OwnerFixture]::GetOwner($updateHandle,-8) -ne [IntPtr]::Zero) {throw 'Updater retained closing Settings owner'}
 $owner.Dispose()
 if (![OwnerFixture]::IsWindow($updateHandle)) {throw 'Closing Settings destroyed the updater'}
 if ($updater.Visible) {throw 'Hidden fixture became visible'}
 Write-Output 'Updater ownership: 4 checks passed; hidden synthetic windows only.'
} finally {$updater.Dispose();$owner.Dispose()}
