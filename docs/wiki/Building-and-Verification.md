# Building, Signing & Verification

This guide covers building **RustCoreWatch** from source, running automated quality/Defender checks, and verifying official releases.

---

## Prerequisites

- **Windows 10 / 11 (x64)** with Microsoft Edge WebView2 Evergreen Runtime (preinstalled on Windows 11)
- **Rust MSVC toolchain** (`rustup`) + **Visual Studio C++ Build Tools** (*Desktop development with C++*)
- *Optional:* **PawnIO signed driver** (`winget install namazso.PawnIO`) for Ryzen/Intel CPU die temperatures and SMBus DRAM RGB control (requires Administrator)

---

## All-in-One Beta & Release Pipeline (`Build-Beta.ps1`)

The automated build script runs the full 8-step verification and packaging pipeline: [Test-AntiCheatAudit.ps1](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/blob/main/build/Test-AntiCheatAudit.ps1), `rustfmt --edition 2024 --check`, bundled UI JavaScript syntax checks (`node --check` when available), RustSec (`cargo audit`), Clippy (`-D warnings`), Rust unit tests, Release compilation, live GUI smoke tests (`default`, `--narrow`, `--maximized`), Portable ZIP packaging, Inno Setup installer compilation, SHA-256 checksums, and [Test-DefenderAudit.ps1](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/blob/main/build/Test-DefenderAudit.ps1):

```powershell
# Run all audits, tests, Release build, smoke tests, Portable ZIP, Installer & Defender Audit
.\build\Build-Beta.ps1

# Build Release .exe + Portable ZIP + audits/smoke tests (skips Inno Setup)
.\build\Build-Beta.ps1 -SkipInstaller

# Bump version (beta | patch | minor | major) across Cargo.toml, Cargo.lock & tauri.conf.json
.\build\Build-Beta.ps1 -Bump beta

# Optional skip switches for fast local iteration:
# -SkipRustSec  -SkipSmokeTests  -SkipTests  -SkipDefenderAudit
```

Unsigned local builds write to `dist/dev/`:
- `dist\dev\RustCoreWatch-<version>-Portable.zip`
- `dist\dev\RustCoreWatch-<version>-Setup.exe` (when Inno Setup 6.7+ is installed)
- `dist\dev\RustCoreWatch-<version>-SHA256SUMS.txt`

### Signed Releases

Configure Windows SDK SignTool with `RUSTCOREWATCH_SIGNTOOL` and either `RUSTCOREWATCH_SIGNING_THUMBPRINT` or Artifact Signing (`RUSTCOREWATCH_SIGNING_DLIB` and `RUSTCOREWATCH_SIGNING_METADATA`). Expected publisher: `CoreWatch` (`CN=2295FD1F-8FD6-46D0-88DD-4673418EBBBD`).

```powershell
.\build\Sign-ReleaseFile.ps1 -CheckConfiguration
.\build\Build-Beta.ps1 -SignRelease
```

Add `-UpdateWinGet` to sync `manifests/winget/` from the signed installer and checksum.

---

## Manual Release & Development Commands

```powershell
# 1. Build optimized Release binaries (locked dependencies)
cargo build --locked --release --bins

# 2. Optional legacy sensor helper (skip for Riot Vanguard/EAC games; prefer PawnIO)
.\prepare-sensors.ps1 -Release

# 3. Launch RustCoreWatch (native GUI subsystem — zero console window)
.\target\release\RustCoreWatch.exe

# 4. Optional: run the headless fleet agent on remote PCs / servers
cargo build --release --bin corewatch-agent --features fleet-agent
.\target\release\corewatch-agent.exe --bind 0.0.0.0 --port 9177 --token my-secret
```

### Development Checks & CLI Utilities

```powershell
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --locked

# CLI verification utilities
.\target\release\RustCoreWatch.exe --smoke-test | Out-Host
.\target\release\RustCoreWatch.exe --smoke-test --narrow | Out-Host
.\target\release\RustCoreWatch.exe --rgb-test "#00b4ff" | Out-Host
.\target\release\RustCoreWatch.exe --snapshot | Out-Host
.\target\release\RustCoreWatch.exe --diagnostics 24 | Out-Host
```

> [!TIP]
> **Low-Memory Mode** can be enabled in **Settings → General** (or during Setup) to disable Chromium's WebView2 GPU compositor process, cutting committed RAM by ~58% (~177 MB Private RAM vs. ~334 MB with GPU acceleration enabled).

---

## Verifying Downloaded Releases (SHA-256 & Authenticode)

Compare the SHA-256 digest of any downloaded installer or portable ZIP against `RustCoreWatch-<version>-SHA256SUMS.txt` in [GitHub Releases](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases) (automatically built from clean public source by [`.github/workflows/release.yml`](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/blob/main/.github/workflows/release.yml) and audited by [`Test-AntiCheatAudit.ps1`](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/blob/main/build/Test-AntiCheatAudit.ps1) + [`Test-DefenderAudit.ps1`](https://github.com/jonathan820612/RustCoreWatch-Host-Engine/blob/main/build/Test-DefenderAudit.ps1)):

```powershell
Get-FileHash -LiteralPath '.\RustCoreWatch-<version>-Setup.exe' -Algorithm SHA256
Get-AuthenticodeSignature -LiteralPath '.\RustCoreWatch-<version>-Setup.exe' |
    Format-List Status, SignerCertificate
```
