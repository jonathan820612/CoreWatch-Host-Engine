# RustCoreWatch Roadmap (`v2.1` → `v3.0`)

RustCoreWatch evolves from a Windows-first native Rust workstation into a **quiet, modular, instrument-grade cross-platform engine** spanning **Windows 11, Windows 10, and Linux** in `v3.0`.

### Core Product Guardrails (Non-Negotiable DNA)
- **Live telemetry cockpit first — never a consumer wizard**: Always open directly into live telemetry and actionable engineering controls. Guided health checks stay strictly **on demand** (via an optional compact **Quick Health** preset, clickable **Needs Attention** items, tabs, and **Command Palette `Ctrl+K`**) — never a splash-screen help-desk wizard.
- **Quiet by default — zero chirping or nagging**: Never push unsolicited toasts, update nags, or "clean your PC!" popups. Findings surface passively in **Needs Attention** when you open the app; Smart Alerts remain strictly opt-in.
- **Native Rust controls over OS shell-outs**: Build our own fast, reversible Win32 / Linux native engines rather than bouncing users into OS Settings, Get Help, or third-party cleaners.

Development for `v2.3+` through `v3.0` lives on the **`v3.0-dev`** branch; `v3.0` introduces the cross-platform `corewatch-platform` abstraction layer.

---

## `v2.1.0` — Gaming Suite, Smooth Animations & Fullscreen Polish *(Shipped)*
- [x] New `🎮 Gaming ▾` category: Gamepad & Controller Diagnostics Lab, Gaming & Wireless Device Manager (controllers, earbuds/headsets with 1-click default audio output switch, paired phones), and RGB Lighting Studio.
- [x] Deadline-compensated ~25–30 FPS RGB animations, perceptual gamma curves, lock-free atomic telemetry, and USB HID packet deduplication.
- [x] Compact **Needs Attention** strip, mirrored RX/TX Area Graphs with `non-scaling-stroke`, zero-idle-FPS centered Clock Ticker, externalized `pawnio/` (0 Windows Defender threats), and Microsoft Store MSIX packager.

---

## `v2.2.0` — Controller Software Repair, Native Bluetooth Manager & UI Polish *(Current Release)*
- [x] **Pure-Rust Optional ViGEmBus 250 Hz Virtual Xbox 360 Bridge (`src/vigem.rs`)**: System-wide software compensation for weak triggers (e.g., rescaling a 58% max Right Trigger cleanly to 100% / 255), resting stick drift recentering + scaled radial deadzone + anti-deadzone, and switch-chatter button debouncing — with zero-cost automatic unplug on app exit or module disable.
- [x] **Native Windows DirectInput Calibration & Controller Utilities (`src/gamepad.rs`)**: 1-click **Auto-Fill from Measured Drift & Peaks**, live **Raw → Corrected** preview matching the Rust engine 1:1, native DirectInput `REG_BINARY` calibration writer/reset per `VID/PID`, USB Selective Suspend power-saving fix (`powercfg.exe`), and Steam/Xbox Accessories launchers.
- [x] **Native Bluetooth Adapter & Unpair Manager**: Enumerate onboard & USB Bluetooth radios with **Enable / Disable / Restart / Remove** (`pnputil.exe`), **Scan Hardware Changes**, 1-click **Add Bluetooth Device** (`DevicePairingWizard.exe`), formatted Bluetooth MAC display, and 1-click native Win32 **Unpair BT** (`bthprops.cpl`).
- [x] **Floating Window Header Polish**: Row-aware header clock centering (`sameHeaderRow` + balanced flex padding) keeping the clock ticker dead-center at 50% across fullscreen, restored floating, and narrow window modes with zero row-wrap oscillation.

---

## `v2.3.0` — UI Craft, Defender-Clean Security, Lazy Views & Native Deep Checks *(Active Dev — `v2.3.0-beta.9`)*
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

## `v2.4.0` — Game Blackbox, Per-Game Profiles, "What Changed?" Timeline & Feature Packs
**Goal**: Deliver RustCoreWatch's signature power-user and PC-gamer differentiators — session-scoped game incident forensics, proof-driven per-game performance profiles, and unified system change correlation — alongside true runtime modularity.
- [ ] **Flagship Gaming Module — `Game Blackbox` (Flight-Recorder Incident Timeline & A/B Fix Verifier)**:
  - Built for Windows PC gamers who feel a stutter, frametime hitch, crash, or network lag spike and want to know *what actually happened* and *what to try next*.
  - **One-Button / Hotkey Capture (`Ctrl+Shift+F9` or Micro-HUD Pin + Auto-Stamp on Crash/TDR/Severe Hitch)**: Maintains a fixed-size in-RAM rolling flight recorder (~2–4 MB, 60–90 s window, zero disk writes until stamped; zero wakeups when no game is running) so hitting one button freezes `T−60s → T+10s` around the felt glitch.
  - **Unified Game-Session Timeline & Suspect Ranking**: Aligns DXGI ETW Present frametimes & 1% Lows (`hud_fps`), CPU/GPU clocks, VRAM/RAM pressure, thermal/power throttling, background process/disk bursts (Windows Update, Defender, overlays, browsers), network ping/jitter/loss spikes, and GPU TDR/crash events into one timeline with plain-English culprit ranking and actionable next steps.
  - **Before/After "Did My Fix Help?" Verification**: Tag a change (FPS cap, driver update, HAGS/MPO toggle, closing a background app, Per-Game Profile tweak) and compare the next session's **Avg FPS, 1% / 0.1% Lows, stutter count (>2× median frametime), frametime variance, peak temps, and network jitter** directly against the baseline.
  - **Standalone Lightweight Design**: Engineered to run cleanly with *only* Core Telemetry installed — zero hard dependency on heavy modules, while softly enriching timelines with **UltimaDiagX**, **Thermal Lab**, **Network Manager**, and **"What Changed?"** whenever those modules are present.
