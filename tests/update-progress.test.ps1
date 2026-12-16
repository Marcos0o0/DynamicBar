$ErrorActionPreference='Stop'
. "$PSScriptRoot/../updates/ui.ps1" -Mode Check -Source $PSCommandPath -CurrentVersion '0.4.28'
$checks=0
function Assert($value,$message) {if (!$value) {throw $message};$script:checks++}
$status=[pscustomobject]@{Text=''}
$progress=[pscustomobject]@{Style='Continuous';MarqueeAnimationSpeed=0;Value=100}
$versionLabel=[pscustomobject]@{Text='Version actual: 0.4.28 - Windows x64'}
$check=[pscustomobject]@{Enabled=$true}
$action=[pscustomobject]@{Text='Actualizar y reiniciar';Enabled=$true}
$keyBox=[pscustomobject]@{Enabled=$true}
$close=[pscustomobject]@{Text='Cerrar'}
$script:release=[pscustomobject]@{version='0.4.29'}
Set-Busy $true
Assert (!$action.Enabled -and $close.Text -eq 'Cancelar') 'A busy action must prevent double updates and retain cancellation'
Set-UpdateStage 'Comprobando la nueva app...'
Assert ($progress.Style -eq 'Marquee') 'Validation must not remain at a misleading 100 percent'
Assert ($progress.MarqueeAnimationSpeed -gt 0) 'Validation indicator did not start'
Set-UpdateStage 'Descargando...' $false
Assert ($progress.Style -eq 'Continuous') 'Downloads must retain determinate progress'
Set-UpdateFailure 'Error sintetico'
Set-Busy $false
Assert ($progress.Value -eq 0 -and $progress.Style -eq 'Continuous') 'A failed action retained completed progress'
Assert ($status.Text -ceq 'Error sintetico') 'Failure detail was lost'
Assert ($action.Enabled -and $action.Text -eq 'Reintentar actualizacion') 'A verified release cannot be retried'
Set-Busy $true
Assert ($action.Text -eq 'Actualizar y reiniciar') 'Retry did not restore the running action label'
Set-DisplayedVersion '0.4.29'
$script:installed=$true
Complete-UpdateAction $null
Assert ($versionLabel.Text -match '0.4.29') 'Completion retains the old version label'
Assert ($progress.Value -eq 100) 'Only a completed install should show completed progress'
Assert (!$action.Enabled -and !$check.Enabled -and $close.Text -eq 'Listo') 'Completed update should expose a clear closing action'
$progress=[Windows.Forms.ProgressBar]::new()
try {
 Set-UpdateStage 'Comprobando control nativo'
 Assert ($progress.Style -eq [Windows.Forms.ProgressBarStyle]::Marquee) 'The real WinForms progress bar rejected indeterminate mode'
 Set-UpdateStage 'Descargando' $false
 Assert ($progress.Style -eq [Windows.Forms.ProgressBarStyle]::Continuous) 'The real progress bar did not return to determinate mode'
 Assert (!$progress.Visible -or $progress.Parent -eq $null) 'Hidden fixture unexpectedly acquired a parent window'
} finally {$progress.Dispose()}
Write-Output "Update progress: $checks checks passed; synthetic controls only, no windows or installed app changes."
