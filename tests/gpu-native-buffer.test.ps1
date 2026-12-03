$ErrorActionPreference='Stop'
Add-Type -Path "$PSScriptRoot\..\scripts\GpuCounters.cs"
$script:checks=0
function Assert($value,$message) { if (!$value) { throw $message }; $script:checks++ }
function Reject([scriptblock]$action) {
    $caught=$false
    try { & $action | Out-Null } catch { $caught=$true }
    Assert $caught 'Malformed GPU buffer accepted'
}
$type=[DynamicBarGpu.CounterQuery].GetNestedType('Item',[Reflection.BindingFlags]::NonPublic)
$sizeMethod=[Runtime.InteropServices.Marshal].GetMethod('SizeOf',[type[]]@([type]))
$stride=$sizeMethod.Invoke($null,[object[]]@($type))
$valueOffset=[Runtime.InteropServices.Marshal]::OffsetOf($type,'Value').ToInt32()
Assert ($stride -eq 24 -and $valueOffset -eq 8) 'Unexpected PDH array ABI'
$name='pid_77_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D'
$encoded=[Text.Encoding]::Unicode.GetBytes($name+[char]0)
$size=$stride+$encoded.Length
$buffer=[Runtime.InteropServices.Marshal]::AllocHGlobal($size)
try {
    [Runtime.InteropServices.Marshal]::Copy((New-Object byte[] $size),0,$buffer,$size)
    $namePointer=[IntPtr]::Add($buffer,$stride)
    [Runtime.InteropServices.Marshal]::WriteIntPtr($buffer,0,$namePointer)
    [Runtime.InteropServices.Marshal]::WriteInt32($buffer,$valueOffset,0)
    [Runtime.InteropServices.Marshal]::Copy([BitConverter]::GetBytes([double]42.125),0,[IntPtr]::Add($buffer,$valueOffset+8),8)
    [Runtime.InteropServices.Marshal]::Copy($encoded,0,$namePointer,$encoded.Length)
    $parsed=[DynamicBarGpu.CounterQuery]::Parse($buffer,$size,1)
    Assert ($parsed.Count -eq 1) 'Valid PDH buffer not parsed'
    Assert ($parsed[0].Name -eq $name -and $parsed[0].Percent -eq 42.125 -and $parsed[0].Status -eq 0) 'PDH buffer lost name/decimal/status'
    Reject { [DynamicBarGpu.CounterQuery]::Parse($buffer,8,1) }
    Reject { [DynamicBarGpu.CounterQuery]::Parse($buffer,$size,[uint32]::MaxValue) }
    Reject { [DynamicBarGpu.CounterQuery]::Parse([IntPtr]::Zero,0,0) }
    Reject { [DynamicBarGpu.CounterQuery]::Parse($buffer,16777217,1) }
    foreach ($badPointer in @($buffer,[IntPtr]::Add($buffer,-2),[IntPtr]::Add($buffer,$stride+1),[IntPtr]::Add($buffer,$size))) {
        [Runtime.InteropServices.Marshal]::WriteIntPtr($buffer,0,$badPointer)
        Reject { [DynamicBarGpu.CounterQuery]::Parse($buffer,$size,1) }
    }
    [Runtime.InteropServices.Marshal]::WriteIntPtr($buffer,0,$namePointer)
    [Runtime.InteropServices.Marshal]::WriteInt16($buffer,$size-2,97)
    Reject { [DynamicBarGpu.CounterQuery]::Parse($buffer,$size,1) }
    Write-Output "PASS native GPU buffers - $script:checks checks; no PDH query opened"
} finally { [Runtime.InteropServices.Marshal]::FreeHGlobal($buffer) }
