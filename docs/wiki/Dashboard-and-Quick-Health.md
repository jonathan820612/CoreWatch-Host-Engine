# Dashboard & Quick Health Check Guide

<!-- SCREENSHOT: dashboard-overview.png -->
*![Dashboard Overview Screenshot Placeholder](assets/dashboard-overview.png)*

---

## 1. Adaptive Command Header & Window Controls

From left to right across the top bar:
- **Brand Icon & Version Pill**: Opens the GitHub repository or triggers **Unified Update Center** / self-update checks.
- **⌘ `Ctrl+K` Command Palette**: Instant fuzzy search across all 26+ modules, settings drawers, actions, and layout presets.
- **🔓 Window Lock Mode**: Cycles `Unlocked → Position Locked → Position & Size Locked` (with **Always on Top** 📌 right beside it).
- **Navigation Strip**:
  - Top-level tabs: **Dashboard**, **Network**, **Tasks & Ports**, **UltimaDiagX**
  - Dropdown hubs: **💻 Dev & Work**, **🛡️ Ops & Guard**, **🎮 Gaming**, **⚙️ System**
- **Centered Live Clock & Live Telemetry Pill**: Click **Live telemetry** to cycle sampling cadence (`Real-time / Balanced / Low-footprint` or pause/resume).
- **Header Utilities (`⛶`, `🔔`, `⚙️`, `…`)**:
  - **Quick Layout & Window Actions** (`Full Screen F11`, `Micro-HUD`, `Streamer Mode`, `Dashboard Layout`, `Theme & Appearance Studio`, `Active System Profile`, `Refresh All`, `Restart as Admin`).

---

## 2. The 7 Core Dashboard Cards

Right-click any metric row to inspect/copy/toggle visualizations (`Bar`, `Sparkline`, `Area`, `Segmented LED`, `Minimal`), or right-click a card title bar for **Pop-Out**, **Width (`Normal` / `Wide` / `Quarter`)**, **Card Font & Style**, or **Dock**.

1. **⚡ Hardware Metrics**: CPU usage + per-package Temp + Power + throttle status, GPU load + VRAM allocation + temp/power, System RAM + Cache matrix (L1/L2/L3), Pagefile commitment, Top RAM process, and 24h Historian sparkline overlays.
2. **👤 System Identity**: Hostname/Domain, Windows build & version, uptime/last boot, Java runtime detection, Windows Telemetry & Power/Privilege status, plus pending-reboot indicator.
3. **💾 Storage**: Local drives & optical/removable volumes with used/total bars, live `% Active Time` & `Latency (ms)` (via PDH), **Disk Map** (`🗺️ Map`) shortcut, Explorer launch, and SMART health/temperature badges.
4. **🛠️ System Infrastructure**: Motherboard model & BIOS version (clickable into Devices), active Windows Power Plan selector dropdown (changes plans in-place), uptime, and Audio/Display active device selectors.
5. **📡 Network Profile**: Active adapter name, driver & link speed, IPv4 / Gateway / DNS / ARP status, optional Public IP toggle, inline Gateway Speed/Latency test, and mirrored RX/TX live throughput graph.
6. **🛡️ Windows Security**: Live Windows Defender real-time/cloud status, Firewall profile states, UAC, BitLocker, and 1-click jump into **Security & Repair**.
7. **📑 Log Console**: Dockable/grid event stream with category filters (`All`, `System`, `Sources`, `Errors`), Windows Event Log **Live System: ON/OFF** stream toggle, Clear, and Copy. Compact dropdown controls keep it clean when docked.

---

## 3. Customization: Themes, Per-Card Typography, Layout Profiles & Micro-HUD

<!-- SCREENSHOT: theme-and-layout-studio.png -->
*![Theme and Layout Studio Screenshot Placeholder](assets/theme-and-layout-studio.png)*

- **🎨 Theme & Appearance Studio** (`… → Theme & Appearance Studio`):
  - Built-in color presets, custom Accent & Surface color pickers, Custom Wallpaper upload + fade/blur/overlay opacity, Window Opacity (`50%–100%`), and Global Font Size (`Small` to `X-Large`).
- **Aa Per-Card Typography & Surface Styles**:
  - Click `Aa` in the Layout drawer or right-click any card header (`🎨 Card font & style…`) to independently set:
    - **Font Scale** (`70%`, `85%`, `100%`, `115%`, `130%`) & **Custom Font Family**
    - **Type Style** (`Default`, `Monospace`, `Condensed`, `Bold High-Contrast`, `Italic`)
    - **Density** (`Compact` / `Roomy`), **Surface** (`Accent Glow`, `Minimal`, `Solid`), and **Compact Header**
- **💾 Complete Layout Profiles**:
  - Save up to 20 complete workspace snapshots (card order, hidden/wide/quarter/docked states, hidden metrics, custom card heights, per-card styles, global font size, opacity, and Always on Top) and re-apply any workspace in 1 click.
- **🪟 Native Always-on-Top Micro-HUD**:
  - Toggle from `… → Micro-HUD`. Native Win32 layered overlay displaying live **FPS** (`PresentMon` / ETW), **CPU**, **GPU**, **RAM**, and **NET** in Horizontal, Vertical, or Compact layouts with click-through & theme-accent sync.

