# RustCoreWatch Roadmap (`v2.1` → `v3.0`)

RustCoreWatch evolves from a Windows-first native Rust workstation into a **quiet, modular, instrument-grade cross-platform engine** spanning **Windows 11, Windows 10, and Linux** in `v3.0`.

### Core Product Guardrails (Non-Negotiable DNA)
- **Quiet by default — zero chirping or nagging**: Never push unsolicited toasts, update nags, or "clean your PC!" popups. Findings surface passively in **Needs Attention** or when the user asks; Smart Alerts remain strictly opt-in.
- **Native Rust controls over OS shell-outs**: Build our own fast, reversible Win32 / Linux native engines rather than bouncing users into OS Settings, Get Help, or third-party cleaners.
- **Instrument-panel feel preserved**: Always open directly into live telemetry and actionable tools — never bury the cockpit behind a consumer wizard.

Development for `v2.2+` through `v2.4` lives on the **`v2.4-dev`** branch; `v3.0` introduces the cross-platform `corewatch-platform` abstraction layer.

---

## `v2.1.x` — Gaming Suite, Controller Repair & Bluetooth Control *(Current Line)*
- [x] **`v2.1.0` — Gaming Suite, Smooth Animations & Fullscreen Polish**:
  - New `🎮 Gaming ▾` category: Gamepad & Controller Lab, Gaming & Wireless Device Manager (controllers, earbuds/headsets with 1-click default audio switch, paired phones), and RGB Lighting Studio.
  - Deadline-compensated ~25–30 FPS RGB animations, perceptual gamma curves, lock-free atomic telemetry, and USB HID packet deduplication.
  - Compact **Needs Attention** strip, mirrored RX/TX Area Graphs with `non-scaling-stroke`, zero-idle-FPS centered Clock Ticker, externalized `pawnio/` (0 Windows Defender threats), and Microsoft Store MSIX packager.
- [ ] **`v2.1.2` — Controller Software Repair & Native Bluetooth Manager** *(in progress)*:
  - Pure-Rust optional **ViGEmBus 250 Hz Virtual Xbox 360 Bridge** (`src/vigem.rs`) for weak trigger rescaling (e.g., 58% → 100%), stick drift recentering + scaled radial deadzone + anti-deadzone, and switch-chatter debouncing.
  - Native Windows DirectInput registry calibration writer/reset, USB Selective Suspend power fix, and Auto-Fill from measured drift & trigger peaks.
  - Native **Bluetooth Adapter Manager** (Enable / Disable / Restart / Remove radios + Scan Hardware Changes) and 1-click native Win32 **Unpair BT** (`bthprops.cpl`), plus floating-window clock centering fix.

---

## `v2.2.0` — Lazy-Mounted Views, Quiet Quick Health & Native Deep Checks
**Goal**: Cut startup time, WebView2 RAM usage, and fullscreen CSS recalculation cost by **50–70%**, while making core diagnostics answer *"What's wrong and what can I safely do?"* natively in one click.
- [ ] **Frontend Modularization & Idle Budget**:
  - Split tab panels out of monolithic `ui/index.html` into lazy `<template>` fragments mounted only when opened and unmounted when left.
  - Split `ui/style.css` and dynamically load heavy tab JS modules on first open.
  - Add a shared short-TTL PnP/WMI snapshot bus to deduplicate overlapping device scans.
  - **Idle Baseline Benchmark (`--benchmark-idle`)**: Automated idle CPU %, working-set RAM, and 95th-percentile frame-time check validated on 8 GB RAM machines across windowed, maximized, Micro-HUD, and tray states.
- [ ] **Quiet Quick Health Preset & On-Demand Slowdown Check**:
  - Optional compact **Quick Health** Dashboard layout preset (CPU, GPU, RAM, Main Storage, Active Network, Needs Attention) with 1-click drill-down — keeping the classic full cockpit untouched as default.
  - On-demand **"Why is my PC slow?"** inspector combining live telemetry, `historian.rs` spikes, `tasks.rs`, `startup.rs`, and thermal throttle status, showing which startup entries are optional and verifying before/after impact.
- [ ] **Ordered Native Connection Check & Dropout Recorder**:
  - Upgrade Network Manager's connection test into an ordered 4-stage pipeline (**Adapter → Gateway → DNS → Internet**) with jitter/loss diagnostics.
  - Opt-in short-window **Intermittent Dropout Recorder** (runs only while armed) with 1-click redacted export for ISP/support troubleshooting.
- [ ] **Smarter Native Disk Map**:
  - Lead with largest offenders and expected recoverable space ahead of the treemap, with safe Recycle preview.
  - Native Win32 cloud-file attribute awareness (`FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS` / offline stubs) so OneDrive online-only files are distinguished from real local disk usage, paired with inline SMART/drive-health warnings.
- [ ] **Plain-English Crash Brief on UltimaDiagX**:
  - Concise top-of-panel **"Why did my PC restart?"** verdict card (evidence strength, likely driver/subsystem, safe next steps) with 1-click expansion into raw events, stop codes, crash dumps, and redacted report export.

---

## `v2.3.0` — "What Changed?" Timeline, Core + Feature Packs & Official `.rs` Plugins
**Goal**: Deliver RustCoreWatch's signature power-user differentiator — unified system change correlation — alongside true runtime modularity.
- [ ] **Flagship Feature — Native "What Changed?" Correlation Timeline**:
  - Correlate Windows Update KB history, driver installs/version changes, app installs, startup changes, `snapshots.rs` diffs, `historian.rs` resource spikes, and `UltimaDiagX` crashes/errors on a single filterable timeline.
  - Treat timing as supporting evidence, highlight correlated events cleanly, and export a redacted timeline for troubleshooting.
