# Run as the intended user, in a non-elevated PowerShell after build-all.ps1.
$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if (([Security.Principal.WindowsPrincipal]::new($identity)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run setup-calendar.ps1 from a non-elevated PowerShell as the intended user.'
}
$root = Split-Path $PSScriptRoot
foreach ($name in @('calendar-backend','calendar-sync')) {
    if (!(Test-Path "$root\tools\calendar\$name\target\release\$name.exe" -PathType Leaf)) {
        throw "Missing $name.exe. Run scripts\build-calendar.ps1 first."
    }
}
$oldSync = Get-ScheduledTask -TaskName 'WinRust-CalendarSync' -ErrorAction SilentlyContinue
$syncWasDisabled = $oldSync -and $oldSync.State -eq 'Disabled'
foreach ($name in @('WinRust-CalendarBroker','WinRust-CalendarSync')) {
    $task = Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
    if ($task -and $task.State -eq 'Running') { throw "$name is busy. Close Calendar settings and retry when the task finishes." }
}
$dir = Join-Path $env:LOCALAPPDATA 'WinRust\calendar-bin'
$profileDir = Join-Path $env:APPDATA 'WinRust'
New-Item -ItemType Directory -Force $dir, $profileDir | Out-Null
foreach ($name in @('calendar-backend','calendar-sync')) {
    Copy-Item "$root\tools\calendar\$name\target\release\$name.exe" "$dir\$name.exe" -Force
}
$idFile = Join-Path $profileDir 'calendar-broker-id.txt'
if (!(Test-Path $idFile)) { [IO.File]::WriteAllText($idFile, [Guid]::NewGuid().ToString('N')) }
$user = $identity.Name
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
$exe = Join-Path $dir 'calendar-backend.exe'
$broker = New-ScheduledTaskAction -Execute $exe -Argument '--broker'
$sync = New-ScheduledTaskAction -Execute $exe -Argument '--sync'
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes 15)
Register-ScheduledTask -TaskName 'WinRust-CalendarBroker' -Action $broker -Principal $principal -Settings $settings -Force | Out-Null
Register-ScheduledTask -TaskName 'WinRust-CalendarSync' -Action $sync -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
if ($syncWasDisabled) { Disable-ScheduledTask -TaskName 'WinRust-CalendarSync' | Out-Null }
Write-Host 'Calendar tasks registered. Open Calendar > Manage to add an account.'
