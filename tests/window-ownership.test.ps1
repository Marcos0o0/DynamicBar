$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot
$window=Get-Content "$root/src/window.rs" -Raw
if ($window -match 'WS_EX_LAYERED \| WS_EX_APPWINDOW') {throw 'Bar explicitly opts into taskbar and Alt+Tab'}
if ($window -notmatch 'WS_EX_LAYERED \| WS_EX_TOOLWINDOW') {throw 'Bar must be a tool window'}
foreach ($name in @('updates','pc-tools')) {
 $ui=Get-Content "$root/$name/ui.ps1" -Raw
 if ($ui -notmatch 'OwnerHandle' -or $ui -notmatch 'Show-NunviDialog') {throw "$name does not use the shared owned dialog"}
}
$settings=Get-Content "$root/src/settings_dialog.rs" -Raw
if ($settings -notmatch 'launch_owned\(w.0 & 0xffff == INSTALL as usize, hwnd\)') {throw 'Updater must receive Settings as owner'}
Write-Output 'Window ownership wiring checks passed.'
. "$root/scripts/window.ps1"
Add-Type -ReferencedAssemblies System.Windows.Forms -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;
public sealed class HiddenOwnershipFixture : Form {
    public IntPtr ExpectedOwner;
    public bool Checked;
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override void OnShown(EventArgs e) {
        Checked = !ShowInTaskbar && GetWindow(Handle, 4) == ExpectedOwner;
        Close();
    }
}
'@
$owner=[Windows.Forms.Form]::new()
$child=[HiddenOwnershipFixture]::new()
try {
 $child.Opacity=0
 $child.ExpectedOwner=$owner.Handle
 Show-NunviDialog $child ($owner.Handle.ToInt64())
 if (!$child.Checked) {throw 'Actual WinForms dialog lost native owner or taskbar exclusion'}
 if (!$owner.Enabled) {throw 'Settings must stay usable before installing'}
 Write-Output 'Hidden WinForms ownership check passed; no settings, registry or update changes.'
} finally {$child.Dispose();$owner.Dispose()}
