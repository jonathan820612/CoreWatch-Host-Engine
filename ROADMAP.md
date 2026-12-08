# RustCoreWatch Roadmap (`v2.1` → `v3.0`)

RustCoreWatch evolves from a Windows-first native Rust workstation into a **quiet, modular, instrument-grade cross-platform engine** spanning **Windows 11, Windows 10, and Linux** in `v3.0`.

### Core Product Guardrails (Non-Negotiable DNA)
- **Live telemetry cockpit first — never a consumer wizard**: Always open directly into live telemetry and actionable engineering controls. Guided health checks stay strictly **on demand** (via an optional compact **Quick Health** preset, clickable **Needs Attention** items, tabs, and **Command Palette `Ctrl+K`**) — never a splash-screen help-desk wizard.
- **Quiet by default — zero chirping or nagging**: Never push unsolicited toasts, update nags, or "clean your PC!" popups. Findings surface passively in **Needs Attention** when you open the app; Smart Alerts remain strictly opt-in.
- **Native Rust controls over OS shell-outs**: Build our own fast, reversible Win32 / Linux native engines rather than bouncing users into OS Settings, Get Help, or third-party cleaners.
- **Anti-bloat & module consolidation discipline**: Prefer deepening and hardening existing modules (folding diagnostics like Config Doctor, Anti-Cheat Pre-Flight, and the "What Changed?" Timeline into existing surfaces) rather than adding new top-level tabs, and graduate low-differentiation utilities into optional SDK plugins.

Development for `v2.3+` through `v3.0` lives on the **`v3.0-dev`** branch; `v3.0` introduces the cross-platform `corewatch-platform` abstraction layer.

---

## `v2.1.0` — Gaming Suite, Smooth Animations & Fullscreen Polish *(Shipped)*
- [x] New `🎮 Gaming ▾` category: Gamepad & Controller Diagnostics Lab, Gaming & Wireless Device Manager (controllers, earbuds/headsets with 1-click default audio output switch, paired phones), and RGB Lighting Studio.
- [x] Deadline-compensated ~25–30 FPS RGB animations, perceptual gamma curves, lock-free atomic telemetry, and USB HID packet deduplication.
- [x] Compact **Needs Attention** strip, mirrored RX/TX Area Graphs with `non-scaling-stroke`, zero-idle-FPS centered Clock Ticker, externalized `pawnio/` (0 Windows Defender threats), and Microsoft Store MSIX packager.

---

## `v2.2.0` — Controller Software Repair, Native Bluetooth Manager & UI Polish *(Shipped)*
- [x] **Pure-Rust Optional ViGEmBus 250 Hz Virtual Xbox 360 Bridge (`src/vigem.rs`)**: System-wide software compensation for weak triggers (e.g., rescaling a 58% max Right Trigger cleanly to 100% / 255), resting stick drift recentering + scaled radial deadzone + anti-deadzone, and switch-chatter button debouncing — with zero-cost automatic unplug on app exit or module disable.
- [x] **Native Windows DirectInput Calibration & Controller Utilities (`src/gamepad.rs`)**: 1-click **Auto-Fill from Measured Drift & Peaks**, live **Raw → Corrected** preview matching the Rust engine 1:1, native DirectInput `REG_BINARY` calibration writer/reset per `VID/PID`, USB Selective Suspend power-saving fix (`powercfg.exe`), and Steam/Xbox Accessories launchers.
- [x] **Native Bluetooth Adapter & Unpair Manager**: Enumerate onboard & USB Bluetooth radios with **Enable / Disable / Restart / Remove** (`pnputil.exe`), **Scan Hardware Changes**, 1-click **Add Bluetooth Device** (`DevicePairingWizard.exe`), formatted Bluetooth MAC display, and 1-click native Win32 **Unpair BT** (`bthprops.cpl`).
- [x] **Floating Window Header Polish**: Row-aware header clock centering (`sameHeaderRow` + balanced flex padding) keeping the clock ticker dead-center at 50% across fullscreen, restored floating, and narrow window modes with zero row-wrap oscillation.

