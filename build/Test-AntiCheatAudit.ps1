<#
.SYNOPSIS
    Static Anti-Cheat Guardrail Audit for RustCoreWatch builds.
    1. Scans src\*.rs (excluding comments) for high-risk Win32/kernel APIs that trigger
       false positives in Riot Vanguard, Easy Anti-Cheat (EAC), BattlEye, EA Javelin,
       FACEIT, or ACE (e.g. process memory R/W, DLL injection, global hooks, WinRing0).
    2. Verifies runtime anti-cheat protections remain intact across tasks.rs,
       write_watch.rs, and game_profiles.rs.
#>
[CmdletBinding()]
param(
    [string]$ProjectRoot = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = "Stop"

Write-Host "`n[Anti-Cheat Audit] Running static anti-cheat guardrail audit..." -ForegroundColor Cyan

$srcDir = Join-Path $ProjectRoot "src"
if (-not (Test-Path -LiteralPath $srcDir)) {
    throw "Source directory not found: $srcDir"
}

$forbiddenApis = @(
    @{ Name = "WriteProcessMemory";   Reason = "remote memory write (triggers EAC/Vanguard/BattlEye)" },
    @{ Name = "ReadProcessMemory";    Reason = "remote memory read (triggers EAC/Vanguard/BattlEye)" },
    @{ Name = "CreateRemoteThread";   Reason = "remote thread injection (triggers all kernel anti-cheats)" },
    @{ Name = "VirtualAllocEx";       Reason = "remote memory allocation (triggers all kernel anti-cheats)" },
    @{ Name = "SetWindowsHookEx";     Reason = "global input/window hook (triggers anti-cheat hook checks)" },
    @{ Name = "SendInput";            Reason = "synthetic input injection (triggers macro/bot flags)" },
    @{ Name = "SeDebugPrivilege";     Reason = "debug privilege escalation (triggers kernel handle audits)" },
    @{ Name = "PROCESS_ALL_ACCESS";   Reason = "over-broad process handle access (use minimal query rights)" },
    @{ Name = "PROCESS_VM_WRITE";     Reason = "VM write handle flag (triggers anti-cheat handle stripping/flags)" },
    @{ Name = "WinRing0";             Reason = "vulnerable/blocked ring-0 driver reference (prefer PawnIO)" }
)

$failures = New-Object System.Collections.Generic.List[string]
$srcFiles = Get-ChildItem -LiteralPath $srcDir -Filter "*.rs" -File | Sort-Object Name

foreach ($file in $srcFiles) {
    $raw = Get-Content -LiteralPath $file.FullName -Raw
    # Strip block comments (/* ... */) and single-line comments (// ...) so doc-notes don't false-trigger.
    $codeOnly = [regex]::Replace($raw, '/\*[\s\S]*?\*/', '')
    $codeOnly = [regex]::Replace($codeOnly, '(?m)//.*$', '')

    foreach ($api in $forbiddenApis) {
        if ($codeOnly -match "\b$([regex]::Escape($api.Name))\b") {
            $failures.Add("$($file.Name): references forbidden symbol '$($api.Name)' ($($api.Reason))")
        }
    }
}

# Verify runtime anti-cheat guardrails are present
$guardrailChecks = @(
    @{ RelPath = "src\tasks.rs";         Patterns = @('"vgc"', '"easyanticheat"') },
    @{ RelPath = "src\write_watch.rs";   Patterns = @('"vgc.exe"', '"easyanticheat.exe"') },
    @{ RelPath = "src\game_profiles.rs"; Patterns = @('detect_active_anticheat', 'Anti-Cheat Safe Mode') }
)

foreach ($check in $guardrailChecks) {
    $full = Join-Path $ProjectRoot $check.RelPath
    if (-not (Test-Path -LiteralPath $full)) {
        $failures.Add("Missing required guardrail file: $($check.RelPath)")
        continue
    }
    $content = Get-Content -LiteralPath $full -Raw
    foreach ($pat in $check.Patterns) {
        if ($content -notmatch [regex]::Escape($pat)) {
            $failures.Add("$($check.RelPath): missing expected anti-cheat guardrail '$pat'")
        }
    }
}

if ($failures.Count -gt 0) {
    foreach ($fail in $failures) {
        Write-Host "  [FAIL] $fail" -ForegroundColor Red
    }
    throw "Anti-Cheat guardrail audit failed ($($failures.Count) issue(s))."
}

Write-Host ("  [OK] {0} Rust source file(s) clean — zero injection/memory-R/W/hook/WinRing0 APIs; runtime Safe Mode verified." -f $srcFiles.Count) -ForegroundColor Green
