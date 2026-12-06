Add-Type -AssemblyName System.Windows.Forms
if (!('NunviDialogOwner' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;
public sealed class NunviDialogOwner : IWin32Window {
    public IntPtr Handle { get; private set; }
    public NunviDialogOwner(long handle) { Handle = new IntPtr(handle); }
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@ -ReferencedAssemblies System.Windows.Forms
}
function Show-NunviDialog([Windows.Forms.Form]$form,[long]$ownerHandle) {
    $form.ShowInTaskbar=$false
    $owner=[NunviDialogOwner]::new($ownerHandle)
    $hasOwner=$ownerHandle -ne 0 -and [NunviDialogOwner]::IsWindow($owner.Handle)
    $form.Add_Shown({$this.Activate()})
    if ($hasOwner) {
        # Modeless ownership keeps Settings usable, including closing it before installing.
        $returnOwner=$owner.Handle
        $form.Add_FormClosing({
            if ([NunviDialogOwner]::GetForegroundWindow() -eq $this.Handle -and [NunviDialogOwner]::IsWindow($returnOwner)) {
                [void][NunviDialogOwner]::SetForegroundWindow($returnOwner)
            }
        }.GetNewClosure())
        $form.Show($owner)
    }
    [Windows.Forms.Application]::Run($form)
}