---

## `v2.3.0` — UI Craft, Defender-Clean Security, Lazy Views & Native Deep Checks *(Shipped)*
**Goal**: Cut startup time, WebView2 RAM usage, and fullscreen CSS recalculation cost by **50–70%**, polish daily usability across `1080×1920` Portrait and desktop monitors, and make core diagnostics answer *"What's wrong and what can I safely do?"* natively on demand.
- [x] **Game Dev Curated Catalog & Competitor Cleanup (`src/app_installer.rs`)**: Added dedicated **Game Dev** category (Godot Standard + `.NET/C#`, Godot Launcher, Pixelorama, Material Maker, Unity Hub, LÖVE, GDevelop, Blender, Blockbench, Krita, Inkscape, Tiled, LDtk, RenderDoc, LMMS, itch.io) + `Git LFS`, `GitHub Desktop`, `CMake`, `Visual Studio Community 2022`, `JetBrains Toolbox`, `.NET 8 SDK`, and `ViGEmBus` companion driver; removed 8 direct competitors (including Microsoft PowerToys); alphabetical A→Z default sorting and uniform single-line `▶ Launch` buttons.
- [x] **Windows Defender Behavioral Hardening & Automated Build Audit (`build/Test-DefenderAudit.ps1`)**: Eliminated hidden `schtasks.exe /Create` persistence, hidden `SW_HIDE` Setup child spawns, and core Defender WMI mutation strings; embedded mandatory unexcluded `MpCmdRun` + Defender Event Log audit into `Build-Beta.ps1` and `Build-Msix.ps1`; added safe opt-in Developer Options in `RustCoreWatch.iss` (`ViGEmBus` WinGet install, User `PATH`, Plugins SDK & Diagnostics CLI shortcuts) plus official `windowsdefender://` Exclusions / Folder Guard / Protection History links and 1-click Copy App Folder Path.
- [x] **Streamer Mode `🔒` Tab Guards & Streamlined Context Menus**: Dashboard-only live censoring (removing awkward tab blurring), `🔒` lock badges next to all sensitive tabs with a `"Streamer mode active"` confirmation dialog before opening/popping out, plus unified right-click context menus across all tabs, dropdown categories, and Dashboard card headers (including **Half Width / Wide (Full Row)**, Pop Out, Dock, Move Earlier/Later, Collapse, Hide).
- [x] **1080×1920 Portrait Single-Line Headers, Collapsible Sub-Categories & Clickable Version Check**: Project-wide progressive abbreviation engine (`Log Profile Console → Log P. Console → Log P.C. → L.P.C`) preventing awkward multi-line wrapping across Dashboard cards, Log Console, and module toolbars; persistent collapsible sub-categories in **Network** and **Windows Security**; clickable header version pill to check GitHub for updates.
- [x] **Enhanced Low-Memory Mode & Tray Suspension (`src/webview_mem.rs`, `src/native.rs`, `src/app_icons.rs`)**:
  - Native WebView2 COM `ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW)` on main and pop-out windows in Low-Memory Mode, plus `ICoreWebView2_3::TrySuspend()` / `Resume()` when hiding to / restoring from the system tray.
  - Expanded Chromium/V8 low-memory flags (`--disable-extensions`, `--disable-component-update`, `--disable-sync`, `--disable-spell-checking`, `--process-per-site`, 1 MB disk/media caches, and `--js-flags="--max-old-space-size=128 --optimize-for-size"`).
  - Automatic software `backdrop-filter` bypass and live-bar transition suppression under `html[data-low-memory="on"]` (eliminating Skia CPU blur bitmaps under `--disable-gpu`).
  - Tighter `app_icons` cache cap (`64` vs `512`), faster off-tab cache eviction (`3s` for Disk Map & UltimaDiagX), child `msedgewebview2.exe` working-set tree trimming on tray minimize, `80`-row Log Console DOM cap, `1×` canvas DPR cap, and hidden tab DOM reclamation (`tasks`, `appstore`, `gamingdevices`, `devices`, `apps`).
