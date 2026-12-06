$ErrorActionPreference='Stop'
if (!(Test-Path -LiteralPath "$PSScriptRoot\..\updates\probe.ps1")) {throw 'Automatic update probe is missing'}
. "$PSScriptRoot\..\updates\probe.ps1"
Add-Type -TypeDefinition @'
using System;
using System.Net;
using System.Net.Http;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
public class ProbeFixtureContent : HttpContent {
    public byte[] Bytes;
    public long Length = -1;
    public ProbeFixtureContent(string text) {Bytes=System.Text.Encoding.UTF8.GetBytes(text);}
    protected override bool TryComputeLength(out long n) {n=Length;return Length>=0;}
    protected override Task SerializeToStreamAsync(Stream stream,TransportContext context) {return stream.WriteAsync(Bytes,0,Bytes.Length);}
    protected override Task<Stream> CreateContentReadStreamAsync() {return Task.FromResult<Stream>(new MemoryStream(Bytes,false));}
}
public class ProbeFixtureHandler : HttpMessageHandler {
    public int Code=200;
    public string Body;
    public long Length=-1;
    public string LastUrl;
    public int Calls;
    public bool Cancel;
    public bool Authorized;
    protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request,CancellationToken token) {
        Calls++; LastUrl=request.RequestUri.AbsoluteUri;
        Authorized=request.Headers.Authorization!=null && request.Headers.Authorization.Scheme=="Bearer"
            && request.Headers.Authorization.Parameter=="synthetic-private-beta-key-with-32-characters";
        if(Cancel) {
            var cancelled=new TaskCompletionSource<HttpResponseMessage>();
            cancelled.SetCanceled(); return cancelled.Task;
        }
        var reply=new HttpResponseMessage((HttpStatusCode)Code);
        var content=new ProbeFixtureContent(Body); content.Length=Length;
        reply.Content=content;
        if(Code==302) reply.Headers.Location=new Uri("https://untrusted.example/");
        return Task.FromResult(reply);
    }
}
'@ -ReferencedAssemblies System.Net.Http
$script:checks=0
function Assert($ok,[string]$message) {if(!$ok){throw $message};$script:checks++}
$handler=[ProbeFixtureHandler]::new()
$client=[Net.Http.HttpClient]::new($handler)
$valid='{"schema":1,"app":"dynamicbar-native","arch":"x64","version":"0.4.2","file":"DynamicBar-Native-Windows-0.4.2.exe","size":1,"sha256":"'+('a'*64)+'"}'
$key={'synthetic-private-beta-key-with-32-characters'}
try {
    $handler.Body=$valid
    Assert ((Get-ProbeResult '0.4.1' $key $client) -ceq 'available|0.4.2') 'Valid newer release should notify'
    Assert ($handler.LastUrl -ceq 'https://dynamicbar-updates.marcos-godoy00001.workers.dev/native/latest.json') 'Wrong private channel'
    Assert $handler.Authorized 'Saved credential was not used as a bearer token'
    Assert ((Get-ProbeResult '0.4.2' $key $client) -ceq 'current') 'Current version should be silent'
    Assert ((Get-ProbeResult '0.5.0' $key $client) -ceq 'current') 'Older release should be silent'
    $calls=$handler.Calls
    foreach($read in @({$null},{throw 'synthetic decryption failure'},{'short'},{"bad`nkey"})) {
        Assert ((Get-ProbeResult '0.4.1' $read $client) -ceq 'no-key') 'Missing or invalid key should be silent'
    }
    Assert ($handler.Calls -eq $calls) 'No request should run without a usable credential'
    foreach($code in @(301,302,307,401,403,404,500)) {
        $handler.Code=$code
        Assert ((Get-ProbeResult '0.4.1' $key $client) -ceq 'unavailable') 'Non-success response should be silent'
    }
    $handler.Code=200
    foreach($body in @('{','{}',$valid.Replace('"x64"','"arm64"'),$valid.Replace('0.4.2','00.4.2'),('x'*16385))) {
        $handler.Body=$body
        Assert ((Get-ProbeResult '0.4.1' $key $client) -ceq 'unavailable') 'Unvalidated or oversized release accepted'
    }
    $handler.Body=$valid;$handler.Length=16385
    Assert ((Get-ProbeResult '0.4.1' $key $client) -ceq 'unavailable') 'Oversized declared length accepted'
    $handler.Body='x'*16385;$handler.Length=-1
    Assert ((Get-ProbeResult '0.4.1' $key $client) -ceq 'unavailable') 'Oversized unknown length accepted'
    $handler.Length=1
    Assert ((Get-ProbeResult '0.4.1' $key $client) -ceq 'unavailable') 'Oversized dishonest length accepted'
    $handler.Cancel=$true
    Assert ((Get-ProbeResult '0.4.1' $key $client) -ceq 'unavailable') 'Cancelled request should be silent'
    $handler.Cancel=$false;$handler.Length=-1;$handler.Body=$valid
    Assert ((Get-ProbeResult 'invalid' $key $client) -ceq 'unavailable') 'Invalid current version accepted'
    $handler.Body=$valid.TrimEnd('}')+',"extra":"'+(([string][char]0x20ac)*6000)+'"}'
    Assert ((Get-ProbeResult '0.4.1' $key $client) -ceq 'unavailable') 'Body limit must count bytes, not characters'
    Write-Output "Automatic update probe: $script:checks checks passed (synthetic credentials and in-memory HTTP only)."
} finally {$client.Dispose()}
