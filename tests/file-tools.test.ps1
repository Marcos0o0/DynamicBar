$ErrorActionPreference='Stop'
. "$PSScriptRoot\..\file-tools\core.ps1"
$script:checks=0
function Assert($value,$message) {if (!$value) {throw $message};$script:checks++}
function Reject([scriptblock]$work) {$failed=$false;try {& $work | Out-Null}catch{$failed=$true};Assert $failed 'Expected rejection'}
$root=Join-Path ([IO.Path]::GetTempPath()) ('dynamicbar-files-'+[guid]::NewGuid())
[IO.Directory]::CreateDirectory($root) | Out-Null
try {
    $source=Join-Path $root ('original [1] '+[char]0xe1+'.txt')
    [IO.File]::WriteAllText($source,'keep this original')
    $hash=(Get-FileHash -LiteralPath $source).Hash
    $zip=Join-Path $root 'result.zip'
    $state=[hashtable]::Synchronized(@{Cancel=$false;Bytes=0L;Total=0L})
    Invoke-FileAction $source $zip Zip $state | Out-Null
    Assert ([IO.File]::Exists($zip)) 'ZIP was not created'
    $archive=[IO.Compression.ZipFile]::OpenRead($zip)
    try {
        Assert ($archive.Entries.Count -eq 1) 'Wrong ZIP entry count'
        Assert ($archive.Entries[0].FullName -ceq [IO.Path]::GetFileName($source)) 'ZIP name changed or leaks full path'
        $reader=[IO.StreamReader]::new($archive.Entries[0].Open())
        try {Assert ($reader.ReadToEnd() -ceq 'keep this original') 'ZIP content changed'} finally {$reader.Dispose()}
    } finally {$archive.Dispose()}
    Assert ((Get-FileHash -LiteralPath $source).Hash -eq $hash) 'Original changed'
    $zipHash=(Get-FileHash -LiteralPath $zip).Hash
    Reject {Invoke-FileAction $source $zip Zip $state}
    Assert ((Get-FileHash -LiteralPath $zip).Hash -eq $zipHash) 'Existing ZIP overwritten'
    Reject {Invoke-FileAction $source $source Zip $state}
    Reject {Invoke-FileAction $root (Join-Path $root 'folder.zip') Zip $state}
    Reject {Invoke-FileAction (Join-Path $root 'missing.txt') (Join-Path $root 'missing.zip') Zip $state}
    Reject {Invoke-FileAction $source (Join-Path $root 'wrong.png') Zip $state}
    $state.Cancel=$true
    $cancelled=Join-Path $root 'cancelled.zip'
    Reject {Invoke-FileAction $source $cancelled Zip $state}
    Assert (![IO.File]::Exists($cancelled)) 'Cancelled operation left result'
    $state.Cancel=$false
    $png=Join-Path $root 'alpha.png'
    $bitmap=[Drawing.Bitmap]::new(4,3)
    try {$bitmap.SetPixel(0,0,[Drawing.Color]::Red);$bitmap.Save($png,[Drawing.Imaging.ImageFormat]::Png)} finally {$bitmap.Dispose()}
    $pngHash=(Get-FileHash -LiteralPath $png).Hash
    $jpeg=Join-Path $root 'flattened.jpg'
    Invoke-FileAction $png $jpeg Jpeg $state | Out-Null
    $image=[Drawing.Bitmap]::new($jpeg)
    try {Assert ($image.Width -eq 4 -and $image.Height -eq 3) 'Image dimensions changed';$pixel=$image.GetPixel(3,2);Assert ($pixel.R -gt 220 -and $pixel.G -gt 220 -and $pixel.B -gt 220) 'JPEG transparency must become white'} finally {$image.Dispose()}
    $converted=Join-Path $root 'converted.png'
    Invoke-FileAction $jpeg $converted Png $state | Out-Null
    Assert ([IO.File]::Exists($converted)) 'PNG conversion failed'
    Assert ((Get-FileHash -LiteralPath $png).Hash -eq $pngHash) 'Original PNG changed'
    $alphaCopy=Join-Path $root 'alpha-copy.png'
    Invoke-FileAction $png $alphaCopy Png $state | Out-Null
    $copy=[Drawing.Bitmap]::new($alphaCopy)
    try {Assert ($copy.GetPixel(3,2).A -eq 0) 'PNG transparency lost'} finally {$copy.Dispose()}
    Reject {Invoke-FileAction $source (Join-Path $root 'text.png') Png $state}
    $invalid=Join-Path $root 'broken.png';[IO.File]::WriteAllText($invalid,'not an image')
    Reject {Invoke-FileAction $invalid (Join-Path $root 'broken.jpg') Jpeg $state}
    Assert (!(Test-Path -LiteralPath (Join-Path $root 'broken.jpg'))) 'Failed conversion left result'
    $disguised=Join-Path $root 'disguised.png'
    $bmp=[Drawing.Bitmap]::new(2,2)
    try {$bmp.Save($disguised,[Drawing.Imaging.ImageFormat]::Bmp)} finally {$bmp.Dispose()}
    Reject {Invoke-FileAction $disguised (Join-Path $root 'disguised.jpg') Jpeg $state}
    Assert (@(Get-ChildItem -LiteralPath $root -Filter '*.partial').Count -eq 0) 'Temporary result leaked'
    $empty=Join-Path $root 'empty.txt';[IO.File]::WriteAllBytes($empty,[byte[]]@())
    $emptyZip=Join-Path $root 'empty.zip';Invoke-FileAction $empty $emptyZip Zip $state | Out-Null
    $archive=[IO.Compression.ZipFile]::OpenRead($emptyZip)
    try {Assert ($archive.Entries.Count -eq 1 -and $archive.Entries[0].Length -eq 0) 'Empty file ZIP failed'} finally {$archive.Dispose()}
    Write-Output "File tools: $script:checks checks passed with temporary files only."
} finally {
    Get-ChildItem -LiteralPath $root -File | Remove-Item -Force
    Remove-Item -LiteralPath $root
}