- [x] **Frontend Modularization & Idle Budget (`ui/index.html`, `ui/style-modules.css`, `src/pnp_bus.rs`, `--benchmark-idle`)**:
  - Split all 27 secondary tab panels out of monolithic `ui/index.html` into inert `<template>` fragments mounted on demand into `#tabViewHost` and unmounted cleanly when left (keeping live Dashboard DOM lean).
  - Split `ui/style.css` into core cockpit styles + lazy `ui/style-modules.css` (52 KB) and dynamically load 11 heavy tab/modal JS modules (~390 KB) and 8 module CSS sheets (~69 KB) on first open.
  - Added shared short-TTL PnP/WMI snapshot bus (`src/pnp_bus.rs`) deduplicating overlapping `Win32_PnPEntity` and `Win32_PnPSignedDriver` scans across System Devices and Gaming & Wireless Device Manager, with mutation invalidation and tray eviction.
  - **Idle Baseline Benchmark (`--benchmark-idle [--low-memory]`)**: Automated idle CPU %, Rust host + WebView2 process-tree working-set RAM, live DOM count, and 95th-percentile frame-time check across `windowed`, `maximized`, `micro_hud`, and suspended `tray` states.
- [x] **Modular Customizable Micro-HUD, HUD-Only FPS Counter & Tray Restart (`src/hud_win32.rs`, `src/hud_fps.rs`, `ui/hud-setup.js`, `src/app_settings.rs`)**:
  - Dedicated lazy-loaded **Micro-HUD Setup screen** with live preview, 4 one-click presets, 9 selectable & reorderable tiles (`FPS`, `CPU`, `GPU`, `VRAM`, `RAM`, `NET`, `Uptime`, `Clock`, `Top App`), 3 layouts (`Horizontal`, `Vertical`, `Compact Bar`), scaling, screen anchors + persisted drag position, opacity, refresh cadence, click-through lock, and theme-synced border accent.
  - Strictly **HUD-only, anti-cheat-safe FPS counter** (zero DLL injection; zero idle overhead when HUD/FPS is off) using Windows ETW `Microsoft-Windows-DXGI` Present events + **1% Lows** in Administrator mode with automatic zero-privilege **DWM Compositor** fallback in Standard User mode.
  - Added **Restart RustCoreWatch** and a **Micro-HUD ▸** submenu directly to the system tray context menu, plus live HUD telemetry continuity while the main window is minimized to tray.
- [x] **Optional Quick Health Preset & On-Demand Slowdown Check** *(Cockpit stays default)*:
  - Keep the full live telemetry Dashboard as the default view; offer **Quick Health** (`ui/dashboard-layout.js`, `ui/setup-wizard.js`) as an *optional* compact layout preset (CPU, GPU, RAM, Main Storage, Active Network, Needs Attention) with 1-click drill-down.
  - Expose on-demand **"Why is my PC slow?"** (`src/slowdown_check.rs`), connection, and storage checks from **Needs Attention**, module tabs (**Tasks & Ports**, **Startup**, **Thermal Lab**, **Disk Map**), and **Command Palette (`Ctrl+K`)** — combining live telemetry, `historian.rs` spikes, `tasks.rs`, `startup.rs`, and thermal throttle status with Before/After verification.
- [x] **WriteWatch — Live SSD Write & Wear Monitor (`src/write_watch.rs`, `ui/write-watch.js`)**:
  - Real-time per-process SSD write rate (`B/s`, `IOPS`, session written, consecutive active write streak, projected `GB/day` & `TB/year`), SMART drive wear/health/temperature bar, non-destructive **Idle Priority** throttle or **End Process** actions, redacted troubleshooting export, and an opt-in Win32 overlapped `ReadDirectoryChangesW` **Live Hot-File Watcher** (`AppData / ProgramData / Temp`, drive, or folder) that stays zero-cost when disarmed.
