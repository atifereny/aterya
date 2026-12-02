# Creates (or replaces) the elevated scheduled task `HWiNFOYenile` that Aterya runs to restart HWiNFO: it closes
# HWiNFO64.exe and starts it again through the existing `HWiNFO` task. Run this once from an elevated PowerShell:
#   powershell -ExecutionPolicy Bypass -File scripts\install-hwinfo-task.ps1
# The command runs through `conhost --headless`, so no console window flashes when the task runs.
$ErrorActionPreference = 'Stop'
$cmd = 'taskkill /f /im HWiNFO64.exe & ping -n 4 127.0.0.1 >nul & schtasks /run /tn HWiNFO'
$action = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless cmd.exe /c $cmd"
$principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -RunLevel Highest -LogonType Interactive
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Minutes 2)
Register-ScheduledTask -TaskName HWiNFOYenile -Action $action -Principal $principal -Settings $settings -Force | Out-Null
Write-Output 'HWiNFOYenile task installed (hidden console).'
