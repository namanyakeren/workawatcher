# Pasang agent Workawatcher di mesin POS.
# Jalankan dari folder yang berisi workawatcher-agent.exe:
#   powershell -ExecutionPolicy Bypass -File .\install.ps1 -DashboardUrl http://192.168.1.10:8787
param(
    [string]$DashboardUrl = "http://127.0.0.1:8787",
    [string]$InstallDir = "D:\KS\watcher"
)

$ErrorActionPreference = "Stop"
$src = Join-Path $PSScriptRoot "workawatcher-agent.exe"
if (-not (Test-Path $src)) {
    throw "workawatcher-agent.exe tidak ditemukan di $PSScriptRoot"
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item $src $InstallDir -Force

$exe = Join-Path $InstallDir "workawatcher-agent.exe"
$cfg = Join-Path $InstallDir "config.json"
if (-not (Test-Path $cfg)) {
    @{
        dashboard_url    = $DashboardUrl
        interval_minutes = 30
        window_start_hour = 9
        window_end_hour   = 22
        running           = $true
    } | ConvertTo-Json | Set-Content -Path $cfg -Encoding ASCII
}

# Autostart saat user login (POS biasanya memakai satu user tetap).
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
New-Item -Path $runKey -Force | Out-Null
Set-ItemProperty -Path $runKey -Name "WorkawatcherAgent" -Value ('"' + $exe + '"')

Start-Process -FilePath $exe
Write-Host "Terpasang di $InstallDir"
Write-Host "Status agent: http://127.0.0.1:47810 (atau double-click ikon tray)"
