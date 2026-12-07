$ErrorActionPreference='Stop'
. "$PSScriptRoot/../scripts/weather.ps1" -Profile 'synthetic-only'
$script:checks=0
function Assert($value,$message) {if (!$value) {throw $message};$script:checks++}
function Reject($city) {$failed=$false;try {Format-WeatherConfig $true $city|Out-Null} catch {$failed=$true};Assert $failed 'Invalid location accepted'}
$city=[pscustomobject]@{Label='Temuco - Chile';Latitude=-38.7359;Longitude=-72.5900}
$text=Format-WeatherConfig $true $city
Assert ($text -eq "NUNVIWEATHER1`n1`nTemuco - Chile`n-38.74`n-72.59`n") 'Weather config not deterministic'
Assert ((Format-WeatherConfig $false $city) -match "NUNVIWEATHER1`n0`n") 'Disable choice lost'
$previous=[Threading.Thread]::CurrentThread.CurrentCulture
try {
 [Threading.Thread]::CurrentThread.CurrentCulture=[Globalization.CultureInfo]::GetCultureInfo('es-CL')
 Assert ((Format-WeatherConfig $true $city) -eq $text) 'Locale introduced comma coordinates'
} finally {[Threading.Thread]::CurrentThread.CurrentCulture=$previous}
Reject ([pscustomobject]@{Label='City';Latitude=[double]::NaN;Longitude=0})
Reject ([pscustomobject]@{Label='City';Latitude=0;Longitude=[double]::PositiveInfinity})
Reject ([pscustomobject]@{Label="City`nInjected";Latitude=0;Longitude=0})
Reject ([pscustomobject]@{Label='City';Latitude=91;Longitude=0})
Reject ([pscustomobject]@{Label='City';Latitude=$null;Longitude=0})
Reject ([pscustomobject]@{Label=('X'*101);Latitude=0;Longitude=0})
Write-Output "Weather config: $script:checks checks passed; synthetic locations only."