---

## 4. How the Quick Health Check Works (`v2.3.0`)

RustCoreWatch includes **two complementary Quick Health tools** that work together:

<!-- SCREENSHOT: quick-health-slowdown-check.png -->
*![Quick Health & Slowdown Check Screenshot Placeholder](assets/quick-health-slowdown-check.png)*

### Part A: The `🩺 Quick Health` Layout Preset & Live Strip
The **Needs Attention / Quick Health Strip** sits directly above the Dashboard cards and surfaces real-time blockers automatically whenever any issue is detected—or permanently in calm green mode when using the **Quick Health** layout preset.

#### How to enable the Quick Health Dashboard preset
1. Open **`…` → Dashboard Layout** (or click the Layout preset selector in the Setup Wizard).
2. Click **`🩺 Quick Health`**.
3. The Dashboard slims down to essential cards (**Hardware**, **Storage**, **Network** wide) and pins the **`🩺 Quick Health`** summary bar at the top:
   - Shows **`✅ Core Systems Nominal`** when everything is clear.
   - Automatically turns yellow/red and displays 1-click remediation pills whenever any live check trips:
     - **CPU Thermal / Power Throttling**: Click to jump straight to **Thermal Lab**.
     - **Reboot Pending**: Click to review/resolve servicing restart flags.
     - **No Active Network / DNS Uplink**: Click to run the **4-Stage Network Check**.
     - **Volume ≥ 92% Full (Warn) / ≥ 97% Full (Crit)**: Click to launch **Disk Map** on that exact drive.
     - **Drive SMART Alert**: Click to inspect crash/storage logs in **UltimaDiagX**.
     - **Recent Critical Crash (< 7 days)**: Click to jump straight to that Kernel-Power 41 / BSOD record in **UltimaDiagX**.

---

### Part B: On-Demand `"Why is my PC slow?"` Check & Before/After Verifier

The **`🩺 Why is my PC slow?`** button inside the Dashboard Attention Strip (or **`🐢 Slowdown Check`** in Disk Map, or via **`Ctrl+K` → `slowdown`**) runs a **strictly on-demand**, multi-domain bottleneck diagnostic with **zero idle background overhead**.

#### Step-by-step: What happens when you click it
1. **Baseline Capture (Live 220 ms Window)**:
   - Measures real per-process CPU utilization across all logical cores and current working-set RAM usage (`sysinfo`), excluding `System Idle` and kernel `System` PIDs.
   - Reads **CPU/GPU thermals**, **Throttle state**, **Windows Power Plan**, **Pagefile Commit %**, **Pending Reboot**, **Default Network Route**, and **Volume Free Space & SMART Health**.
   - Queries **Enabled Startup Apps** (including missing/broken targets) and pulls your **24-hour peaks** from `Historian`.
2. **Scoring & Findings (`0–100` Responsiveness Score)**:
   Starts at `100` and applies weighted deductions when real bottlenecks exist:
   - **Thermal / PROCHOT CPU Throttling** (`-28` thermal / `-18` power limit) or **CPU Temp ≥ 88°C** (`-14`) or **GPU Throttling** (`-12`) or **Degraded Cooling Health < 85%** (`-14`)
   - **Windows `Power Saver` Plan Active** (`-12`)
   - **High CPU Saturation** (`≥ 90%`: `-24`, `≥ 70%`: `-14`, heavy single hog ≥ 12%: `-8`)
   - **Memory / Commit Exhaustion** (`RAM ≥ 93%` or `Commit ≥ 95%`: `-25`; `RAM ≥ 85%` or `Commit ≥ 88%`: `-15`)
   - **Drive Near Full (`≥ 90%`/`≥ 96%`) or SMART Alert** (`-10` to `-20`)
   - **Startup Clutter (`≥ 12` or `≥ 20` enabled items / broken entries)** (`-4` to `-14`)
   - **No Default Route** (`-8`) / **Windows Servicing Reboot Pending** (`-5`)
   - Plus **24h Historian Spike Notice**: If your PC is calm right now but spiked `≥ 88% CPU` or `≥ 90% RAM` in the last 24h, it flags the historical spike and links to **WriteWatch**.
3. **1-Click Drill-Down & Cleanup**:
   - Every finding card has a direct action button (e.g., **Inspect Processes →** in Tasks & Ports, **Free Space in Disk Map →**, **Review Startup →**, **Switch Mode →** in Profiles, **Open Thermal Lab →**).
   - Closing heavy background processes, switching out of Power Saver, or clearing temp files keeps the Slowdown Check dialog open or ready.
4. **Before / After Re-Check Verification**:
   - Click **`↻ Re-Check & Compare`** inside the dialog.
   - CoreWatch captures a fresh snapshot and computes exact **Before → After deltas** (`CPU Load`, `RAM Used`, `Commit %`, `CPU/GPU Temp`, `Process Count`, `Enabled Startup Apps`, `Power Plan`, and `Throttle State`), highlighting every metric that **improved** in green so you can verify your fix actually helped.
   - Click **`📋 Copy Summary`** to copy a clean redacted Markdown brief (with machine-identifying details omitted).