- [x] **Ordered Native Connection Check & Dropout Recorder (`src/network_test.rs`, `ui/network.js`)**:
  - Upgraded Network Manager's diagnostics into an ordered 4-stage pipeline (**Adapter → Gateway → DNS → Internet**) with RTT, jitter, packet-loss diagnostics, and plain-English fault pinpointing.
  - Opt-in short-window **Intermittent Dropout Recorder** (zero threads/wakeups when disarmed; 5–60 min recording window while armed) with 1-click redacted ISP troubleshooting export.
- [x] **Smarter Native Disk Map (`src/disk_map.rs`, `ui/disk-map.js`)**:
  - Leads with **Largest Local Offenders** and **Expected Recoverable Space** ahead of the treemap, paired with a checkable **Safe Recycle Preview** dialog (`disk_map_recycle_batch`) and inline SMART/drive-health warnings.
  - Native Win32 cloud-file attribute awareness (`FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS` / `FILE_ATTRIBUTE_OFFLINE` & Cloud Filter reparse tags) distinguishing OneDrive online-only stubs (`0 B local`) from real local disk usage.
- [x] **Plain-English Crash Brief & Right-Click Context Controls on UltimaDiagX (`src/diagnostics.rs`, `ui/diagnostics.js`)**:
  - Concise top-of-panel **"Why did my PC restart?"** verdict card (evidence strength, likely driver/subsystem, safe next steps, 1-click crash inspection, `±5m` correlation, stop code translation, and redacted brief copy).
  - Full right-click context menus across UltimaDiagX timeline rows, subsystem tiles, root-cause findings, recurring signatures, channels, crash dumps, and header/synopsis (single & atomic bulk **Mark Solved / Restore**, provider/ID filtering, code translation, and full/redacted Markdown report export) plus live subsystem matrix score updates, clickable 3-state **Live Telemetry** header pill (`Live` green / `Paused` yellow / `Off` red + right-click selector), color-coded **Live System / Live Watch ON·OFF** status buttons, hardened bounded safe exit, and single-line `1080×1920` Portrait headers.
- [x] **Full Screen Mode (`F11`), Adaptive Header & Per-Card Style Controls (`src/window_menu.rs`, `ui/dashboard.js`, `ui/dashboard-layout.js`)**:
  - Borderless `F11` Full Screen toggle (`⛶` header & pop-out buttons, Window Commands menu, Command Palette `Ctrl+K`, and modal-safe `Esc` exit).
  - `ResizeObserver`-driven progressive header density (`full → compact → abbreviated → two-tier`) eliminating 1080p maximized wrapping while preserving the centered clock ticker and clickable 3-state Live Telemetry pill.
  - Per-card font scale (`82%–128%`), typeface, spacing density, surface/border styling, and compact header bar (`cw-card-styles-v1`, synced live to pop-outs) alongside the global Interface Font Size selector.

---

