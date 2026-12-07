$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
$source=[IO.File]::ReadAllText("$PSScriptRoot/../scripts/weather.ps1")
$tokens=$null;$parseErrors=$null
$ast=[Management.Automation.Language.Parser]::ParseInput($source,[ref]$tokens,[ref]$parseErrors)
if ($parseErrors.Count) {throw 'Weather setup contains parse errors'}
foreach ($name in @('Format-WeatherConfig','Set-Cities','Find-WeatherCity')) {
    $definition=$ast.Find({param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq $name},$true)
    if (!$definition) {throw "Missing function $name"}
    . ([scriptblock]::Create($definition.Extent.Text))
}
$script:checks=0;$script:requests=@();$script:busy=$false
function Assert($value,$message) {if (!$value) {throw $message};$script:checks++}
function Get-WeatherJson([string]$url) {$script:requests+=@($url);return $script:fixture}
$form=[Windows.Forms.Form]::new();$list=[Windows.Forms.ListBox]::new();$cityBox=[Windows.Forms.TextBox]::new()
$status=[pscustomobject]@{Text=''};$save=[pscustomobject]@{Enabled=$false};$search=[pscustomobject]@{Enabled=$true};$detectButton=[pscustomobject]@{Enabled=$true}
try {
    $script:fixture=[pscustomobject]@{success=$true;city='Temuco';region='Araucania';country='Chile';latitude=-38.74;longitude=-72.59}
    Find-WeatherCity $true
    Assert (!$script:busy -and $save.Enabled -and $cityBox.Enabled) 'Detection did not leave a confirmable suggestion'
    Assert ($list.Items.Count -eq 1 -and $list.SelectedItem.Label -match 'Temuco') 'IP suggestion missing'
    Assert ($status.Text -match 'Confirma') 'IP location was treated as certain'
    Assert ($script:requests.Count -eq 1 -and $script:requests[0] -like 'https://ipwho.is/*') 'Detection used an unexpected endpoint'
    $cityBox.Text='Temuco'
    $script:fixture=[pscustomobject]@{results=@(
        [pscustomobject]@{name='Temuco';admin1='Araucania';country='Chile';latitude=-38.74;longitude=-72.59},
        [pscustomobject]@{name='Other Temuco';admin1='Region';country='Other country';latitude=0;longitude=0}
    )}
    Find-WeatherCity $false
    Assert ($list.Items.Count -eq 2) 'Manual correction did not expose disambiguation choices'
    Assert ($script:requests[1] -match 'name=Temuco') 'Manual city query missing'
    $list.SelectedIndex=1
    Assert ($list.SelectedItem.Label -match 'Other country') 'User cannot choose a different result'
    Assert ((Format-WeatherConfig $true $list.SelectedItem) -match 'Other Temuco') 'Confirmed choice would save the wrong city'
    $script:fixture=[pscustomobject]@{results=@()}
    Find-WeatherCity $false
    Assert (!$save.Enabled -and !$script:busy) 'Empty results still allowed an invalid confirmation'
    Assert ($list.Items.Count -eq 0) 'Empty search retained a stale selection'
    Write-Output "Weather setup: $script:checks checks passed; synthetic IP/city responses, no network or profile writes."
} finally {$cityBox.Dispose();$list.Dispose();$form.Dispose()}
