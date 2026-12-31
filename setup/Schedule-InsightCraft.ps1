# Registers only when explicitly invoked by the user. No credentials or elevation.
[CmdletBinding(SupportsShouldProcess=$true)]
param(
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9 _-]{1,60}$')][string]$Name,
    [Parameter(Mandatory)][string]$Plan,
    [Parameter(Mandatory)][string]$Program,
    [ValidatePattern('^(?:[01][0-9]|2[0-3]):[0-5][0-9]$')][string]$At = '08:00'
)
$ErrorActionPreference = 'Stop'
function Get-InsightCraftTaskFile([string]$Path,[string]$Extension) {
    $file = Get-Item -LiteralPath $Path
    if ($file.PSIsContainer -or $file.Extension -ne $Extension -or $file.FullName -notmatch '^[A-Za-z]:\\' -or
        $file.FullName.Contains('"') -or [System.IO.DriveInfo]::new($file.PSDrive.Root).DriveType -eq 'Network') {
        throw 'Expected a local file.'
    }
    return $file.FullName
}
$exe = Get-InsightCraftTaskFile $Program '.exe'
$json = Get-InsightCraftTaskFile $Plan '.json'
if ([IO.Path]::GetFileName($exe) -ne 'InsightCraft.exe') { throw 'Choose InsightCraft.exe' }
$taskName = "InsightCraft - $Name"
if ($PSCmdlet.ShouldProcess($taskName, "Run daily at $At")) {
    $job = New-ScheduledTaskAction -Execute $exe -Argument ('--job "' + $json + '" --notify')
    $trigger = New-ScheduledTaskTrigger -Daily -At ([datetime]::Today.Add([timespan]::ParseExact($At,'hh\:mm',$null)))
    $account = [Security.Principal.WindowsIdentity]::GetCurrent().Name
    $principal = New-ScheduledTaskPrincipal -UserId $account -LogonType Interactive -RunLevel Limited
    $settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -StartWhenAvailable
    Register-ScheduledTask -TaskName $taskName -Action $job -Trigger $trigger -Settings $settings -Principal $principal
}
