# Keeps the phone notch helper running on Windows. Task Scheduler looks every minute and starts it if it is gone.
# Run:       powershell -ExecutionPolicy Bypass -File services\install-task.ps1
# Turn off:  Disable-ScheduledTask "Notch phone helper"
# Remove:    Unregister-ScheduledTask "Notch phone helper"
param([string]$Python)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$server = Join-Path $root "helper\server.py"
$name = "Notch phone helper"
if (-not (Test-Path (Join-Path $root "helper\phone_config.json"))) {
    throw "helper\phone_config.json is missing. Copy phone_config.example.json to that name and fill in home."
}

# the python that answers says where its windowless twin is, the Microsoft Store stand in never answers
if (-not $Python) {
    foreach ($try in @("py", "python", "python3")) {
        if (-not (Get-Command $try -ErrorAction SilentlyContinue)) { continue }
        $found = $null
        try { $found = & $try -c "import sys, pathlib; print(pathlib.Path(sys.base_prefix, 'python.exe') if sys.version_info >= (3, 9) else '')" } catch { }
        if ($found -and (Test-Path $found)) { $Python = $found; break }
    }
}
if (-not $Python) { throw "Python 3.9 or newer is needed. Get it at python.org, then run this again." }
$pyw = Join-Path (Split-Path -Parent $Python) "pythonw.exe"
if (-not (Test-Path $pyw)) { throw "pythonw.exe is not beside $Python" }
Push-Location (Join-Path $root "helper")
try { $port = & $Python -c "import conf; print(conf.PORT)" } finally { Pop-Location }

$action = New-ScheduledTaskAction -Execute $pyw -Argument "`"$server`"" -WorkingDirectory $root
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 1)
# IgnoreNew is the guard against a second copy, a zero time limit stops Windows ending it after 3 days
$settings = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero) `
    -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable
Register-ScheduledTask -TaskName $name -Action $action -Trigger $trigger -Settings $settings -Force `
    -Description "Serves the notch to the phone, and starts it again if it stops" | Out-Null
Start-ScheduledTask -TaskName $name
Write-Host "Task on. Open http://127.0.0.1:$port in a browser on this PC."
