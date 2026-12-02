<div align="center">

<img src="ui/icon.png" alt="RustCoreWatch Logo" width="88" />

# RustCoreWatch

**Native Windows 10/11 telemetry dashboard, thermal & fan control lab, standalone hardware RGB studio, always-on-top Micro-HUD, automation scenes, remote fleet monitor, plugin SDK, diagnostics lab, and developer workbench.**

Built in **native Rust**, **Tauri v2**, **WebView2**, and direct **Win32 / PawnIO SMN+MSR+SMBus / USB HID / NVML / NVAPI / SCM / Crypt32 / IP Helper / WinHTTP / DPAPI** APIs — zero PowerShell host required, zero background console window.

[![Latest Release](https://img.shields.io/github/v/release/jonathan820612/CoreWatch-Host-Engine?include_prereleases&style=flat-square&color=3b82f6)](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases)
[![Engine](https://img.shields.io/badge/Engine-Rust%20%2B%20Tauri%20v2-DEA584?style=flat-square)](Cargo.toml)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D6?style=flat-square)](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases)
[![Support RustCoreWatch on Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20the%20developer-FF6433?style=flat-square&logo=kofi&logoColor=white)](https://ko-fi.com/rustcorewatch)

<br />

![RustCoreWatch Live Dashboard](images/dashboard-cover.jpg)

</div>

> [!IMPORTANT]
> **RustCoreWatch is the active flagship edition.**
> The original PowerShell + WinForms edition reached **End-of-Life at [`v0.9.3`](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases/tag/v0.9.3)** and is archived under [`legacy-powershell/`](legacy-powershell/) in **maintenance mode (bug fixes only — no new features)**.

---

Hello and thanks for checking out my project! My name is Jonathan.
RustCoreWatch started out from years of writing PowerShell scripts for work and home and wanting to turn them into something more original, organized, user-friendly, and packed with visual polish.
RustCoreWatch is built to be **modular**: you can pick exactly which modules you want during installation, hide anything you don't need later, or extend it with your own scripts via the built-in Plugin SDK.
If you give RustCoreWatch a try, please be brutally honest and report anything that is broken — I fix issues quickly and welcome feedback from every kind of user.

If RustCoreWatch helps you, please consider supporting its development with an optional tip on [Ko-fi](https://ko-fi.com/rustcorewatch). Thank you for using the app and helping me keep it going.

---

## Download & Install

- **Windows 10 / 11 Installer (Recommended)**: Download the latest `RustCoreWatch-*-Setup.exe` from [**GitHub Releases**](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases/latest) (modular dark/light Windows 11 installer — pick only the modules you want).
- **Portable ZIP**: Download `RustCoreWatch-*-Portable.zip` from [**GitHub Releases**](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases/latest) — unzip and run `RustCoreWatch.exe` directly.
- **WinGet** *(pending `microsoft/winget-pkgs` PR merge; also works locally with `winget install --manifest .\manifests\winget\`)*:
  ```powershell
  winget install rustcorewatch
  ```

### Security, Windows SmartScreen & Verification
Download from [GitHub Releases](https://github.com/jonathan820612/CoreWatch-Host-Engine/releases). In PowerShell, substitute the filename from the release you downloaded and compare its SHA-256 digest with the corresponding entry in that release's `RustCoreWatch-<version>-SHA256SUMS.txt`.
```powershell
Get-FileHash -LiteralPath '.\RustCoreWatch-<version>-Setup.exe' -Algorithm SHA256
Get-AuthenticodeSignature -LiteralPath '.\RustCoreWatch-<version>-Setup.exe' |
    Format-List Status, SignerCertificate
```

For a release described as signed, verify that the signature status is `Valid` and the publisher is `CoreWatch` (Microsoft Partner Center identity `CoreWatch.RustCoreWatch`, `CN=2295FD1F-8FD6-46D0-88DD-4673418EBBBD`). If the hash differs or the expected signature fails verification, stop before running the file. If SmartScreen warns you, review the download source, hash, and signature status before deciding whether to proceed.

[Windows CI results](https://github.com/jonathan820612/CoreWatch-Host-Engine/actions/workflows/windows.yml) show the desktop tests and JavaScript syntax checks. See the [security policy](SECURITY.md) for private reporting and links to verification and security review guidance.

---

## Highlights in RustCoreWatch v2.0

- **Hybrid Native Hardware Sensor & Thermal Engine**: Direct Rust AMD Ryzen SMN (`Tctl/Tdie`, CCD, RAPL) and Intel Core MSR/RAPL CPU telemetry (synchronized with `Global\Access_PCI`), direct NVML GPU telemetry & fan control, native Win32 USB HID AIO drivers (**NZXT Kraken**, **Aquacomputer**, **Corsair**), and the proven optional **LibreHardwareMonitor** helper for full motherboard SuperIO fan header PWM control and NVMe/SATA SMART drive temperatures.
- **Always-On-Top Micro-HUD (`🖥️ HUD`)**: Toggle a compact, draggable, frameless overlay from the header bar or `Ctrl+K` with live CPU, GPU, RAM, and Network telemetry, Win32 opacity cycling (`92% / 76% / 58% / 100%`), compact strip / vertical card toggle, and click-through lock mode.
- **Unified Automation Scenes**: Chain **Power Plan + Thermal Cooling Preset + RGB Studio Mode + Micro-HUD + Alert Mute** into 1-click Scenes (*Focus Workstation*, *Gaming Overdrive*, *Silent Night*, *Max Benchmark*, plus custom scenes) with automatic process-launch/exit triggers.
- **Remote Fleet / Homelab Companion Agent (`corewatch-agent.exe`)**: Lightweight headless Rust HTTP telemetry daemon (`--port 9177`, Bearer token auth) feeding live CPU, RAM, Disk, Network RX/TX, and Top Processes into the Homelab & Remote Fleet Monitor.
- **SHA-256 Verified Auto-Updater & WinGet Manifests**: 1-click in-app update download, cryptographic `SHA-256` verification against `SHA256SUMS.txt`, and ready-to-submit WinGet 1.6 manifests under [`manifests/winget/`](manifests/winget/).
- **Custom Plugins & Extension SDK**: Add your own custom telemetry cards and automation scripts in any language without recompiling RustCoreWatch (see below).
- **Refined Desktop Polish**: Native Windows `.exe`/`.lnk` program icons in **Startup Apps** and **Tasks & Ports → Processes**, installed-app detection + **1-click Launch** in **App Installer**, and full-height **vertically resizable** tables and cards across all modules.

---

## Custom Plugins & Extension SDK

Want to add your own dashboard cards, homelab checks, UPS monitors, smart-home widgets, or custom scripts to **RustCoreWatch** without touching Rust code or rebuilding the app?

RustCoreWatch includes a built-in **Plugins & Extension SDK** (`🧩 Plugins & SDK` in the System menu):

1. **Drop-In Folder**: Place a subfolder containing a `plugin.json` manifest and your script/executable (PowerShell, Python, Node.js, Go, Rust `.exe`, etc.) in:
   ```text
   %LOCALAPPDATA%\com.corewatch.rust.dashboard\plugins\<plugin-id>\
   ```
2. **Live Telemetry Input (`stdin`)**: When executed, RustCoreWatch pipes live system telemetry (hostname, CPU %, RAM %, CPU/GPU temps) to your plugin's `stdin` as JSON.
3. **Structured Metric Cards (`stdout`)**: Your plugin prints a simple JSON object (`summary`, `status`, and `metrics` key/value/badge cards) to `stdout`, and RustCoreWatch renders it natively inside the app (with a 10-second execution timeout).
4. **1-Click Starter Template**: Click **+ Create Starter Plugin** inside **🧩 Plugins & SDK** to generate a working `hello-corewatch` example immediately.

> [!TIP]
> Ready to build your first plugin? Read the full manifest schema, JSON I/O contract, security guidelines, and PowerShell/Python examples in the **[RustCoreWatch Plugin SDK Guide](docs/PLUGIN-SDK.md)**.

---

NOTE: There is an easy to use exe installer as well!

## Quick Start & Building RustCoreWatch

### Prerequisites
- **Windows 10 / 11 (x64)** with Microsoft Edge WebView2 Evergreen Runtime (preinstalled on Windows 11)
- **Rust MSVC toolchain** (`rustup`) + **Visual Studio C++ Build Tools** (*Desktop development with C++*)
- Optional: **PawnIO signed driver** (`winget install namazso.PawnIO`) for Ryzen/Intel CPU die temperatures and SMBus DRAM RGB control (requires Administrator)

### Build Modular Installer, Companion Agent & Portable Package

```powershell
# Runs Clippy + unit tests + optimized Release build of RustCoreWatch.exe & corewatch-agent.exe,
# stages the hardware sensor helper, renders high-DPI Light/Dark wizard artwork, syncs WinGet manifests, and compiles:
#   - dist\RustCoreWatch-<version>-Setup.exe     (Modular Windows 11 Dark/Light Installer)
#   - dist\RustCoreWatch-<version>-Portable.zip  (Self-contained portable package + corewatch-agent.exe)
#   - dist\RustCoreWatch-<version>-SHA256SUMS.txt
.\build\Build-Beta.ps1
.\build\Build-Beta.ps1 -Bump patch   # Bump version (beta|patch|minor|major) across Cargo.toml, Cargo.lock & tauri.conf.json
```

Unsigned local builds write to `dist/dev`. For a signed release, configure Windows SDK SignTool with `RUSTCOREWATCH_SIGNTOOL` and either a public certificate thumbprint (`RUSTCOREWATCH_SIGNING_THUMBPRINT`) or Artifact Signing (`RUSTCOREWATCH_SIGNING_DLIB` and `RUSTCOREWATCH_SIGNING_METADATA`). The expected certificate publisher is `CoreWatch` (or Microsoft Partner Center `CN=2295FD1F-8FD6-46D0-88DD-4673418EBBBD`).

```powershell
.\build\Sign-ReleaseFile.ps1 -CheckConfiguration
.\build\Build-Beta.ps1 -SignRelease
```

Add `-UpdateWinGet` to update the local manifests from the signed installer and its checksum.

### Build & Launch Optimized Release (`RustCoreWatch.exe` & `corewatch-agent.exe`)

```powershell
# 1. Build optimized Release binaries (locked dependencies)
cargo build --locked --release --bins

# 2. Optional: stage the hardware sensor helper for full motherboard SuperIO fan control & NVMe/SATA SMART temps
.\prepare-sensors.ps1 -Release

# 3. Launch RustCoreWatch (native GUI subsystem — zero console window)
.\target\release\RustCoreWatch.exe

# 4. Optional: run the lightweight headless fleet agent on remote PCs / servers
.\target\release\corewatch-agent.exe --bind 0.0.0.0 --port 9177 --token my-secret
```

> [!TIP]
> **Low-Memory Mode** can be enabled in **Settings → General** (or during Setup) to disable Chromium's WebView2 GPU compositor process, cutting committed RAM by ~58% (~177 MB Private RAM vs. ~334 MB with GPU acceleration enabled).

### Development Build & Verification

```powershell
.\prepare-sensors.ps1
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --locked

# CLI verification utilities (print cleanly in terminals):
.\target\release\RustCoreWatch.exe --smoke-test | Out-Host
.\target\release\RustCoreWatch.exe --smoke-test --narrow | Out-Host
.\target\release\RustCoreWatch.exe --rgb-test "#00b4ff" | Out-Host
.\target\release\RustCoreWatch.exe --snapshot | Out-Host
.\target\release\RustCoreWatch.exe --diagnostics 24 | Out-Host
```

---

## Key Features (Dashboard + 25 Native Rust Modules + Plugins SDK + Micro-HUD + Floating Disk Partitioner)

### Live Telemetry Dashboard (`📟 Dashboard`)
- **Hardware Metrics**: Real-time CPU load, boost clock, thermal/power throttle badge, 20s inline SVG sparklines, L1/L2/L3 Cache Matrix (including AMD 3D V-Cache), GPU load/power/temp/VRAM, RAM & Pagefile commitment, and live Top Resource Consumer inspector.
- **System Identity & Infrastructure**: Click-to-copy Hostname & Domain/Workgroup, Windows edition & UBR, genuine OS **Pending Reboot** registry detection, smart MSI/MSIX PowerShell 7 version/update tracker, inline Java runtime dropdown, Windows Telemetry toggle, 1-click Admin/User relaunch, last BSOD/KP-41 crash jump, Motherboard/BIOS, inline Power Plan dropdown, Uptime, Audio devices, and multi-monitor Display controls (**Identify**, inline **Refresh Rate** / **DPI Scale** / **Orientation** dropdowns, **HDR**, **Night Light** + warmth slider).
- **Network Profile, Storage & Live System Console**: Live IPv4/CIDR/Gateway/External IPv4, click-to-copy active MAC address, WLAN SSID, Firewall & Tamper-aware Windows Defender status pills (`🔒`), DNS preset switcher, ARP gateway reachability, Cloudflare speed/jitter/loss test, live dual-direction RX/TX throughput sparkline, Storage volumes with SMART health/wear/temp/I/O, 1-click **Disk Map** jump, floating **Disk Partitioner**, and a **Log Profile Console** with a **Live System Console Mode** toggle (streaming Windows Event Logs, process launches/exits, SCM service transitions & volume mounts in real time).
- **Modern Shell & Personalization**:
  - **4-Step First-Launch Setup Wizard**: Live-preview onboarding for Themes/Colors, Dashboard Layout, Telemetry, Admin vs. Standard User Launch Mode, and visible Tabs (plus 1-click legacy PowerShell import).
  - **Admin vs. Standard User Launch Mode**: Selectable in Setup and Settings → General with automatic elevated Task Scheduler logon sync (`RustCoreWatch_AutoStart`) and 1-click restart in either privilege mode.
  - **Console-Free Native Launch & Single-Instance Guard**: Launches cleanly with `#![windows_subsystem = "windows"]` and restores/focuses any existing (or tray-hidden) window on relaunch.
  - **Vertical-Only Card & Table Resizing**, **`⌘ Ctrl+K` Command Palette (55+ Actions)**, **4-Size Font Scaling**, **Theme Studio 2.0**, **Movable Telemetry Dock 2.0**, **3-State Window Lock**, **Always on Top (`📌`)**, and **Tray Watchdog**.

### 🌡️ Thermal & Cooling Lab (System Temps, AIO/Pump, Fan Control & Bearing Health)
- **Full-System Telemetry**: Live CPU package/CCD/cores, GPU Core/Hot Spot/VRAM Junction, Motherboard VRM/PCH/System, AIO Liquid/Coolant & Flow Rate, NVMe/SATA SMART drives, and DDR DIMM temperatures with session Min/Max, sparklines, and per-sensor/header hide controls.
- **Fan & AIO Pump Control**: Hardware **Auto (BIOS)**, **Manual PWM sliders**, interactive **Custom Temp-to-PWM Curves** with hysteresis, Quick Cooling Presets (*Silent / Balanced / Performance / Max 100%*), enforced **35% AIO Pump safety floor**, and automatic restore-to-Auto on app exit.
- **Mechanical & Hydraulic Failure Diagnostics**: Automated detection for **Stalled / 0-RPM Fans** (excluding GPU 0-dB idle mode), **Bearing Drag / End-of-Life RPM Deficit** (compared against learned persistent RPM-vs-PWM baselines), **Bearing Wobble / Tachometer Jitter**, **AIO Pump Cavitation / Low-RPM / Heat-Soak Delta**, **Unresponsive PWM Headers**, false-positive **Silence** controls, and a 1-click **Fan & Pump Health Stress Check**.

### 🌈 RGB Lighting Studio (RustCoreWatch Exclusive — Zero OpenRGB Required)
Standalone native Rust hardware lighting engine with parallel bus discovery, auto-restore on launch, per-device pin/override, Smart Alert critical-flash pulses, live CPU/GPU thermal reactive gradients, System Profile/Scene auto-sync, and a **Hardware Diagnostics & Live Readback** drawer:
- **Direct Win32 USB HID (`src/rgb_hid.rs`)**: Gigabyte RGB Fusion 2.0 motherboards & ARGB headers (ITE IT5702/IT5711/IT8297 with GRB calibration) and Razer Chroma keyboards & mice (91-byte extended matrix HID with safe `NOSTORE` streaming).
- **Direct NVIDIA NVAPI I2C (`src/rgb_nvapi.rs`)**: ASUS Aura / ENE 6K582 RTX GPUs directly via `nvapi64.dll` I2C port 1.
- **Direct PawnIO SMBus DRAM (`src/rgb_smbus.rs`)**: Corsair Vengeance/Dominator/DDR5 and G.Skill/TeamGroup ENE Aura RAM via signed PawnIO SMBus modules (Administrator).
- **Windows 11 Dynamic Lighting (`LampArray`)** + optional collapsed OpenRGB SDK bridge (`127.0.0.1:6742`).

### Top-Level Management & Diagnostic Suites
- **📡 Network Manager**: Native `GetIpForwardTable2` / `GetIpNetTable2` routes & ARP tables with OUI vendor hints, static IP/DHCP/DNS provisioning, adapter controls, Ping (with TTL), parallel reverse-DNS Traceroute, structured DNS lookup (`A`/`AAAA`/`MX`/`TXT`/`SRV`/`ANY`), and TCP Port Checker.
- **🧭 Tasks & Ports**: Native Win32 SCM service enumeration (~15 ms), live process CPU/RAM/handles with native program icons, TCP/UDP sockets with port service hints, PID cross-linking, and sortable columns.
- **🩺 UltimaDiagX 2.0**: Parallel 10-channel Event Log scan, **8-Subsystem Health Matrix**, **8 automated Root-Cause Findings**, **45+ Event ID & 40+ Stop Code / NTSTATUS / HRESULT KB** with `ntdll.dll` fallback, pure-Rust **BSOD `.dmp` header parser**, 24-bucket timeline histogram, `±5m Nearby` correlation filter, and epoch-aware Mark Solved persistence.

### Grouped Module Suites (`💻 Dev & Work ▾`, `🛡️ Ops & Guard ▾`, `🧰 System ▾`)
- **💻 Dev & Work**: **GitHub Manager** (parallel scan, ahead/behind, `Pull All`, native WinHTTP releases), **Jira Manager** (DPAPI-encrypted tokens, WinHTTP REST v3/v2, JQL presets, live Issue Inspector & Status Transitions), **WSL Manager** (`vmmem` RAM, VHDX sizes, Explorer `\\wsl.localhost`, WSL 1↔2, non-destructive 12-key `.wslconfig` merge), **Docker & Dev Services** (containers, images, native SCM dev services), **SSH & Certificates** (`~/.ssh/config` + `ProxyJump` + ED25519 keygen + native `crypt32.dll` cert auditor ~1 ms), **Homelab & Remote Fleet Monitor** (`corewatch-agent` live telemetry + parallel HTTP/HTTPS/ICMP/TCP probes + 1-click SSH/RDP/Web launchers).
- **🛡️ Ops & Guard**: **Smart Alerts & Watchdog** (tray watchdog, mute toggle, RGB alert flash), **Unified Update Center** (parallel WinGet/PS7/RustCoreWatch checks + SHA-256 verified auto-updater + batch upgrades + pin/ignore), **System Snapshots & Diff** (parallel 6-domain capture including Signed Drivers + color-coded visual diff cards), **Backup & Folder Sync** (Robocopy dry-run/incremental/mirror with system-path guardrails & exclude presets), **Battery & Wireless Peripherals**, **Security & Repair** (Posture Score `/100`, TPM/RDP/PATH audit, `%TEMP%` bloat cleaner, SFC/DISM/Winsock/IP reset).
- **🧰 System**: **System Profiles & Automation Scenes**, **Startup Apps** (native program icons, broken target detection & HKLM admin badges), **SMB Sharing Center** (1-click UNC copy & folder picker), **Installed Apps** (User vs. System filter & sortable footprint), **App Installer** (57 curated WinGet apps with installed detection, 1-click Launch, `⭐ Essentials` preset & live catalog search), **Disk Map 2.0** (multithreaded Win32 `FindFirstFileExW` scanner + HiDPI 2-level Canvas squarified treemap + 0 ms cached drill-down + safe Recycle Bin), **Devices & Drivers** (PnP left-join showing Code 1–52 / driverless faults), **File Organizer** (known-folder chips, recursive/dedupe, dry-run & 1-click undo), **RGB Lighting Studio**, **Thermal & Cooling Lab**, and **Plugins & Extension SDK**.

---

## Project Layout

```text
CoreWatch-Host-Engine/
├── Cargo.toml                   # Active RustCoreWatch + corewatch-agent crate manifest (locked deps)
├── Cargo.lock                   # Locked Rust dependency graph
├── build.rs                     # Tauri v2 build script
├── tauri.conf.json              # Tauri window, CSP & bundle configuration
├── prepare-sensors.ps1          # Stages optional LibreHardwareMonitor sensor helper
├── src/                         # 53 native Rust backend modules + src/bin/corewatch_agent.rs
├── ui/                          # Modular HTML, CSS, Micro-HUD overlay, Canvas treemap & ES frontend
├── assets/pawnio/               # Signed PawnIO SMN/MSR/LpcIO/SMBus kernel blobs + LGPL license
├── capabilities/                # Tauri v2 security capabilities (main + micro-hud)
├── manifests/winget/            # WinGet 1.6 package manifests (sync with -UpdateWinGet)
├── docs/                        # Architecture specs, module catalog & PLUGIN-SDK.md
├── icons/                       # Multi-resolution Windows app icon
├── images/                      # Showcase cover & branding assets
└── legacy-powershell/           # Archived Legacy PowerShell Edition (v0.9.3 EoL — bug fixes only)
    ├── README.md
    ├── Start-NodeWatch.ps1
    ├── version.json
    ├── build/                   # Legacy C# launcher, sensor helper & Inno Setup scripts
    └── modules/                 # Legacy 23 PowerShell tab backends & WebView2 layout
```

---

## Runtime User Data
- **RustCoreWatch**: `%LOCALAPPDATA%\com.corewatch.rust.dashboard\` (preferences, wallpaper, DPAPI-encrypted Jira credentials, alerts, profiles, scenes, snapshots, RGB config, and custom `plugins/`). Supports 1-click **Import from PowerShell version** inside Settings.
- **Legacy PowerShell Edition**: `%LOCALAPPDATA%\CoreWatch\` — see [`legacy-powershell/README.md`](legacy-powershell/README.md) for legacy build and maintenance instructions.
