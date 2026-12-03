param([ValidateSet('Available','Zero','Unavailable','ReadError','Empty','Unrelated','Invalid','Disabled','PidReuse')][string]$Scenario='Available')
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @'
using System;
namespace DynamicBarGpu {
    public class Sample { public string Name; public double Percent; public uint Status; }
    public class CounterQuery : IDisposable {
        public static string Scenario;
        public static int Opened, Reads, Alive;
        bool disposed;
        public CounterQuery() {
            Opened++;
            if (Scenario=="Unavailable") throw new InvalidOperationException(@"private-path-sentinel C:\Users\sample\provider");
            Alive++;
        }
        static Sample Item(int process, int engine, double value) {
            return new Sample { Name="pid_"+process+"_luid_0x00000000_0x00000001_phys_0_eng_"+engine+"_engtype_3D", Percent=value, Status=0 };
        }
        public Sample[] Read() {
            Reads++;
            if (Scenario=="ReadError" && Reads>=2) throw new InvalidOperationException(@"private-path-sentinel C:\Users\sample\counter");
            if (Scenario=="Empty") return new Sample[0];
            if (Scenario=="Unrelated") return new[] { Item(999,0,100) };
            if (Scenario=="Invalid") return new[] { Item(77,0,double.NaN) };
            if (Scenario=="Zero") return new[] { Item(77,0,0) };
            return new[] { Item(77,0,10.25), Item(20,0,20.5), Item(77,1,25), Item(999,0,100) };
        }
        public void Dispose() { if (!disposed) { disposed=true; Alive--; } }
    }
}
'@
[DynamicBarGpu.CounterQuery]::Scenario=$Scenario
$global:gpuFixtureMode=$Scenario
$global:gpuFixtureRound=0
$global:gpuFixtureEpoch=[datetime]'2026-12-01T00:00:00Z'
function Get-CimInstance([string]$ClassName,[string]$Filter) {
    $root=[pscustomobject]@{ProcessId=77;ParentProcessId=0;CreationDate=$global:gpuFixtureEpoch;Name='fixture-dynamicbar.exe'}
    if ($ClassName -eq 'Win32_Process') {
        if ($Filter) { return $root }
        $global:gpuFixtureRound++
        $root
        if ($global:gpuFixtureRound -ge 2) {
            $birth=if ($global:gpuFixtureMode -eq 'PidReuse' -and $global:gpuFixtureRound -ge 3) { $global:gpuFixtureEpoch.AddSeconds(2) } else { $global:gpuFixtureEpoch.AddSeconds(1) }
            [pscustomobject]@{ProcessId=20;ParentProcessId=77;CreationDate=$birth;Name='fixture-child.exe'}
        }
        return
    }
    if ($ClassName -eq 'Win32_PerfRawData_PerfProc_Process') {
        foreach ($id in @(77,20)) {
            if ($id -eq 20 -and $global:gpuFixtureRound -lt 2) { continue }
            [pscustomobject]@{IDProcess=$id;PercentProcessorTime=([long]$global:gpuFixtureRound*1000000);WorkingSetPrivate=4096;WorkingSet=8192;PrivateBytes=12288}
        }
        return
    }
    throw 'Unexpected real provider access requested by the meter'
}
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-gpu-fixture-'+[guid]::NewGuid().ToString('N')+'.json')
function Assert($value,[string]$message) { if (!$value) { throw $message }; $script:checks++ }
$script:checks=0
try {
    $arguments=@{RootProcessId=77;DurationSeconds=2;Scenario='calibration';OutputPath=$fixture}
    if ($Scenario -ne 'Disabled') { $arguments.IncludeGpu=$true }
    & "$PSScriptRoot\..\scripts\Measure-ProcessTree.ps1" @arguments | Out-Null
    $report=[IO.File]::ReadAllText($fixture) | ConvertFrom-Json
    Assert ($report.rootName -eq 'fixture-dynamicbar.exe') 'Root identity changed'
    Assert ($report.sampleCount -ge 2) 'Too few report samples'
    Assert ($report.cpuPercent -ge 0 -and $report.privateWorkingSetMB -gt 0) 'CPU/RAM report regressed'
    Assert ([DynamicBarGpu.CounterQuery]::Alive -eq 0) 'GPU query was not disposed'
    switch ($Scenario) {
        'Available' {
            Assert ($report.samples[0].gpuBusiestEnginePercent -eq 25) 'New child GPU activity was accepted before identity warmup'
            Assert ($report.samples[1].gpuBusiestEnginePercent -eq 30.75) 'Related GPU work was not grouped by engine'
            Assert ($report.gpu.validSampleCount -eq $report.sampleCount) 'Valid samples lost from coverage'
            Assert ($report.gpu.peakPercent -eq 30.75) 'GPU peak changed'
        }
        'PidReuse' { Assert ($report.samples[1].gpuBusiestEnginePercent -eq 25) 'GPU history was attributed to a reused child PID' }
        'Zero' {
            Assert ($report.gpu.medianPercent -eq 0 -and $report.gpu.peakPercent -eq 0) 'Valid zero became missing'
            Assert ($report.gpu.validSampleCount -eq $report.sampleCount) 'Valid zero excluded from coverage'
        }
        'Disabled' {
            Assert (!$report.gpu.requested -and [DynamicBarGpu.CounterQuery]::Opened -eq 0) 'GPU queried without opt-in'
            Assert ($null -eq $report.gpu.medianPercent) 'Unrequested GPU became zero'
        }
        default {
            $expected=switch ($Scenario) { 'Unavailable' {'unavailable'} 'ReadError' {'unavailable'} 'Empty' {'no-counters'} 'Unrelated' {'no-matching-counters'} 'Invalid' {'invalid-counters'} }
            Assert ($report.samples[0].gpuStatus -eq $expected) 'Missing/invalid GPU status was mislabeled'
            Assert ($null -eq $report.gpu.medianPercent -and $null -eq $report.gpu.peakPercent) 'Missing GPU became a numeric statistic'
            Assert (!([IO.File]::ReadAllText($fixture)).Contains('private-path-sentinel')) 'Provider error leaked private diagnostic text'
            Assert ($report.gpu.validSampleCount -eq 0 -and $report.gpu.missingSampleCount -eq $report.sampleCount) 'Missing GPU coverage is wrong'
            if ($Scenario -eq 'ReadError') { Assert ([DynamicBarGpu.CounterQuery]::Reads -eq 2) 'A failed provider was repeatedly queried' }
        }
    }
    Write-Output "PASS $Scenario - $script:checks checks; synthetic providers only"
} finally {
    if ([IO.File]::Exists($fixture)) { [IO.File]::Delete($fixture) }
}