- [ ] **Per-Game Performance & Telemetry Profiles (`Game Profiles` — Auto-Triggered per Executable)**:
  - Distinct from whole-PC **System Profiles** and fundamentally different from single-vendor GPU driver apps (e.g., NVIDIA App / Adrenalin): **vendor-agnostic, zero-hook, anti-cheat-safe, OS + hardware deep, 100% auto-reverted on game exit or crash**.
  - **CPU Topology & Hybrid Core Routing (`3D V-Cache` / `P-Core` / `E-Core` Aware)**: Automatically pin a game to its optimal CCD (e.g., V-Cache CCD0 on dual-CCD Ryzen X3D) or Intel P-Cores while nudging background noise (Discord, browsers, launchers, OBS) onto secondary cores / Windows 11 **EcoQoS** (`SetProcessInformation`) without destructively killing apps.
  - **Reversible Execution, Display, Audio & Cooling Orchestration**: Per-game process/I/O priority, power plan + processor boost policy, USB selective-suspend override, display refresh rate / HDR / Night Light pause, default audio output switch (e.g., headset for shooters, speakers for RPGs), Thermal Lab fan curve, RGB reactive/stealth preset, ViGEmBus controller deadzone/trigger preset (per `VID/PID`), and a **per-game Micro-HUD layout** (e.g., minimal `FPS + Ping` bar for competitive multiplayer vs. `FPS + Temps + VRAM` for single-player).
  - **Closed-Loop "Proof Mode" (Original Differentiator)**: Pairs directly with `Game Blackbox` to record baseline vs. profile-tuned 1% Lows, stutter count, and peak thermals per game — proving whether a profile actually helped and offering **1-click rollback** for any setting that regressed.
- [ ] **Flagship System Feature — Native "What Changed?" Correlation Timeline**:
  - Correlate Windows Update KB history, driver installs/version changes, app installs, startup changes, `snapshots.rs` diffs, `historian.rs` resource spikes, `Game Blackbox` session regressions, and `UltimaDiagX` crashes/errors on a single filterable timeline.
  - Treat timing as supporting evidence, highlight correlated events cleanly, and export a redacted timeline for troubleshooting.
- [ ] **Native Known-Folders Inspector & Fast Indexed File Finder**:
  - Resolve actual Desktop, Documents, and Downloads paths natively (exposing OneDrive redirection and local vs. online-only status).
  - Built-in fast filename lookup powered by `disk_map.rs`'s native scanner/index (zero external dependencies).
- [ ] **Always-Lean Core Engine (`< 40 MB RAM`, `< 0.5% idle CPU`) + On-Demand Feature Packs**:
  - **Core**: Dashboard, Tasks & Ports, Network Manager, UltimaDiagX, Micro-HUD, Smart Alerts.
  - **Hardware & Cooling Pack**: Thermal Lab, RGB Studio, Battery & Wireless.
  - **Gaming Pack**: `Game Blackbox`, `Game Profiles` (per-game auto-engine), Gamepad Lab (with per-`VID/PID` ViGEmBus auto-arm), Gaming & Wireless Devices, Profiles & Scenes.
  - **SysAdmin & Storage Pack**: Disk Map, Disk Partitioner, Update Center, Snapshots & Timeline, Backup Sync, Security & Repair.
  - **Dev & Homelab Pack**: WSL, Docker, SSH & Certs, Homelab.
  - Graduate **Jira Manager**, **GitHub Manager**, and **File Organizer** into official installable `.rs` plugins via the native Rust Plugin SDK.

---

## `v2.5.0` — Zero-Idle Hardware Loops, On-Demand Elevation & Native OS Controls
**Goal**: Enterprise-grade efficiency, Windows Standard-User security by default, and self-contained reversible system controls.
- [ ] **Single Shared Telemetry Producer & Strict Zero-Idle Loops**:
  - One unified collector feeds Dashboard, Micro-HUD, `Game Blackbox`, Smart Alerts, Thermal Lab, and RGB Thermal Reactive with zero duplicated polls.
  - RGB, Thermal PWM, `Game Blackbox` flight recorder, and Gamepad threads stay completely parked (0 wakeups) unless an active game, effect, custom fan curve, bridge, or view is armed.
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
  - **Networking, Audio, Bluetooth & Gaming**: Native `NetworkManager` (D-Bus) / `netlink` adapter & Wi-Fi controls, PipeWire / PulseAudio 1-click default audio output switching, `BlueZ` D-Bus adapter & device pairing manager, Linux `evdev`/`uinput` Gamepad Lab + virtual drift/trigger correction bridge, and native `Game Blackbox` + `Game Profiles` using DRM/Vulkan frametimes, `sched_setaffinity`, `cgroup` / `nice` / `ionice`, and PipeWire routing.
  - **Packaging & Security**: Native `.deb`, `.rpm`, `AppImage`, and `Flatpak` releases; unprivileged default with on-demand `polkit` (`pkexec`) and optional `udev` rules for fan PWM, RGB HID, and system repairs.