- [ ] **Native Known-Folders Inspector & Fast Indexed File Finder**:
  - Resolve actual Desktop, Documents, and Downloads paths natively (exposing OneDrive redirection and local vs. online-only status).
  - Built-in fast filename lookup powered by `disk_map.rs`'s native scanner/index (zero external dependencies).
- [ ] **Per-Controller Profiles & Scene Auto-Arm**:
  - Persist custom Gamepad Lab trigger/deadzone profiles per `VID/PID` and allow `scenes.rs` to auto-arm and cleanly unplug the ViGEmBus bridge per game.
- [ ] **Always-Lean Core Engine (`< 40 MB RAM`, `< 0.5% idle CPU`) + On-Demand Feature Packs**:
  - **Core**: Dashboard, Tasks & Ports, Network Manager, UltimaDiagX, Micro-HUD, Smart Alerts.
  - **Hardware & Cooling Pack**: Thermal Lab, RGB Studio, Battery & Wireless.
  - **Gaming Pack**: Gamepad Lab, Gaming & Wireless Devices, Profiles & Scenes.
  - **SysAdmin & Storage Pack**: Disk Map, Disk Partitioner, Update Center, Snapshots & Timeline, Backup Sync, Security & Repair.
  - **Dev & Homelab Pack**: WSL, Docker, SSH & Certs, Homelab.
  - Graduate **Jira Manager**, **GitHub Manager**, and **File Organizer** into official installable `.rs` plugins via the native Rust Plugin SDK.

---

## `v2.4.0` — Zero-Idle Hardware Loops, On-Demand Elevation & Native OS Controls
**Goal**: Enterprise-grade efficiency, Windows Standard-User security by default, and self-contained reversible system controls.
- [ ] **Single Shared Telemetry Producer & Strict Zero-Idle Loops**:
  - One unified collector feeds Dashboard, Micro-HUD, Smart Alerts, Thermal Lab, and RGB Thermal Reactive with zero duplicated polls.
  - RGB, Thermal PWM, and Gamepad threads stay completely parked (0 wakeups) unless an active effect, custom fan curve, bridge, or view is armed.
- [ ] **Standard User Default + Signed On-Demand Elevated Helper**:
  - Run daily Dashboard at Standard User integrity (no UAC prompt on boot, full accessibility/automation compatibility).
  - Delegate only admin-required operations (PawnIO Ring-0 die temps/SMBus RAM RGB, Firewall/Defender switches, service/adapter actions, Disk Partitioner) to a signed on-demand elevated helper.
- [ ] **Native Reversible OS Preferences & Peripheral Recovery**:
  - Optional, build-aware Windows preferences panel (recommendations/offers, startup clutter, USB/power policies) implemented directly in Rust with automatic Before/After snapshot rollback and cross-PC JSON export.
  - Native **Sleep & Battery Drain Analyzer** (parse standby discharge & wake-source telemetry directly without shelling out to HTML reports) plus native Win32 **Printer Queue & Audio/BT Sink Recovery** controls.

---

## `v3.0.0` — Cross-Platform Engine: Windows 11, Windows 10 & Linux
**Goal**: Break free from Windows-11-only assumptions via a clean `corewatch-platform` trait abstraction layer, delivering first-class native support on **Windows 11, Windows 10, and Linux** with the same quiet, zero-bloat instrument feel.
- [ ] **Cross-Platform `corewatch-platform` Architecture**:
  - Extract OS-specific Win32/WMI/COM code behind clean Rust traits (`PlatformTelemetry`, `PlatformSensors`, `PlatformNetwork`, `PlatformDevices`, `PlatformAudio`, `PlatformBluetooth`, `PlatformPower`, `PlatformStorage`, `PlatformPrivileges`).
  - Portable configuration schema (`v3` JSON with automatic migration from `v2.x`), cross-platform theme/layout/profile export, and **`.rs` Plugin SDK v2**.
- [ ] **First-Class Windows 10 (22H2+) Support**:
  - Runtime OS-build capability matrix cleanly adapting backdrop/window effects, WebView2 runtime bootstrapper, build-specific registry preference paths, DirectInput/XInput, audio/BT endpoints, and power/thermal sensors with zero Win11-only assumptions.
  - Dedicated Windows 10 + Windows 11 verification matrix (signed installer, portable ZIP, and MSIX).
- [ ] **Native Linux Edition (`x86_64` & `ARM64`)**:
  - **Telemetry & Thermal/Cooling**: Native `/proc` (`stat`, `meminfo`, `net/dev`, `diskstats`), `/sys/class/hwmon` (CPU/GPU/NVMe sensors & PWM fan curves), DRM/`amdgpu`/NVML GPU telemetry, and `UPower`/sysfs battery health.
  - **Diagnostics & "What Changed?" Timeline**: Native `systemd`/`journald` log reader, `dmesg`/MCE hardware error analysis, and package/kernel change correlation (`apt`, `dnf`, `pacman`, `flatpak`).
  - **Networking, Audio, Bluetooth & Gaming**: Native `NetworkManager` (D-Bus) / `netlink` adapter & Wi-Fi controls, PipeWire / PulseAudio 1-click default audio output switching, `BlueZ` D-Bus adapter & device pairing manager, and Linux `evdev`/`uinput` Gamepad Lab + virtual drift/trigger correction bridge.
  - **Packaging & Security**: Native `.deb`, `.rpm`, `AppImage`, and `Flatpak` releases; unprivileged default with on-demand `polkit` (`pkexec`) and optional `udev` rules for fan PWM, RGB HID, and system repairs.