## `v2.4.0` — Reliability Sprints, Game Blackbox, Game Profiles & App Unification *(Active Dev — `v2.4.0-beta.1`)*
**Goal**: Deliver RustCoreWatch's core closed-loop workflow — *capture a stutter/crash/dropout → correlate what changed → verify if one change improved it* — alongside trustworthy hardware telemetry, zero new tab bloat, and native multi-device support.
- [x] **Unified App Center (`src/installed_apps.rs`, `src/update_center.rs`, `src/app_installer.rs`)**: Consolidated App Manager, Unified Update Center, and Curated Catalog into one 4-tab `📦 App Center` with inline update badges, top-of-list sorting, `▶ Launch` & `>_` interactive terminal upgrades, WinGet exit-code guidance, false-positive/track-mismatch filtering, and version-aware `Skip v<version>`.
- [x] **Multi-Vendor Native USB HID RGB (`src/rgb_hid.rs`)**: Added pure-Rust native USB HID drivers (zero OpenRGB SDK required) for Gigabyte RGB Fusion 2.0, ASUS Aura USB (`0x0B05`), MSI Mystic Light (`0x1462`/`0x0DB0` with `save_data = 0` flash wear guard), ASRock Polychrome USB (`0x26CE`), and Razer Chroma over overlapped Win32 HID I/O.
- [x] **Input & HID Diagnostics Lab (`src/input_lab.rs`, `src/gamepad.rs`, `ui/input-lab.js`)**: Expanded Gamepad Lab into a 5-pane foreground-only `🕹️ Input & HID Lab` with virtual SVG devices (Xbox/PS/Switch gamepads, ANSI 104/TKL/65% keyboards with NKRO/sweep/chatter, Mouse SVG + 125–8000 Hz `QPC` polling/jitter + double-click + DPI ruler), native `HidP_*` generic HID/HOTAS visualizer + live hex inspector, and a 5-trial Reaction Time & OS-to-Frame latency bench.
- [x] **Game Blackbox & Game Profiles Foundations (`src/game_blackbox.rs`, `src/game_profiles.rs`)**: Landed the 90s in-RAM rolling flight recorder (`Ctrl+Shift+F9` / auto-stamp) and per-game auto-profile orchestration on `v3.0-dev`.
- [ ] **Sprint 1 — Core Trust & Verification Reliability *(Next Up)***:
  - **Game Blackbox Provenance & Accurate Session Math (`src/game_blackbox.rs`, `src/hud_fps.rs`)**: Replace rolling-window `min`/`sum` aggregation with a monotonic per-game present/frametime delta stream (eliminating double-counted hitches); display executable, capture source (`DXGI ETW` vs `DWM Fallback`), and sample coverage on every card; mark short or compositor-only A/B runs `Inconclusive`; link nearby `UltimaDiagX` clues with timestamps and evidence confidence using platform-agnostic metrics/provenance structs ready for `v3.0`.
  - **Game Profiles Exact Rollback & Receipts (`src/main.rs`, `src/game_profiles.rs`)**: Revert outgoing effects cleanly before applying incoming settings (or preserve the pre-gaming baseline across game-to-game switches), capture and restore prior **Thermal Lab** and **RGB Studio** presets, display per-setting `Applied` / `Skipped` / `Restored` receipts, and default the first profile to a **Measurement-Only Baseline**.
  - **App Center Post-Upgrade Verification (`src/update_center.rs`)**: Re-read installed versions after WinGet exits `0`/`3010` and surface explicit outcomes (`Verified`, `Restart required`, `Installer finished — version unchanged`, `Version unavailable`) while keeping unresolved items visible with source context.
- [ ] **Sprint 2 — High-Impact Upgrades Inside Existing Modules *(Zero New Top-Level Tabs)***:
  - **On-Demand "Config Doctor"** *(inside Quick Health / Needs Attention — strictly on demand)*: One-pass audit for silent misconfigurations (RAM below rated XMP/EXPO, Resizable BAR off, PCIe link downgrade, monitor reset to 60 Hz, laptop game on iGPU) modeled behind platform-agnostic finding structs (`ConfigFinding`).
  - **Anti-Cheat Pre-Flight Check** *(inside Security & Repair)*: Pre-flight readiness check for Secure Boot, TPM 2.0, HVCI/VBS, and Vulnerable Driver Blocklist.
  - **Sleep/Wake Hardware Recovery & Actionable Device States** *(inside Thermal Lab & RGB Studio)*: Listen for `WM_POWERBROADCAST` resume events, auto-reprobe buses, expose clear per-device states (`Waiting after wake`, `Read-only`, `In use by another app`, `Unsupported revision`), add 1-click **Retry Device**, and publish idle vs active `--benchmark-idle` overhead metrics.
  - **Storage Clarity, Backup Versioning & Diagnostic Summary (`src/write_watch.rs`, `src/backup_sync.rs`)**: Relabel WriteWatch clearly as **Process Write Activity** distinct from drive-level SMART wear; add explicit `Source → Destination` direction, deletion counts, and optional quarantine/versioning folder to Backup & Sync mirror previews; add a redacted **"Copy Diagnostic Summary"** troubleshooting button.
