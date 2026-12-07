<div align="center">

<img src="images/Icon.png" alt="RustCoreWatch Logo" width="88" />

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

[Windows CI results](https://github.com/jonathan820612/CoreWatch-Host-Engine/actions/workflows/windows.yml) show the desktop tests and JavaScript syntax checks. See the [security policy](SECURITY.md) for private reporting and verification guidance, and the [privacy policy](PRIVACY.md) for a full breakdown of local storage and optional network endpoints.

---

## Highlights in RustCoreWatch `v2.4.0-beta.1` *(Pre-Release on `v3.0-dev`)*

- **🛡️ Full 3-Tier Hardware, Data, OS & Wear Safety Hardening**:
  - **Tier 1 — Immediate Hardware & Thermal Safety (`src/thermal.rs`, `src/aio_hid.rs`, `src/hw_sensors.rs`, `src/rgb_smbus.rs`, `src/rgb_nvapi.rs`, `src/gamepad.rs`)**:
    - Minimum safety duty floors locked on critical cooling channels (**AIO Pump ≥ 35%**, **CPU Fan ≥ 20%**, **GPU Fan ≥ 30%**) across `SetManual`, `SetCurve`, NZXT Kraken HID, and NVML, preserving hardware safety floors even when relabeling channels.
    - **Emergency Thermal Failsafe Override** triggers `100%` cooling at `≥ 90°C CPU / ≥ 86°C GPU / ≥ 50°C Coolant` (5°C hysteresis), adds NZXT Kraken Auto restore, crash-recovery override tracking (`active-hw-overrides.json`), and hot-system pre-checks/early-abort (`< 82°C CPU / < 78°C GPU`) in **Health Check**.
    - Skips raw `0x2E`/`0x4E` SuperIO probing on laptop/portable SMBIOS chassis, restores Nuvoton bank register `0x4E` back to Bank `0`, coordinates SMBus + PCI mutexes (`Global\Access_PCI`), pre-checks `Win32_PhysicalMemory` + JC-42.4 thermal sensors + workstation GPUs before SMBus/I²C RGB probes, and enforces a 3-second max auto-stop cap on XInput vibration motors.
  - **Tier 2 — Data, Storage & OS Protection (`src/tasks.rs`, `src/disk_partitioner.rs`, `src/backup_sync.rs`, `src/dashboard_actions.rs`, `src/disk_map.rs`, `src/file_organizer.rs`, `src/plugins.rs`, `src/network.rs`)**:
    - Protects core boot/RPC/security/network Windows services (`RpcSs`, `DcomLaunch`, `WinDefend`, `BFE`, `mpssvc`, etc.) from accidental Stop/Disable, verifies `Win32_PnPEntity` Bluetooth class before `pnputil` device removal/disablement, and tightens IPv4 unicast + Homelab host checks.
    - Secures **Disk Partitioner** with typed `FORMAT` / `DELETE` confirmation tokens, neutral `Set Letter` dropdown defaults, and `%USERPROFILE%` + active Pagefile (`ExistingPageFiles`) guards; guards **Backup & Sync** `/MIR` against empty/unmounted sources, overlapping paths, and flag injection.
    - Expands `is_protected_system_path` subtree checks, blocks recycling symlinks/junctions/cloud-only stubs, enables `FOF_WANTNUKEWARNING`, uses atomic `.cw-tmp-*` staging with size verification in **File Organizer**, and confines **Plugins & SDK** execution with disabled checks, relative-path enforcement, 60s `rustc` timeout, and `KillOnCloseJob` cleanup.
  - **Tier 3 — Wear Reduction, Power & UI Polish (`src/hw_sensors.rs`, `src/hud_fps.rs`, `src/hud_win32.rs`, `src/rgb_studio.rs`, `src/rgb_hid.rs`, `src/scenes.rs`, `src/profiles.rs`, `src/smart_alerts.rs`)**:
    - ATA `CHECK POWER MODE` (`0xE5`) skips spun-down archive HDDs during SMART polling; 30s background storage polling cache; throttled **≤ 14 Hz** SMBus/NVAPI Rainbow pacing + Razer `VARSTORE` EEPROM cold-start cache check.
    - Serialized ETW DXGI FPS session lifecycle with startup orphan cleanup and zero User32 locks inside ETW callbacks, complete **Micro-HUD** `KillTimer` suspension when hidden + thread-local GDI font/brush cache, async rate-limited Windows toast alerts, battery safety guards on laptop High Performance / Keep Awake, and 20s manual Scene override protection.
    - Added explicit **in-app UI safety banners & tooltips** across Thermal Lab, RGB Studio, Gamepad Lab, Backup & Sync, Disk Partitioner, System Profiles, Plugins & SDK, and Micro-HUD Setup.

- **🩺 Diagnostics, Slowdown Check & Complete 34-Page Wiki (`src/diagnostics.rs`, `src/slowdown_check.rs`, `docs/wiki/`)**:
  - Fixed `fmtTemp` ReferenceError in **Why Is My PC Slow?**, upgraded UltimaDiagX event timeline readability, added **72-hour automatic solved-issue purging**, restored full **motherboard SuperIO PWM headers + NVMe/SATA storage temperature detection**, and added a 1:1 module-by-module **Documentation Wiki & Plugin SDK Guide** under `docs/wiki/`.

---

## Highlights in RustCoreWatch `v2.3.0-beta.9` *(Previous Pre-Release on `v3.0-dev`)*

- **⛶ Borderless Full Screen Mode, Adaptive Header & Per-Card Typography (`src/window_menu.rs`, `ui/dashboard.js`, `ui/dashboard-layout.js`)**:
  - **Full Screen Mode (`F11`)**: Press `F11` (or use the new `⛶` header/pop-out button, Window Commands menu, or `Ctrl+K` Command Palette) to toggle borderless fullscreen (`Esc` exits cleanly when no dialog or menu is open).
  - **Responsive Adaptive Command Header**: `ResizeObserver`-measured progressive header density (`full → compact → abbreviated → two-tier`) prevents awkward 1080p maximized header wrapping while keeping buttons identical at wider viewports and preserving the centered local clock and clickable 3-state **Live Telemetry** control.
  - **Per-Card Font Sizing & Style Controls**: Customize **Font Size** (`82%` XS to `128%` XL), **Typeface** (`Monospace`, `Condensed`, `Bold High-Contrast`), **Spacing Density** (`Compact`, `Roomy`), **Surface & Border Style** (`Accent Glow`, `Minimal`, `Solid`), and **Compact Header** per Dashboard card via title-bar right-click (`🎨 Card font & style…`) or the Layout drawer `Aa` button — persisted locally and synced live to pop-out windows.

- **🟢🟡🔴 Clickable 3-State Live Telemetry Control & Privacy Policy (`src/main.rs`, `ui/dashboard.js`, `PRIVACY.md`)**:
  - Click the header **Live Telemetry** pill to cycle **`Live telemetry` (Green)** → **`Telemetry paused` (Yellow — 0% collector CPU, gauges frozen, sensor helper warm for instant resume)** → **`Telemetry off` (Red — stops collectors & sensor helper, evicts scan/icon/PnP caches, trims host + WebView2 RAM)**, or right-click to jump directly to any mode.
  - Added an auditable, local-first [**PRIVACY.md**](PRIVACY.md) documenting every local storage path and optional outbound endpoint.

- **🩺 UltimaDiagX Crash Brief, Right-Click Context Menus & Live Visual Polish (`src/diagnostics.rs`, `ui/diagnostics.js`, `src/main.rs`)**:
  - **Plain-English Crash Brief (`"Why did my PC restart?"`)**: Executive top-of-panel verdict card for BSOD dumps, WHEA hardware faults, GPU TDRs, Storage errors, and Kernel-Power 41 with evidence tags, likely culprit, concrete next steps, and 1-click Inspect / `±5m` correlation / Stop Code translation / Copy Brief / Mark Solved actions.
  - **Comprehensive Right-Click Context Menus & Atomic Batch Persistence**: Single and atomic bulk **Mark Solved / Restore**, Provider & Event ID filters, code translation, Explorer dump locate, and full or redacted Markdown report exports (masks hostname, `\Users\<name>`, and non-loopback IPv4 literals) across timeline rows, subsystem tiles, findings, recurring signatures, channels, dumps, and header/synopsis — with live Subsystem Matrix score recalculation.
  - **Color-Coded Live ON/OFF Indicators, Hardened Safe Exit & Docked Card Fix**: Unmistakable crimson (`OFF`) vs. glowing emerald (`ON`) indicators on Dashboard **Live System** and UltimaDiagX **Live Watch**; dedicated `request_app_exit` + bounded idempotent safe shutdown (never hangs on slow preference saves or wedged hardware helpers, cleanly resets fans/ETW/tray); fixed duplicate `-` collapse buttons on docked Telemetry Dock cards.

- **🖥️ Modular Customizable Micro-HUD & HUD-Only FPS Counter (`src/hud_win32.rs`, `src/hud_fps.rs`, `ui/hud-setup.js`)**:
  - Dedicated **Micro-HUD Setup screen** (live preview, 4 one-click presets, 9 toggleable & reorderable tiles: **FPS**, **CPU**, **GPU**, **VRAM**, **RAM**, **NET**, **Uptime**, **Clock**, **Top App**), 3 layout styles (**Horizontal**, **Vertical**, **Compact Gaming Bar**), scaling, screen anchors + dragged position persistence, opacity, click-through lock, and theme-synced accent border.
  - **Anti-Cheat-Safe HUD-Only FPS Counter** (zero DLL injection, zero idle cost when closed): native Windows ETW `Microsoft-Windows-DXGI` Present FPS, frame time (`ms`), and **1% Lows** in Administrator mode, with automatic zero-privilege **Windows DWM Compositor** fallback in Standard User mode.
  - **System Tray Upgrade**: Added **Restart RustCoreWatch** and a **Micro-HUD ▸** submenu (`Toggle`, `Configure…`, `Unlock Click-Through`) directly to the tray icon; live HUD telemetry continues updating smoothly even when the main window is minimized to tray.
- **🧠 Enhanced Low-Memory Mode & Tray Suspension (`src/webview_mem.rs`, `src/native.rs`)**:
  - Native WebView2 COM `SetMemoryUsageTargetLevel(LOW)` + tray `TrySuspend()` / `Resume()`, child `msedgewebview2.exe` working-set tree trimming, expanded V8/Chromium cache caps, software `backdrop-filter` bypass under `--disable-gpu`, tighter icon/DOM/canvas DPR caps, and hidden tab DOM reclamation (**53–69% lower real private RAM** in Low-Memory Mode; **~7 MB** Rust host working set in tray).
- **⚡ Frontend Modularization, Shared PnP Bus & `--benchmark-idle`**:
  - All 27 secondary tab panels converted to inert `<template>` fragments mounted on demand and unmounted when left; 52 KB of tab CSS split into lazy `style-modules.css` and 11 heavy JS modules + 8 CSS sheets loaded dynamically on first open.
  - Shared short-TTL PnP/WMI snapshot bus (`src/pnp_bus.rs`) deduplicating overlapping hardware scans across **Devices** and **Gaming Devices**, plus automated **`--benchmark-idle [--low-memory]`** baseline benchmarking across windowed, maximized, Micro-HUD, and tray states.
- **🎮 Game Dev Catalog, Defender-Clean Hardening & Portrait UI Craft**:
  - Dedicated **Game Dev** category (Godot Standard + `.NET/C#`, Blender, Krita, RenderDoc, Tiled, LDtk, ViGEmBus, etc.), alphabetical A→Z sorting, uniform `▶ Launch` buttons, Streamer Mode **`🔒`** tab guards with confirmation dialogs, streamlined right-click context menus, **`1080×1920` Portrait** single-line progressive abbreviations, persistent collapsible sub-categories, official `windowsdefender://` Exclusions links, and mandatory unexcluded Windows Defender audits (`build/Test-DefenderAudit.ps1`) on every build.

---

## Highlights in RustCoreWatch v2.2 *(Current Stable Release)*

- **🛠️ Controller Software Calibration & ViGEmBus 250 Hz Virtual Controller Bridge (`src/vigem.rs`)**:
  - **System-Wide Drift, Weak-Trigger & Chatter Repair**: Pure-Rust Win32 `SetupAPI` + `DeviceIoControl` client for Nefarius's optional signed `ViGEmBus` driver — rescales weak analog triggers (e.g., 58% max travel → full 100%), applies resting center recentering + scaled radial deadzone + anti-deadzone, and suppresses button switch chatter at 250 Hz, cleanly unplugging on exit.
  - **1-Click Auto-Fill & Native Windows DirectInput Calibration**: Automatically populates stick resting centers, deadzones, and trigger travel peaks from live diagnostics, previews **Raw → Corrected** values in real time, writes/resets Windows DirectInput `REG_BINARY` calibration per `VID/PID`, and offers 1-click USB Selective Suspend power-saving repair.
- **📡 Native Bluetooth Adapter & Unpair Manager (`src/gamepad.rs`)**:
  - Enumerates onboard & USB Bluetooth radios with **Enable / Disable / Restart / Remove** (`pnputil.exe`) and **Scan Hardware Changes**, plus 1-click **Add Bluetooth Device** (`DevicePairingWizard.exe`), formatted MAC display, and native Win32 **Unpair BT** (`bthprops.cpl`).
- **🎮 Dedicated Gaming Category (`🎮 Gaming ▾`)**:
  - **Gamepad & Controller Diagnostics Lab**: Live XInput + Win32 HID + W3C Gamepad telemetry with dual-stick drift & 360° circularity visualizers, analog trigger travel checks, button switch chatter (< 35 ms) detection, polling rate (Hz) meter, XInput dual-motor rumble tester, and software repair controls.
  - **Gaming & Wireless Device Manager**: Unified view for wired & wireless controllers, Bluetooth radios, joysticks/HOTAS, gaming peripherals, wireless earbuds & headsets (with live Bluetooth battery % and **1-click Default Audio Output switching** via native Core Audio `IPolicyConfig`), and paired phones with Phone Link shortcuts.
  - **RGB Lighting Studio** with **~25–30 FPS deadline-compensated animations**, perceptual gamma-corrected Breathing, smoothstep Dual Pulse, seamless Rainbow wrapping, thermal EMA glide, lock-free telemetry updates, and USB HID packet deduplication.
- **Dashboard Quick Health & Visual Polish**:
  - **⚠ Needs Attention Banner**: Passively surfaces active CPU throttling, pending reboots, low disk space / drive health alerts, connectivity loss, and recent crashes (< 7 days) with zero nagging popups.
  - **Zero-Idle-FPS Centered Local Clock Ticker & Clickable Version Update Check**: Row-aware dead-center clock across fullscreen, floating, and narrow modes, plus a clickable header version badge to check GitHub releases on demand.
  - **1080×1920 Portrait Single-Line Headers & Collapsible Sub-Categories**: Progressive header/button abbreviation engine (`Log Profile Console → Log P. Console → Log P.C. → L.P.C`) preventing multi-line wrapping, collapsible sub-categories in **Network** and **Windows Security**, and streamlined right-click context menus across all tabs and Dashboard cards (**Half / Wide**, **Pop Out**, **Dock**, **Move**, **Hide**).
  - **Streamer Mode (`🎥 Streamer`)**: Censors live Dashboard fields & console while marking sensitive tabs with a **`🔒`** lock badge and showing a `"Streamer mode active"` confirmation dialog before opening or popping out sensitive views.
  - **Windows-Standard Security Links & Mandatory Defender Build Audit**: Official `windowsdefender://` shortcuts (Exclusions, Folder Guard, Protection History + 1-click Copy App Folder Path) and automated unexcluded Windows Defender audits (`build/Test-DefenderAudit.ps1`) on every installer/MSIX build.
  - **Crisp Mirrored RX/TX Area Graphs & Theme Presets**: `non-scaling-stroke` SVG area graphs (Receive anchored left, Transmit anchored right), smooth Eco/Balanced/Fast bar transitions, **`Segoe UI Variable`** control typography, and **Blossom Pulse** & **Gilded Plum** presets.
- **Native Rust `.rs` Plugin SDK & Externalized PawnIO Modules**: Auto-compiled native Rust `.rs` plugins alongside PowerShell/Python/Node plugins, plus externalized `pawnio/` driver blobs (0 threats in Windows Defender).
- **Hybrid Native Hardware Sensor & Thermal Engine**: Direct Rust AMD Ryzen SMN (`Tctl/Tdie`, CCD, RAPL) and Intel Core MSR/RAPL CPU telemetry (synchronized with `Global\Access_PCI` + `Global\Access_ISABus`), direct NVML GPU telemetry & fan control, native Win32 USB HID AIO drivers (**NZXT Kraken**, **Aquacomputer**, **Corsair**), and optional **LibreHardwareMonitor** helper for motherboard SuperIO PWM control.
- **Always-On-Top Native Win32 Micro-HUD (`🖥️ HUD`)**, **Unified Automation Scenes**, **SHA-256 Verified Auto-Updater**, and **Microsoft Store MSIX Packaging** (`build/store/Build-Msix.ps1`).

> [!NOTE]
> Looking ahead to `v2.4` → `v3.0` (`Game Blackbox` flight-recorder incident timeline, proof-driven per-game `Game Profiles`, "What Changed?" Timeline, Core + Feature Packs, on-demand elevation, and cross-platform **Windows 10 + Linux**)? See [**ROADMAP.md**](ROADMAP.md).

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

## Key Features (Dashboard + 28 Native Rust Modules + Plugins SDK + Micro-HUD + Floating Disk Partitioner)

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

### Grouped Module Suites (`💻 Dev & Work ▾`, `🛡️ Ops & Guard ▾`, `🎮 Gaming ▾`, `🧰 System ▾`)
- **🎮 Gaming**: **Gamepad & Controller Lab** (XInput + HID + W3C live stick drift/circularity, trigger travel, chatter detector, Hz polling, dual-motor rumble, DirectInput calibration writer/reset & optional 250 Hz ViGEmBus virtual controller bridge), **Gaming & Wireless Devices** (wired/wireless controllers, native Bluetooth radio adapter manager & 1-click Win32 BT unpair, earbuds & headsets with battery % + 1-click default audio output switch, paired phones + Phone Link), and **RGB Lighting Studio**.
- **💻 Dev & Work**: **GitHub Manager** (parallel scan, ahead/behind, `Pull All`, native WinHTTP releases), **Jira Manager** (DPAPI-encrypted tokens, WinHTTP REST v3/v2, JQL presets, live Issue Inspector & Status Transitions), **WSL Manager** (`vmmem` RAM, VHDX sizes, Explorer `\\wsl.localhost`, WSL 1↔2, non-destructive 12-key `.wslconfig` merge), **Docker & Dev Services** (containers, images, native SCM dev services), **SSH & Certificates** (`~/.ssh/config` + `ProxyJump` + ED25519 keygen + native `crypt32.dll` cert auditor ~1 ms), **Homelab & Remote Fleet Monitor** (`corewatch-agent` live telemetry + parallel HTTP/HTTPS/ICMP/TCP probes + 1-click SSH/RDP/Web launchers).
- **🛡️ Ops & Guard**: **Smart Alerts & Watchdog** (tray watchdog, mute toggle, RGB alert flash), **Unified Update Center** (parallel WinGet/PS7/RustCoreWatch checks + SHA-256 verified auto-updater + batch upgrades + pin/ignore), **System Snapshots & Diff** (parallel 6-domain capture including Signed Drivers + color-coded visual diff cards), **Backup & Folder Sync** (Robocopy dry-run/incremental/mirror with system-path guardrails & exclude presets), **Battery & Wireless Peripherals**, **Security & Repair** (Posture Score `/100`, TPM/RDP/PATH audit, `%TEMP%` bloat cleaner, SFC/DISM/Winsock/IP reset).
- **🧰 System**: **System Profiles & Automation Scenes**, **Startup Apps** (native program icons, broken target detection & HKLM admin badges), **SMB Sharing Center** (1-click UNC copy & folder picker), **App Manager** (unified Installed Apps + alphabetically sorted 72-app curated WinGet catalog with a dedicated **Game Dev / Godot** category, installed detection, uniform `▶ Launch` buttons & package manager controls), **Disk Map 2.0** (multithreaded Win32 `FindFirstFileExW` scanner + HiDPI 2-level Canvas squarified treemap + 0 ms cached drill-down + safe Recycle Bin), **Devices & Drivers** (PnP left-join showing Code 1–52 / driverless faults), **File Organizer** (known-folder chips, recursive/dedupe, dry-run & 1-click undo), **Thermal & Cooling Lab**, and **Plugins & Extension SDK** (`.rs` + PowerShell/Python).

---

## Project Layout

```text
CoreWatch-Host-Engine/
├── Cargo.toml                   # Active RustCoreWatch + corewatch-agent crate manifest (locked deps)
├── Cargo.lock                   # Locked Rust dependency graph
├── build.rs                     # Tauri v2 build script
├── tauri.conf.json              # Tauri window, CSP & bundle configuration
├── prepare-sensors.ps1          # Stages optional LibreHardwareMonitor sensor helper
├── src/                         # Native Rust backend modules + Win32 Micro-HUD + Gamepad/Audio/RGB/Thermal engines
├── ui/                          # Modular HTML, CSS, Canvas treemap & ES frontend
├── assets/pawnio/               # Externalized signed PawnIO SMN/MSR/LpcIO/SMBus kernel blobs + LGPL license
├── build/store/                 # Microsoft Store MSIX packaging script (Build-Msix.ps1)
├── capabilities/                # Tauri v2 security capabilities
├── manifests/winget/            # WinGet 1.6 package manifests (sync with -UpdateWinGet)
├── docs/                        # Architecture specs, module catalog & PLUGIN-SDK.md
├── PRIVACY.md                   # Local-first privacy policy & auditable network endpoint list
├── SECURITY.md                  # Private vulnerability reporting & release verification policy
├── ROADMAP.md                   # v2.1 → v3.0 modular architecture, Windows 10 & Linux roadmap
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
