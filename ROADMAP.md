# RustCoreWatch Roadmap (`v2.1` → `v2.4`)

RustCoreWatch stays on the **`v2.x`** release train as we evolve from an all-in-one native Rust workstation into a **modular, ultra-lightweight Core + On-Demand Feature Packs** architecture (reserving `v3.0` only for a breaking config/API rewrite).

Development for `v2.2+` through `v2.4` lives on the **`v2.4-dev`** branch.

---

## `v2.1.0` — Gaming Suite, Smooth Animations & Fullscreen Polish *(Current Release)*
- [x] **New `🎮 Gaming ▾` Category**: Gamepad & Controller Diagnostics Lab, Gaming & Wireless Device Manager (wired/wireless controllers, earbuds/headsets with 1-click default audio output switching, paired phones), and RGB Lighting Studio moved under Gaming.
- [x] **Refined RGB Animations**: Deadline-compensated ~25–30 FPS pacing, perceptual gamma-corrected Breathing, smoothstep Dual Pulse, seamless phase wrapping, thermal EMA glide, lock-free atomic telemetry, and USB HID packet deduplication.
- [x] **Dashboard & Visual Refinements**: Compact **Needs Attention** strip, clean initial Connection Test state, mirrored RX/TX Area Graphs with `non-scaling-stroke`, `Segoe UI Variable` controls, Blossom Pulse & Gilded Plum theme presets, Ko-fi links, and zero-idle-FPS centered Clock Ticker.
- [x] **Stability & Performance**: Eliminated fullscreen infinite CSS animation churn, `ResizeObserver` feedback loops, RGB Mutex starvation, and 4.6s cold Bluetooth blocking scans; externalized `pawnio/` (0 Windows Defender threats); Microsoft Store MSIX packager (`build/store/Build-Msix.ps1`).

---

## `v2.2.0` — Lazy-Mounted Views & Quick Health Dashboard
**Goal**: Cut startup time, WebView2 RAM usage, and fullscreen CSS recalculation cost by **50–70%**.
- [ ] **On-Demand Tab View Mounting**: Split the 28 tab panels out of monolithic `ui/index.html` into lazy `<template>` fragments mounted only when opened and unmounted when left.
- [ ] **Split `ui/style.css`**: Separate core shell + Dashboard CSS from per-pack stylesheets loaded only on demand.
- [ ] **Optional "Quick Health Check" Layout Preset**: Compact health-first Dashboard preset (CPU, GPU, RAM, Main Storage, Active Network, Needs Attention) with 1-click drill-down into full System Identity, Infrastructure, and Live Logs.
- [ ] **Idle Baseline Benchmark Suite**: Track idle CPU %, working-set RAM, and 95th-percentile frame time across Dashboard (windowed & maximized), Micro-HUD, and minimized tray states.

---

## `v2.3.0` — Core + Feature Packs & Official `.rs` Plugins
**Goal**: True runtime modularity — users only load the capabilities they actually use.
- [ ] **Always-Lean Core Engine (< 40 MB RAM, < 0.5% idle CPU)**:
  - Dashboard, Tasks & Ports, Network Manager, UltimaDiagX, Micro-HUD, Smart Alerts.
- [ ] **On-Demand Feature Packs**:
  - **Hardware & Cooling Pack**: Thermal Lab, RGB Studio, Battery & Wireless.
  - **Gaming Pack**: Gamepad Lab, Gaming & Wireless Devices, Profiles & Scenes.
  - **SysAdmin & Storage Pack**: Disk Map, Disk Partitioner, Update Center, Snapshots, Backup Sync, Security & Repair.
  - **Dev & Homelab Pack**: WSL, Docker, SSH & Certs, Homelab.
- [ ] **Graduate Niche Dev Tools to Official `.rs` Plugins**:
  - Package **Jira Manager**, **GitHub Manager**, and **File Organizer** as official installable plugins via the native Rust `.rs` Plugin SDK.

---

## `v2.4.0` — Strict Zero-Idle Hardware Loops & On-Demand Elevation
**Goal**: Enterprise-grade efficiency and Windows Standard-User security by default.
- [ ] **Single Shared Telemetry Producer**: One unified collector feeds Dashboard, Micro-HUD, Smart Alerts, Thermal Lab, and RGB Thermal Reactive with zero duplicated WMI/sensor polls.
- [ ] **Zero Background Hardware Loops Unless Armed**: RGB, Thermal PWM, and Gamepad threads stay completely parked (0 wakeups) unless an active effect, custom fan curve, or tab is running.
- [ ] **Standard User Default + On-Demand Elevated Helper**:
  - Run daily Dashboard at Standard User integrity (no UAC prompt on boot, compatible with accessibility/automation tools).
  - Delegate only admin-required operations (PawnIO Ring-0 CPU die temp/SMBus RAM RGB, Firewall/Defender switches, service restarts, Disk Partitioner) to a signed on-demand elevated helper.