- [ ] **Snapshots & "What Changed?" Timeline** *(evolved inside existing `Snapshots & Diff` — no extra tab)*:
  - Correlate Windows Update KB history, driver installs/version changes, app installs, startup changes, `snapshots.rs` diffs, `historian.rs` resource spikes, `Game Blackbox` regressions, and `UltimaDiagX` crashes/errors on a single filterable timeline.
  - Treat timing as supporting evidence, highlight correlated events cleanly, and export a redacted timeline for troubleshooting.
- [ ] **Native Known-Folders Inspector & Fast Indexed File Finder** *(integrated with Disk Map)*:
  - Resolve actual Desktop, Documents, and Downloads paths natively (exposing OneDrive redirection and local vs. online-only status) alongside fast filename lookup powered by `disk_map.rs`'s scanner.
- [ ] **Core Lean-Down & Plugin SDK Graduation**:
  - Keep core lightweight (`< 40 MB RAM`, `< 0.5% idle CPU`) via on-demand Feature Packs and graduate **Jira Manager**, **GitHub Manager**, and **File Organizer** into official installable `.rs` plugins via the native Rust Plugin SDK.

---

## `v2.5.0` — Zero-Idle Loops, Hero Standalone Editions & On-Demand Elevation
**Goal**: Enterprise-grade efficiency, Windows Standard-User security by default, reversible OS controls, and true single-module standalone installs shipped from one smart installer.
- [ ] **Single Shared Telemetry Producer & Strict Zero-Idle Loops**:
  - One unified collector feeds Dashboard, Micro-HUD, `Game Blackbox`, Smart Alerts, Thermal Lab, and RGB Thermal Reactive with zero duplicated polls.
  - RGB, Thermal PWM, `Game Blackbox` flight recorder, Raw Input, and Gamepad threads stay completely parked (0 wakeups) unless an active game, effect, custom fan curve, bridge, or view is armed.
- [ ] **Hero Standalone Editions (Stage 1 — Zero-Telemetry Shell Mode & One Smart Installer)**:
  - Ship **5 Hero Standalone Editions** directly inside the single smart `RustCoreWatch` Inno Setup installer (one Authenticode signature, one Defender audit, one self-updater): **CoreWatch RGB Studio**, **CoreWatch Thermal Lab**, **CoreWatch Input & HID Lab**, **CoreWatch Game Blackbox** (`Blackbox + Game Profiles + Micro-HUD`), and **CoreWatch UltimaDiagX**.
  - Support `--standalone <id>` / `standaloneModule` launch manifests that boot straight into the chosen module in a clean chrome-free shell — zero top nav bar, zero Dashboard, and zero background telemetry loops (except minimal opt-in sensors when required by Thermal Lab or RGB Thermal Reactive).
  - Include per-edition Start Menu/tray branding, named hardware-bus mutexes (`Global\CoreWatch_RGB_Engine`, `Global\CoreWatch_Thermal_Engine`) for safe side-by-side coexistence, and an optional Settings action to expand into additional CoreWatch modules later.
- [ ] **Standard User Default + Signed On-Demand Elevated Helper**:
  - Run daily Dashboard at Standard User integrity (no UAC prompt on boot, full accessibility/automation compatibility).
  - Delegate only admin-required operations (PawnIO Ring-0 die temps/SMBus RAM RGB, Firewall/Defender switches, service/adapter actions, Disk Partitioner) to a signed on-demand elevated helper.
