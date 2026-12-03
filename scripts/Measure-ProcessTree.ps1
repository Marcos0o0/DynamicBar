param(
    [int]$RootProcessId,
    [ValidateRange(2, 3600)][int]$DurationSeconds = 120,
    [ValidateSet('idle', 'paused', 'music-closed', 'music-open', 'demo', 'transition', 'calibration')][string]$Scenario = 'idle',
    [string]$OutputPath,
    [switch]$SelfTest,
    [switch]$IncludeGpu
)
$ErrorActionPreference = 'Stop'

function Get-CpuShare([double]$CpuSeconds, [double]$WallSeconds, [int]$LogicalProcessors) {
    if ($WallSeconds -le 0 -or $LogicalProcessors -le 0 -or $CpuSeconds -lt 0) { throw 'Invalid CPU sample' }
    return 100 * $CpuSeconds / $WallSeconds / $LogicalProcessors
}
function Get-Median($Values) {
    $sorted = @($Values | Sort-Object)
    if (-not $sorted.Count) { throw 'Empty sample set' }
    $middle = [int][Math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2) { return [double]$sorted[$middle] }
    return ([double]$sorted[$middle - 1] + [double]$sorted[$middle]) / 2
}
function Get-GpuUsage($Rows, $EligibleIds) {
    $engines=@{}; $seen=@{}; $invalid=$false
    foreach ($row in $Rows) {
        if ($row.Name -notmatch '^pid_(?<process>[0-9]+)_(?<adapter>luid_0x[0-9a-f]+_0x[0-9a-f]+_phys_[0-9]+)_eng_(?<engine>[0-9]+)_engtype_.+$') { continue }
        $processId=0
        if (![int]::TryParse($Matches.process,[ref]$processId) -or !$EligibleIds.Contains($processId)) { continue }
        $engine=$Matches.adapter.ToLowerInvariant() + '/eng_' + $Matches.engine
        if ($seen.ContainsKey($row.Name) -or $row.Status -notin @(0,1) -or $null -eq $row.Percent -or
            [double]::IsNaN([double]$row.Percent) -or [double]::IsInfinity([double]$row.Percent) -or
            [double]$row.Percent -lt 0 -or [double]$row.Percent -gt 100) { $invalid=$true; continue }
        $seen[$row.Name]=$true
        $engines[$engine]+=[double]$row.Percent
    }
    if ($invalid) { return [pscustomobject]@{status='invalid-counters';percent=$null;engine=$null} }
    if (!$engines.Count) {
        $status=if (@($Rows).Count) { 'no-matching-counters' } else { 'no-counters' }
        return [pscustomobject]@{status=$status;percent=$null;engine=$null}
    }
    $busiest=$engines.Keys | Sort-Object @{Expression={ $engines[$_] };Descending=$true},@{Expression={ $_ }} | Select-Object -First 1
    return [pscustomobject]@{status='available';percent=[Math]::Round([Math]::Min([double]100,[double]$engines[$busiest]),4);engine=$busiest}
}
function Write-NewReport([string]$Path, [string]$Json) {
    $destination = [IO.Path]::GetFullPath($Path)
    $temporary = Join-Path ([IO.Path]::GetDirectoryName($destination)) ('.dynamicbar-report-' + [guid]::NewGuid().ToString('N') + '.next')
    try {
        $stream = [IO.File]::Open($temporary, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
        try {
            $bytes = [Text.UTF8Encoding]::new($false).GetBytes($Json)
            $stream.Write($bytes, 0, $bytes.Length)
            $stream.Flush($true)
        } finally { $stream.Dispose() }
        [IO.File]::Move($temporary, $destination)
    } finally {
        if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) }
    }
}
function Get-TreeIds($Processes, [int]$RootId, [hashtable]$Known = @{}) {
    $current = @{}
    foreach ($process in $Processes) {
        if ($process.CreationDate -is [datetime]) { $current[[int]$process.ProcessId] = $process }
    }
    if (-not $current.ContainsKey($RootId)) { throw 'Root process has no valid creation time' }
    $rootCreated = $current[$RootId].CreationDate.ToUniversalTime().Ticks
    if ($Known.ContainsKey($RootId) -and $Known[$RootId] -ne $rootCreated) { $Known.Clear() }
    foreach ($id in @($Known.Keys)) {
        if (-not $current.ContainsKey($id) -or $current[$id].CreationDate.ToUniversalTime().Ticks -ne $Known[$id]) { $Known.Remove($id) }
    }
    $Known[$RootId] = $rootCreated
    $ids = New-Object 'System.Collections.Generic.HashSet[int]'
    foreach ($id in $Known.Keys) { [void]$ids.Add($id) }
    do {
        $changed = $false
        foreach ($process in $current.Values) {
            $parentId = [int]$process.ParentProcessId
            $id = [int]$process.ProcessId
            if ($ids.Contains($parentId) -and $current.ContainsKey($parentId) -and $process.CreationDate -ge $current[$parentId].CreationDate -and $ids.Add($id)) {
                $Known[$id] = $process.CreationDate.ToUniversalTime().Ticks
                $changed = $true
            }
        }
    } while ($changed)
    return ,$ids
}
if ($SelfTest) {
    $reportFixture = Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-meter-' + [guid]::NewGuid().ToString('N') + '.json')
    try {
        $expected = '{"test":"' + [char]0xE1 + [char]0xE9 + [char]0xF1 + '"}'
        Write-NewReport $reportFixture $expected
        $before = [IO.File]::ReadAllText($reportFixture)
        $rejected = $false
        try { Write-NewReport $reportFixture '{"replaced":true}' } catch { $rejected = $true }
        if (!$rejected -or [IO.File]::ReadAllText($reportFixture) -ne $before) { throw 'Existing report was overwritten' }
        if ($before -ne $expected) { throw 'Report encoding failed' }
    } finally {
        if ([IO.File]::Exists($reportFixture)) { [IO.File]::Delete($reportFixture) }
    }
    if ([Math]::Abs((Get-CpuShare 4 2 4) - 50) -gt 0.00001) { throw 'CPU normalization failed' }
    if ((Get-CpuShare 0 2 4) -ne 0) { throw 'Idle CPU failed' }
    if ((Get-Median @(4, 1, 3, 2)) -ne 2.5) { throw 'Even median failed' }
    if ((Get-Median @(8, 3, 1)) -ne 3) { throw 'Odd median failed' }
    $epoch = [datetime]'2026-11-20T00:00:00Z'
    $fixture = @(
        [pscustomobject]@{ProcessId = 10; ParentProcessId = 0; CreationDate = $epoch},
        [pscustomobject]@{ProcessId = 30; ParentProcessId = 20; CreationDate = $epoch.AddSeconds(2)},
        [pscustomobject]@{ProcessId = 20; ParentProcessId = 10; CreationDate = $epoch.AddSeconds(1)},
        [pscustomobject]@{ProcessId = 40; ParentProcessId = 99; CreationDate = $epoch.AddSeconds(3)}
    )
    $found = Get-TreeIds $fixture 10
    if ($found.Count -ne 3 -or -not $found.Contains(30) -or $found.Contains(40)) { throw 'Process tree failed' }
    $known = @{}
    $first = @(
        [pscustomobject]@{ProcessId = 10; ParentProcessId = 0; CreationDate = $epoch},
        [pscustomobject]@{ProcessId = 20; ParentProcessId = 10; CreationDate = $epoch.AddSeconds(1)},
        [pscustomobject]@{ProcessId = 30; ParentProcessId = 20; CreationDate = $epoch.AddSeconds(2)}
    )
    Get-TreeIds $first 10 $known | Out-Null
    $survivors = Get-TreeIds @($first[0], $first[2]) 10 $known
    if (-not $survivors.Contains(30) -or $survivors.Contains(20)) { throw 'Lost a surviving descendant after its parent exited' }
    $reused = @(
        $first[0],
        [pscustomobject]@{ProcessId = 20; ParentProcessId = 10; CreationDate = $epoch.AddSeconds(10)},
        [pscustomobject]@{ProcessId = 40; ParentProcessId = 20; CreationDate = $epoch.AddSeconds(5)}
    )
    $fresh = Get-TreeIds $reused 10 $known
    if ($fresh.Contains(40) -or -not $fresh.Contains(20)) { throw 'Reused parent PID adopted an older unrelated process' }
    $rejected = $false
    try { Get-CpuShare 1 0 4 | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw 'Invalid sample accepted' }
    $eligible = New-Object 'System.Collections.Generic.HashSet[int]'
    [void]$eligible.Add(10); [void]$eligible.Add(20)
    $gpuRows = @(
        [pscustomobject]@{Name='pid_10_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D';Percent=20.25;Status=0},
        [pscustomobject]@{Name='pid_20_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D';Percent=30.5;Status=1},
        [pscustomobject]@{Name='pid_10_luid_0x00000000_0x00000001_phys_0_eng_1_engtype_Copy';Percent=45;Status=0},
        [pscustomobject]@{Name='pid_999_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D';Percent=100;Status=0},
        [pscustomobject]@{Name='pid_10_luid_0x00000000_0x00000002_phys_0_eng_0_engtype_3D';Percent=40;Status=0}
    )
    $usage=Get-GpuUsage $gpuRows $eligible
    if ($usage.status -ne 'available' -or $usage.percent -ne 50.75) { throw 'GPU must sum related processes on one engine, then take the busiest engine across adapters' }
    if ((Get-GpuUsage @() $eligible).percent -ne $null) { throw 'Missing GPU counters became zero' }
    $zero=@([pscustomobject]@{Name=$gpuRows[0].Name;Percent=0;Status=0})
    $zeroUsage=Get-GpuUsage $zero $eligible
    if ($zeroUsage.status -ne 'available' -or $zeroUsage.percent -ne 0) { throw 'A valid GPU zero was lost' }
    $capped=@(
        [pscustomobject]@{Name=$gpuRows[0].Name;Percent=70;Status=0},
        [pscustomobject]@{Name=$gpuRows[1].Name;Percent=60;Status=0}
    )
    if ((Get-GpuUsage $capped $eligible).percent -ne 100) { throw 'GPU engine aggregate exceeded 100 percent' }
    foreach ($bad in @(
        [pscustomobject]@{Name=$gpuRows[0].Name;Percent=[double]::NaN;Status=0},
        [pscustomobject]@{Name=$gpuRows[0].Name;Percent=[double]::PositiveInfinity;Status=0},
        [pscustomobject]@{Name=$gpuRows[0].Name;Percent=-1;Status=0},
        [pscustomobject]@{Name=$gpuRows[0].Name;Percent=101;Status=0},
        [pscustomobject]@{Name=$gpuRows[0].Name;Percent=0;Status=3221228486}
    )) {
        $invalid=Get-GpuUsage @($bad) $eligible
        if ($invalid.status -ne 'invalid-counters' -or $null -ne $invalid.percent) { throw 'An invalid GPU sample became a measured value' }
    }
    if ((Get-GpuUsage @($gpuRows[0],$gpuRows[0]) $eligible).status -ne 'invalid-counters') { throw 'Duplicate GPU instance counted twice' }
    $none=New-Object 'System.Collections.Generic.HashSet[int]'
    $unknown=Get-GpuUsage $gpuRows $none
    if ($unknown.status -ne 'no-matching-counters' -or $null -ne $unknown.percent) { throw 'Unrelated GPU processes became target activity' }
    Write-Output 'PASS: CPU, median, descendants, report integrity and 11 GPU aggregation checks'
    exit 0
}
if ($RootProcessId -le 0) { throw 'Specify -RootProcessId from the actual app process.' }
if (-not $OutputPath) { throw 'Specify -OutputPath for the aggregate JSON report.' }
$output = [IO.Path]::GetFullPath($OutputPath)
if (Test-Path -LiteralPath $output) { throw 'Report already exists; choose a new output path.' }
$root = Get-CimInstance Win32_Process -Filter "ProcessId = $RootProcessId"
if (-not $root) { throw 'Root process not running' }
$created = $root.CreationDate
$logical = [Environment]::ProcessorCount
$watch = [Diagnostics.Stopwatch]::StartNew()
$previous = @{}
$knownDescendants = @{}
$previousAt = 0.0
$samples = New-Object 'System.Collections.Generic.List[object]'
$names = New-Object 'System.Collections.Generic.HashSet[string]'
$cpuTotal = 0.0
$wallTotal = 0.0
$gpuQuery=$null; $gpuError=$null
try {
    if ($IncludeGpu) {
        try {
            if (!('DynamicBarGpu.CounterQuery' -as [type])) { Add-Type -Path (Join-Path $PSScriptRoot 'GpuCounters.cs') }
            $gpuQuery=[DynamicBarGpu.CounterQuery]::new()
        } catch {
            $gpuError=if ($_.Exception.Message -match 'GPU counter error 0x[0-9A-Fa-f]{8}') { $Matches[0] } else { 'GPU counters could not be opened.' }
        }
    }
    while ($true) {
        $processes = @(Get-CimInstance Win32_Process)
        $currentRoot = $processes | Where-Object { $_.ProcessId -eq $RootProcessId }
        if (-not $currentRoot -or $currentRoot.CreationDate -ne $created) { throw 'Root process exited or PID was reused; sample rejected.' }
        $ids = Get-TreeIds $processes $RootProcessId $knownDescendants
        $counters = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids.Contains([int]$_.IDProcess) })
        if (-not $counters.Count) { throw 'Performance counters unavailable' }
        $at = $watch.Elapsed.TotalSeconds
        $next = @{}
        $delta = 0.0
        $eligibleGpu=New-Object 'System.Collections.Generic.HashSet[int]'
        [double]$privateResident = 0
        [double]$working = 0
        [double]$committed = 0
        foreach ($counter in $counters) {
            $id = [int]$counter.IDProcess
            $process = $processes | Where-Object { $_.ProcessId -eq $id }
            $identity = [string]$id + ':' + $process.CreationDate.ToUniversalTime().Ticks
            $cpu = [double]$counter.PercentProcessorTime / 10000000
            if ($previous.ContainsKey($identity)) {
                $delta += [Math]::Max(0, $cpu - $previous[$identity])
                [void]$eligibleGpu.Add($id)
            }
            $next[$identity] = $cpu
            $privateResident += [double]$counter.WorkingSetPrivate
            $working += [double]$counter.WorkingSet
            $committed += [double]$counter.PrivateBytes
            [void]$names.Add([string]$process.Name)
        }
        $gpuUsage=[pscustomobject]@{status='not-requested';percent=$null;engine=$null}
        if ($IncludeGpu) {
            if ($gpuQuery) {
                try { $gpuUsage=Get-GpuUsage @($gpuQuery.Read()) $eligibleGpu }
                catch {
                    $gpuError=if ($_.Exception.Message -match 'GPU counter error 0x[0-9A-Fa-f]{8}') { $Matches[0] } else { 'GPU counter collection failed.' }
                    $gpuQuery.Dispose(); $gpuQuery=$null
                }
            }
            if (!$gpuQuery) { $gpuUsage=[pscustomobject]@{status='unavailable';percent=$null;engine=$null} }
        }
        if ($previous.Count) {
            $wall = $at - $previousAt
            $cpuTotal += $delta
            $wallTotal += $wall
            $samples.Add([pscustomobject]@{
                seconds = [Math]::Round($at, 3)
                cpuPercent = [Math]::Round((Get-CpuShare $delta $wall $logical), 4)
                privateWorkingSetMB = [Math]::Round($privateResident / 1MB, 3)
                workingSetMB = [Math]::Round($working / 1MB, 3)
                privateBytesMB = [Math]::Round($committed / 1MB, 3)
                processes = $counters.Count
                gpuStatus = $gpuUsage.status
                gpuBusiestEnginePercent = $gpuUsage.percent
                gpuEngine = $gpuUsage.engine
            })
        }
        $previous = $next
        $previousAt = $at
        if ($wallTotal -ge $DurationSeconds) { break }
        Start-Sleep -Milliseconds 1000
    }
    if ($samples.Count -lt 2) { throw 'Insufficient samples' }
    $validGpu=@($samples | Where-Object { $_.gpuStatus -eq 'available' } | ForEach-Object { $_.gpuBusiestEnginePercent })
    $report = [ordered]@{
        schema = 1
        recordedAtUTC = [DateTime]::UtcNow.ToString('o')
        scenario = $Scenario
        rootName = [string]$root.Name
        logicalProcessors = $logical
        sampledSeconds = [Math]::Round($wallTotal, 3)
        sampleCount = $samples.Count
        processNames = @($names | Sort-Object)
        cpuPercent = [Math]::Round((Get-CpuShare $cpuTotal $wallTotal $logical), 4)
        privateWorkingSetMB = Get-Median @($samples | ForEach-Object { $_.privateWorkingSetMB })
        workingSetMB = Get-Median @($samples | ForEach-Object { $_.workingSetMB })
        privateBytesMB = Get-Median @($samples | ForEach-Object { $_.privateBytesMB })
        gpu = [ordered]@{
            requested=[bool]$IncludeGpu
            metric='busiest-physical-engine-across-process-tree'
            validSampleCount=$validGpu.Count
            missingSampleCount=if ($IncludeGpu) { $samples.Count-$validGpu.Count } else { 0 }
            medianPercent=if ($validGpu.Count) { Get-Median $validGpu } else { $null }
            peakPercent=if ($validGpu.Count) { ($validGpu | Measure-Object -Maximum).Maximum } else { $null }
            error=$gpuError
        }
        limitations = @('Unchanged workload must be established separately; this script does not simulate user input.', 'New/exited children can lose part of one sampling interval.', 'Summed working set includes shared pages more than once; compare private working set separately.', 'GPU counters cover only attributable process-tree work; DWM composition, FPS, display latency and VRAM are not measured.', 'GPU rate counters use the provider sampling interval; new/reused process IDs require a previous matching CPU identity. Missing/invalid GPU samples stay null and are excluded from GPU statistics.')
        samples = @($samples.ToArray())
    }
    Write-NewReport $output ($report | ConvertTo-Json -Depth 5)
    [pscustomobject]$report | Select-Object rootName, scenario, sampledSeconds, sampleCount, cpuPercent, privateWorkingSetMB, privateBytesMB | Format-List
    if ($IncludeGpu) { [pscustomobject]$report.gpu | Format-List }

} finally {
    if ($gpuQuery) { $gpuQuery.Dispose() }
}
