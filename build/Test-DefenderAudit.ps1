<#
.SYNOPSIS
    Mandatory Windows Defender & behavioral-trigger audit for RustCoreWatch builds.
    1. Audits Rust & Inno Setup sources for known Defender ML false-positive triggers
       (hidden schtasks /Create persistence, Defender exclusion tampering, hidden Setup child spawns).
    2. Copies built artifacts into a temporary non-excluded %TEMP% folder so local dev folder
       exclusions (e.g. D:\GitHub) can never cause MpCmdRun to silently skip scanning.
    3. Runs Microsoft Defender MpCmdRun.exe (-ScanType 3 -DisableRemediation) on every artifact
       and fails immediately on any detection.
    4. Checks Windows Defender Operational Event Log (IDs 1116/1117/1121/1123) for alerts raised
       during the build window.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string[]]$Paths,
    [string]$ProjectRoot = (Split-Path -Parent $PSScriptRoot),
    [datetime]$Since = (Get-Date).AddMinutes(-15)
)

$ErrorActionPreference = "Stop"

Write-Host "`n[Defender Audit] Running Windows Defender & behavioral trigger audit..." -ForegroundColor Cyan

# 1. Static source guardrail check for known Defender Behavior:Win32/Persistence & Tampering triggers
$staticFailures = New-Object System.Collections.Generic.List[string]
$srcFiles = Get-ChildItem -LiteralPath (Join-Path $ProjectRoot "src") -Filter "*.rs" -File -ErrorAction SilentlyContinue
foreach ($f in $srcFiles) {
    $raw = Get-Content -LiteralPath $f.FullName -Raw
    if ($raw -match 'schtasks\.exe' -and $raw -match '"/Create"') {
        $staticFailures.Add("$($f.Name): invokes schtasks.exe /Create (triggers Behavior:Win32/Persistence.A!ml)")
    }
    if ($raw -match 'Add-MpPreference|Set-MpPreference|DisableRealtimeMonitoring') {
        $staticFailures.Add("$($f.Name): alters Windows Defender settings (triggers Behavior:Win32/DefenderTampering)")
    }
}
$issFile = Join-Path $ProjectRoot "build\RustCoreWatch.iss"
if (Test-Path -LiteralPath $issFile) {
    $issRaw = Get-Content -LiteralPath $issFile -Raw
    if ($issRaw -match 'Add-MpPreference|Set-MpPreference|ExclusionPath|ExclusionProcess') {
        $staticFailures.Add("build\RustCoreWatch.iss: alters Windows Defender exclusions (triggers DefenseEvasion)")
    }
    if ($issRaw -match 'Exec\s*\(\s*ExePath.*SW_HIDE') {
        $staticFailures.Add("build\RustCoreWatch.iss: hidden Exec(ExePath, ..., SW_HIDE) during Setup (triggers Persistence.A!ml)")
    }
}
if ($staticFailures.Count -gt 0) {
    foreach ($fail in $staticFailures) {
        Write-Host "  [FAIL] $fail" -ForegroundColor Red
    }
    throw "Windows Defender behavioral guardrail audit failed ($($staticFailures.Count) issue(s))."
}
Write-Host "  [OK] Static behavioral guardrails clean (no schtasks /Create, no Defender tampering, no hidden Setup exec)." -ForegroundColor Green

# 2. Live MpCmdRun scan on non-excluded temp copies so dev exclusions never silently skip scanning
$mp = Join-Path $env:ProgramFiles "Windows Defender\MpCmdRun.exe"
if (-not (Test-Path -LiteralPath $mp)) {
    Write-Warning "MpCmdRun.exe not found at $mp — skipping live signature scan."
    return
}

$auditDir = Join-Path $env:TEMP ("CoreWatch-DefenderAudit-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Path $auditDir -Force | Out-Null

$scannedCount = 0
$skippedCount = 0
$threatHits   = New-Object System.Collections.Generic.List[string]

try {
    foreach ($orig in $Paths) {
        if (-not (Test-Path -LiteralPath $orig)) { continue }
        $item = Get-Item -LiteralPath $orig
        $dest = Join-Path $auditDir $item.Name
        if ($item.PSIsContainer) {
            Copy-Item -LiteralPath $item.FullName -Destination $dest -Recurse -Force
        } else {
            Copy-Item -LiteralPath $item.FullName -Destination $dest -Force
        }

        $out = (& $mp -Scan -ScanType 3 -DisableRemediation -File $dest 2>&1 | Out-String)
        $code = $LASTEXITCODE
        $scannedCount++

        if ($code -eq 2 -or $out -match 'found \d+ threat|Threat\s*:') {
            $threatHits.Add("$($item.Name):`n$($out.Trim())")
            Write-Host "  [THREAT] $($item.Name) (exit $code)" -ForegroundColor Red
        } elseif ($out -match 'was skipped') {
            $skippedCount++
            Write-Host "  [WARN] $($item.Name) was skipped by Defender (check exclusions on $env:TEMP)" -ForegroundColor Yellow
        } elseif ($code -ne 0) {
            throw "MpCmdRun returned unexpected exit code $code scanning $($item.Name): $($out.Trim())"
        } else {
            Write-Host "  [OK] $($item.Name) — 0 threats detected (unexcluded scan)." -ForegroundColor Green
        }
    }
} finally {
    Remove-Item -LiteralPath $auditDir -Recurse -Force -ErrorAction SilentlyContinue
}

# 3. Check Defender Operational Event Log for alerts during this build window
$recentAlerts = @()
try {
    $recentAlerts = Get-WinEvent -FilterHashtable @{
        LogName   = 'Microsoft-Windows-Windows Defender/Operational'
        Id        = @(1116, 1117, 1121, 1123)
        StartTime = $Since
    } -ErrorAction SilentlyContinue | Where-Object {
        $_.Message -match 'RustCoreWatch|CoreWatch'
    }
} catch {}

if ($recentAlerts.Count -gt 0) {
    foreach ($ev in $recentAlerts) {
        $summary = ($ev.Message -replace '\r?\n', ' | ')
        if ($summary.Length -gt 280) { $summary = $summary.Substring(0, 280) + "..." }
        $threatHits.Add("Defender Event $($ev.Id) at $($ev.TimeCreated): $summary")
    }
}

if ($threatHits.Count -gt 0) {
    Write-Host "`nWindows Defender Audit FAILED:" -ForegroundColor Red
    foreach ($hit in $threatHits) {
        Write-Host $hit -ForegroundColor Red
    }
    Write-Host "`nSanctioned remediation:" -ForegroundColor Yellow
    Write-Host "  1. Sign release builds with .\build\Build-Beta.ps1 -SignRelease (Azure Artifact Signing / Authenticode)." -ForegroundColor Yellow
    Write-Host "  2. Submit false positives as Software Developer: https://www.microsoft.com/en-us/wdsi/filesubmission" -ForegroundColor Yellow
    throw "Windows Defender audit detected $($threatHits.Count) issue(s)."
}

if ($skippedCount -gt 0) {
    Write-Warning "Defender skipped $skippedCount of $scannedCount scanned artifact(s) due to local path exclusions."
} else {
    Write-Host "[Defender Audit] PASSED ($scannedCount artifact(s) scanned cleanly, 0 threats, 0 recent Defender events)." -ForegroundColor Green
}