- [ ] **Native Reversible OS Preferences & Peripheral Recovery**:
  - Optional, build-aware Windows preferences panel (recommendations/offers, startup clutter, USB/power policies) implemented directly in Rust with automatic Before/After snapshot rollback and cross-PC JSON export.
  - Native **Sleep & Battery Drain Analyzer** (parse standby discharge & wake-source telemetry directly without shelling out to HTML reports) plus native Win32 **Printer Queue & Audio/BT Sink Recovery** controls.

---

## `v3.0.0` — Cross-Platform Engine & Stage 2 Workspace Modularity: Windows 11, Windows 10 & Linux
**Goal**: Break free from Windows-11-only assumptions via a clean `corewatch-platform` trait abstraction layer, delivering first-class native support on **Windows 11, Windows 10, and Linux** alongside compile-time slim standalone binaries.
- [ ] **Cross-Platform `corewatch-platform` & Stage 2 Standalone Binaries**:
  - Extract OS-specific Win32/WMI/COM code behind clean Rust traits (`PlatformTelemetry`, `PlatformSensors`, `PlatformNetwork`, `PlatformDevices`, `PlatformAudio`, `PlatformBluetooth`, `PlatformPower`, `PlatformStorage`, `PlatformPrivileges`), ensuring Sprint 1/2 features (`SessionMetrics` provenance, `ProfileReceipt`, `ConfigFinding`, power-resume hooks) map cleanly onto Linux equivalents (`/sys/class/drm`, `hwmon`, `power_supply`, `upower`, `polkit`).
  - Split domain engines into Cargo workspace crates / feature gates (`corewatch-core`, `corewatch-rgb`, `corewatch-thermal`, `corewatch-input`, `corewatch-gaming`, `corewatch-diagx`) so the Hero Standalone Editions can compile as minimal single-module binaries (`3–4 MB`) without code duplication or premature pre-`v3.0` refactoring.
  - Portable configuration schema (`v3` JSON with automatic migration from `v2.x`), cross-platform theme/layout/profile export, and **`.rs` Plugin SDK v2**.
- [ ] **First-Class Windows 10 (22H2+) Support**:
  - Runtime OS-build capability matrix cleanly adapting backdrop/window effects, WebView2 runtime bootstrapper, build-specific registry preference paths, DirectInput/XInput, audio/BT endpoints, and power/thermal sensors with zero Win11-only assumptions.
  - Dedicated Windows 10 + Windows 11 verification matrix (signed installer, portable ZIP, and MSIX).
- [ ] **Native Linux Edition (`x86_64` & `ARM64`)**:
  - **Telemetry & Thermal/Cooling**: Native `/proc` (`stat`, `meminfo`, `net/dev`, `diskstats`), `/sys/class/hwmon` (CPU/GPU/NVMe sensors & PWM fan curves), DRM/`amdgpu`/NVML GPU telemetry, and `UPower`/sysfs battery health.
  - **Diagnostics & "What Changed?" Timeline**: Native `systemd`/`journald` log reader, `dmesg`/MCE hardware error analysis, and package/kernel change correlation (`apt`, `dnf`, `pacman`, `flatpak`).
  - **Networking, Audio, Bluetooth & Gaming**: Native `NetworkManager` (D-Bus) / `netlink` adapter & Wi-Fi controls, PipeWire / PulseAudio 1-click default audio output switching, `BlueZ` D-Bus adapter & device pairing manager, Linux `evdev`/`uinput` Gamepad Lab + virtual drift/trigger correction bridge, and native `Game Blackbox` + `Game Profiles` using DRM/Vulkan frametimes, `sched_setaffinity`, `cgroup` / `nice` / `ionice`, and PipeWire routing.
  - **Packaging & Security**: Native `.deb`, `.rpm`, `AppImage`, and `Flatpak` releases; unprivileged default with on-demand `polkit` (`pkexec`) and optional `udev` rules for fan PWM, RGB HID, and system repairs.
