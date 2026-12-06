param([string]$CurrentVersion = '')
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\core.ps1"
Add-Type -AssemblyName System.Net.Http, System.Security

function Read-ProbeKey {
    if (!$env:LOCALAPPDATA) { return $null }
    $path=Join-Path $env:LOCALAPPDATA 'DynamicBarNativePreview\updates\access.bin'
    $file=$null; $clear=$null
    try {
        $file=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        if ($file.Length -lt 1 -or $file.Length -gt 4096) { return $null }
        $cipher=New-Object byte[] ([int]$file.Length)
        $offset=0
        while ($offset -lt $cipher.Length) {
            $read=$file.Read($cipher,$offset,$cipher.Length-$offset)
            if ($read -eq 0) { return $null }
            $offset+=$read
        }
        $clear=[Security.Cryptography.ProtectedData]::Unprotect($cipher,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser)
        return [Text.UTF8Encoding]::new($false,$true).GetString($clear)
    } catch { return $null }
    finally {
        if ($clear) { [Array]::Clear($clear,0,$clear.Length) }
        if ($file) { $file.Dispose() }
    }
}

# The injectable credential callback and client let offline tests use only memory.
function Get-ProbeResult([string]$current,[scriptblock]$readKey,[Net.Http.HttpClient]$http=$null) {
    if ($current -cnotmatch '^(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,3})$') { return 'unavailable' }
    try { $key=& $readKey } catch { return 'no-key' }
    if ($key -isnot [string]) { return 'no-key' }
    $key=$key.Trim()
    if ($key.Length -lt 32 -or $key.Length -gt 512 -or $key -match '[\x00-\x1f\x7f]') { return 'no-key' }
    $owned=$false; $request=$null; $response=$null; $stream=$null; $memory=$null; $timeout=$null
    try {
        if ($null -eq $http) {
            $handler=[Net.Http.HttpClientHandler]::new()
            $handler.AllowAutoRedirect=$false
            $http=[Net.Http.HttpClient]::new($handler)
            $http.Timeout=[TimeSpan]::FromSeconds(15)
            $http.DefaultRequestHeaders.UserAgent.ParseAdd("Nunvi-Native/$current")
            $owned=$true
        }
        $timeout=[Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(15))
        $request=[Net.Http.HttpRequestMessage]::new([Net.Http.HttpMethod]::Get,'https://dynamicbar-updates.marcos-godoy00001.workers.dev/native/latest.json')
        $request.Headers.Authorization=[Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer',$key)
        $response=$http.SendAsync($request,[Net.Http.HttpCompletionOption]::ResponseHeadersRead,$timeout.Token).GetAwaiter().GetResult()
        if ([int]$response.StatusCode -ne 200 -or $response.Content.Headers.ContentLength -gt 16384) { return 'unavailable' }
        $stream=$response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
        $memory=[IO.MemoryStream]::new()
        $buffer=New-Object byte[] 4096
        while ($true) {
            $count=[Math]::Min($buffer.Length,16385-$memory.Length)
            $read=$stream.ReadAsync($buffer,0,$count,$timeout.Token).GetAwaiter().GetResult()
            if ($read -eq 0) { break }
            if ($memory.Length+$read -gt 16384) { return 'unavailable' }
            $memory.Write($buffer,0,$read)
        }
        $timeout.Token.ThrowIfCancellationRequested()
        $release=Read-Release ([Text.UTF8Encoding]::new($false,$true).GetString($memory.ToArray()))
        if (Test-NewerVersion $release.version $current) { return 'available|'+$release.version }
        return 'current'
    } catch { return 'unavailable' }
    finally {
        $key=$null
        if ($memory) { $memory.Dispose() }
        if ($stream) { $stream.Dispose() }
        if ($response) { $response.Dispose() }
        if ($request) { $request.Dispose() }
        if ($timeout) { $timeout.Dispose() }
        if ($owned) { $http.Dispose() }
    }
}

if ($MyInvocation.InvocationName -eq '.') { return }
try { Get-ProbeResult $CurrentVersion {Read-ProbeKey} }
catch { 'unavailable' }
