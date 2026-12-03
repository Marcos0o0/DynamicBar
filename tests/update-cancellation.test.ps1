param([string]$Case = 'All')
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\..\updates\ui.ps1" -Mode Check -Source $PSCommandPath -CurrentVersion '0.2.0'
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Threading;
using System.Threading.Tasks;
public class CancellationFixtureStream : MemoryStream {
    public Action<int> AfterRead;
    public bool Disposed;
    public CancellationToken ReadToken;
    public CancellationFixtureStream(byte[] bytes) : base(bytes) {}
    public override Task<int> ReadAsync(byte[] buffer, int offset, int count, CancellationToken token) {
        ReadToken = token;
        int read = Read(buffer, offset, Math.Min(count, 3));
        if (AfterRead != null) AfterRead(read);
        return Task.FromResult(read);
    }
    protected override void Dispose(bool disposing) { Disposed = true; base.Dispose(disposing); }
}
public class CancellationFixtureHandler : HttpMessageHandler {
    public Action OnHeaders;
    public Action<int> AfterRead;
    public int Requests;
    public long DeclaredLength = -1;
    public CancellationToken Token;
    public CancellationFixtureStream Stream;
    protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token) {
        Requests++; Token = token;
        Stream = new CancellationFixtureStream(System.Text.Encoding.ASCII.GetBytes("MZsynthetic-payload"));
        Stream.AfterRead = AfterRead;
        var reply = new HttpResponseMessage(HttpStatusCode.OK);
        reply.Content = new StreamContent(Stream);
        if (DeclaredLength >= 0) reply.Content.Headers.ContentLength = DeclaredLength;
        if (OnHeaders != null) OnHeaders();
        return Task.FromResult(reply);
    }
}
// Never enumerate or message the real desktop from these tests.
public static class NativeUpdateExit {
    public static int Calls;
    public static Action OnRequest;
    public static void Request() { Calls++; if (OnRequest != null) OnRequest(); }
}
'@ -ReferencedAssemblies System.Net.Http
$script:checks = 0
function Assert($value, $message) { if (!$value) { throw $message }; $script:checks++ }
function Reject([scriptblock]$action) {
    $caught = $false
    try { & $action | Out-Null } catch { $caught = $true }
    Assert $caught 'Cancellation or invalid transfer was accepted'
}
$fixtureRoot = Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-cancellation-' + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($fixtureRoot) | Out-Null
$download = Join-Path $fixtureRoot 'download.exe'
$profileLock = Join-Path $fixtureRoot 'instance.lock'
$profileData = Join-Path $fixtureRoot 'profile.db'
[IO.File]::WriteAllText($profileData,'synthetic-profile-to-keep')
$profileHash = (Get-FileHash -LiteralPath $profileData -Algorithm SHA256).Hash
$handler = [CancellationFixtureHandler]::new()
$client = [Net.Http.HttpClient]::new($handler)
$status = [pscustomobject]@{Text=''}
$progress = [pscustomobject]@{Value=0}
$script:release = [pscustomobject]@{version='0.3.0'}
$script:readCount = 0
$script:lockFixture = $null
$cases = [ordered]@{
    BeforeDownload = {
        $script:cancelled = $true
        Reject { Fetch 'native/payload.exe' 'synthetic-only' 64 $download }
        Assert ($handler.Requests -eq 0) 'Cancelled transfer still issued a request'
        Assert (![IO.File]::Exists($download)) 'Cancelled transfer created a file'
    }
    CompletedResponse = {
        $handler.OnHeaders = [Action]{ $script:cancelled = $true }
        Reject { Fetch 'native/payload.exe' 'synthetic-only' 64 $download }
        Assert (![IO.File]::Exists($download)) 'Cancelled completed response wrote a file'
        Assert $handler.Stream.Disposed 'Cancelled response stream was not disposed'
    }
    BetweenChunks = {
        $handler.AfterRead = [Action[int]]{ param($read) $script:readCount++; if ($script:readCount -eq 2) { $script:cancelled = $true } }
        Reject { Fetch 'native/payload.exe' 'synthetic-only' 64 $download }
        Assert ($script:readCount -eq 2) 'Cancellation did not stop at the next chunk'
        Assert (![IO.File]::Exists($download)) 'Cancelled partial download remains'
        Assert $handler.Stream.Disposed 'Cancelled body stream was not disposed'
        Assert $handler.Stream.ReadToken.IsCancellationRequested 'The active body-read token was not cancelled'
    }
    CompletedBody = {
        $handler.AfterRead = [Action[int]]{ param($read) if ($read -eq 0) { $script:cancelled = $true } }
        Reject { Fetch 'native/payload.exe' 'synthetic-only' 64 $download }
        Assert (![IO.File]::Exists($download)) 'Cancellation at EOF accepted a payload'
    }
    ExistingDestination = {
        [IO.File]::WriteAllText($download,'existing-file-to-keep')
        Reject { Fetch 'native/payload.exe' 'synthetic-only' 64 $download }
        Assert ([IO.File]::ReadAllText($download) -eq 'existing-file-to-keep') 'An existing destination was changed or deleted'
    }
    OversizeBody = {
        $handler.DeclaredLength = 1
        Reject { Fetch 'native/payload.exe' 'synthetic-only' 5 $download }
        Assert (![IO.File]::Exists($download)) 'Oversized body left a partial executable'
    }
    BeforeClose = {
        $script:cancelled = $true
        Reject { Wait-AppExit }
        Assert ([NativeUpdateExit]::Calls -eq 0) 'Cancellation still requested app shutdown'
    }
    AtCloseBoundary = {
        [NativeUpdateExit]::OnRequest = [Action]{ $script:cancelled = $true }
        Reject { Wait-AppExit }
        Assert ([NativeUpdateExit]::Calls -eq 1) 'Close boundary was not exercised'
    }
    AtLockRelease = {
        $script:lockFixture = [IO.File]::Open($profileLock,[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
        [NativeUpdateExit]::OnRequest = [Action]{ $script:lockFixture.Dispose(); $script:lockFixture=$null; $script:cancelled=$true }
        Reject { Wait-AppExit }
        Assert ([NativeUpdateExit]::Calls -eq 1) 'Lock-release boundary was not exercised'
    }
}
try {
    if ($Case -ne 'All' -and !$cases.Contains($Case)) { throw 'Unknown fixture case' }
    foreach ($name in $cases.Keys) {
        if ($Case -ne 'All' -and $Case -ne $name) { continue }
        $script:cancelled=$false; $script:readCount=0
        $handler.Requests=0; $handler.OnHeaders=$null; $handler.AfterRead=$null; $handler.DeclaredLength=-1
        [NativeUpdateExit]::Calls=0; [NativeUpdateExit]::OnRequest=$null
        try {
            & $cases[$name]
            Assert ((Get-FileHash -LiteralPath $profileData -Algorithm SHA256).Hash -eq $profileHash) 'The fixture profile changed'
            Write-Output "PASS $name"
        } finally {
            if ($script:lockFixture) { $script:lockFixture.Dispose(); $script:lockFixture=$null }
            foreach ($file in @($download,$profileLock)) { if ([IO.File]::Exists($file)) { [IO.File]::Delete($file) } }
        }
    }
    Write-Output "Update cancellation: $script:checks checks passed; synthetic HTTP, no windows or real profile."
} finally {
    $client.Dispose()
    if ($script:lockFixture) { $script:lockFixture.Dispose() }
    foreach ($file in @($download,$profileLock,$profileData)) { if ([IO.File]::Exists($file)) { [IO.File]::Delete($file) } }
    [IO.Directory]::Delete($fixtureRoot)
}
