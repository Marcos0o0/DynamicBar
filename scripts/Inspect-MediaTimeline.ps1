param([ValidateRange(2, 60)][int]$Samples = 8)
$ErrorActionPreference = 'Stop'

# Run in Windows PowerShell 5.1: read-only GSMTC inspection, without song text.
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$managerType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and
    $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1
if (-not $asTask) { throw 'WinRT task adapter unavailable' }
$request = $managerType::RequestAsync()
$task = $asTask.MakeGenericMethod($managerType).Invoke($null, @($request))
try {
    if (-not $task.Wait(5000)) { throw 'Media manager request timed out' }
} catch {
    if ($task.Exception) { throw $task.Exception.GetBaseException() }
    throw
}
$manager = $task.Result
$rows = @()
for ($sample = 0; $sample -lt $Samples; $sample++) {
    $sessions = @($manager.GetSessions())
    foreach ($session in $sessions) {
        $playback = $session.GetPlaybackInfo()
        $timeline = $session.GetTimelineProperties()
        $rows += [pscustomobject]@{
            sample = $sample
            observedUtc = [DateTimeOffset]::UtcNow.ToString('o')
            sourceAppId = $session.SourceAppUserModelId
            status = $playback.PlaybackStatus.ToString()
            rate = $playback.PlaybackRate
            startSeconds = $timeline.StartTime.TotalSeconds
            endSeconds = $timeline.EndTime.TotalSeconds
            positionSeconds = $timeline.Position.TotalSeconds
            lastUpdatedUtc = $timeline.LastUpdatedTime.ToUniversalTime().ToString('o')
            canSeek = $playback.Controls.IsPlaybackPositionEnabled
        }
    }
    if ($sample -lt $Samples - 1) { Start-Sleep -Milliseconds 1000 }
}
[pscustomobject]@{
    samples = $Samples
    rows = $rows
    sessionCountAtEnd = @($manager.GetSessions()).Count
    readOnly = $true
} | ConvertTo-Json -Depth 5
