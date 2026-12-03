param([string]$Binary = '', [string]$ExpectedVersion = '')
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\..\updates\ui.ps1" -Mode Check -Source $PSCommandPath -CurrentVersion '0.2.0'
Add-Type -TypeDefinition @'
using System;
using System.Net;
using System.Net.Http;
using System.Threading;
using System.Threading.Tasks;
public class FixtureUpdateHandler : HttpMessageHandler {
    public int Code = 200;
    public string Body = "{\"ok\":true}";
    public long Length = -1;
    public string LastUrl;
    protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken token) {
        LastUrl = request.RequestUri.AbsoluteUri;
        var reply = new HttpResponseMessage((HttpStatusCode)Code);
        reply.Content = new StringContent(Body);
        if (Length >= 0) reply.Content.Headers.ContentLength = Length;
        if (Code == 302) reply.Headers.Location = new Uri("https://untrusted.example/file");
        return Task.FromResult(reply);
    }
}
'@ -ReferencedAssemblies System.Net.Http
$script:checks = 0
function Assert($value, $message) { if (!$value) { throw $message }; $script:checks++ }
function Reject([scriptblock]$action) {
    $failed = $false
    try { & $action | Out-Null } catch { $failed = $true }
    Assert $failed 'Unsafe HTTP response accepted'
}
$handler = [FixtureUpdateHandler]::new()
$client = [Net.Http.HttpClient]::new($handler)
$status = [pscustomobject]@{Text=''}
$progress = [pscustomobject]@{Value=0}
$script:release = [pscustomobject]@{version='0.3.0'}
$stateDir = Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-transport-test-' + [guid]::NewGuid())
[IO.Directory]::CreateDirectory($stateDir) | Out-Null
try {
    Assert ((Fetch 'native/latest.json' 'synthetic-key' 16384) -eq '{"ok":true}') 'Valid response rejected'
    Assert ($handler.LastUrl -eq 'https://dynamicbar-updates.marcos-godoy00001.workers.dev/native/latest.json') 'Wrong channel'
    foreach ($code in @(302,401,403,404,500)) { $handler.Code = $code; Reject { Fetch 'native/latest.json' 'key' 16384 } }
    $handler.Code = 200; $handler.Length = 999999
    Reject { Fetch 'native/latest.json' 'key' 16384 }
    $handler.Length = 1; $handler.Body = 'x' * 17000
    Reject { Fetch 'native/latest.json' 'key' 16384 }
    $handler.Length = -1; $handler.Body = 'MZpayload'
    $download = Join-Path $stateDir 'download.exe'
    Fetch 'native/DynamicBar-Native-Windows-0.3.0.exe' 'key' 9 $download
    Assert ([IO.File]::ReadAllText($download) -eq 'MZpayload') 'Streaming download changed bytes'
    $key = 'synthetic-beta-key-with-at-least-32-characters'
    Save-Key $key
    Save-Key ($key + '-replaced')
    $cipher = [IO.File]::ReadAllBytes((Join-Path $stateDir 'access.bin'))
    Assert (![Text.Encoding]::UTF8.GetString($cipher).Contains('synthetic')) 'Key saved as plaintext'
    $clear = [Security.Cryptography.ProtectedData]::Unprotect($cipher, $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)
    Assert ([Text.Encoding]::UTF8.GetString($clear) -eq ($key + '-replaced')) 'DPAPI key roundtrip failed'
    if ($Binary) {
        if (!$ExpectedVersion) {
            $cargo=Get-Content -LiteralPath "$PSScriptRoot\..\Cargo.toml" -Raw
            if ($cargo -notmatch '(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"') { throw 'Missing expected binary version' }
            $ExpectedVersion=$Matches[1]
        }
        Assert ((Read-AppVersion $Binary) -eq $ExpectedVersion) 'Native version command failed'
        Validate-App $Binary $ExpectedVersion
        Assert $true 'Hidden native self-check completed'
        Reject { Validate-App $Binary '9.9.9' }
    }
    Write-Output "Update transport: $script:checks checks passed (in-memory HTTP, no real requests)."
} finally {
    $client.Dispose()
    Get-ChildItem -LiteralPath $stateDir -File | Remove-Item -Force
    Remove-Item -LiteralPath $stateDir
}
