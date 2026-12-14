# RustCoreWatch Official Wiki

Welcome to the official **RustCoreWatch** documentation & modding wiki (`v2.4.0-beta.2`).  
This wiki mirrors the **exact navigation bar and module layout inside RustCoreWatch** so every button and dropdown menu item has its own dedicated guide.

> [!NOTE]
> **Screenshots:** Each page includes a `<!-- SCREENSHOT: ... -->` placeholder ready for you to add screenshots to `docs/wiki/assets/`.

---

## Navigation Directory (Matches App Top Bar)

### Header & Core Controls
- **[Header, Quick Controls & Workspace](Header-and-Workspace.md)** — `⌘ Ctrl+K`, `🔓 Lock`, `📌 Pin`, Clock, `Live telemetry`, `🔔 Bell`, Mode Pill, `🖥️ HUD`, `🎥 Streamer`, `↻ Refresh`, `⚙️ Settings`, `⋯ Menu`, `⛶ F11 Full Screen`, Layout Profiles & Theme Studio

### Top-Bar Tabs
- **[📟 Dashboard](Dashboard.md)** — Hardware Metrics, System Identity, Storage, System Infrastructure, Network Profile, Windows Security, & Log Console
- **[🩺 Quick Health Check](Quick-Health-Check.md)** — `Quick Health` Dashboard Preset, Needs Attention Strip & On-Demand `"Why is my PC slow?"` Before/After Verifier
- **[📡 Network](Network.md)** — Adapters, Ordered 4-Stage Connection Check, Intermittent Dropout Recorder, Ping, Traceroute, Port Tester, Wi-Fi & Routing
- **[🧭 Tasks & Ports](Tasks-and-Ports.md)** — Processes, Windows Services Health Inspector, & Open TCP/UDP Ports
- **[🩺 UltimaDiagX](UltimaDiagX.md)** — 10-Channel Event Scanner, Crash Brief, 8-Subsystem Matrix, Error Code Translator & 72h Solved Auto-Purge

---

### 💻 Dev & Work *(Dropdown)*
1. **[🐙 GitHub Manager](GitHub-Manager.md)**
2. **[📋 Jira Manager](Jira-Manager.md)**
3. **[🐧 WSL Manager](WSL-Manager.md)**
4. **[🐳 Docker & Dev Services](Docker-and-Dev-Services.md)**
5. **[🔐 SSH & Certificates](SSH-and-Certificates.md)**
6. **[🌐 Multi-PC / Homelab](Multi-PC-Homelab.md)**

---

### 🛡️ Ops & Guard *(Dropdown)*
1. **[🔔 Smart Alerts & Watchdog](Smart-Alerts.md)**
2. **[📸 System Snapshots & Diff](System-Snapshots-and-Diff.md)**
3. **[💾 Backup & Folder Sync](Backup-and-Folder-Sync.md)**
4. **[🔋 Battery & Peripherals](Battery-and-Peripherals.md)**
5. **[📱 Phone Link (Android Hub)](Phone-Link.md)** *(Screen Mirror via scrcpy, Wireless ADB, Battery, Screenshots & File Send)*
6. **[🛡️ Security & Repair](Security-and-Repair.md)**

---

### 🎮 Gaming *(Dropdown)*
1. **[🎲 Steam Profile & Library](Steam-Profile-and-Library.md)** *(Metrics, Owned vs. Installed, 1-Click Install & Game Roulette)*
2. **[🕹️ Input & HID Lab](Gamepad-and-Controller-Lab.md)** *(PS1–PS5, Xbox, Switch, ANSI Keyboard, Mouse, Generic HID & Latency Bench)*
3. **[📡 Bluetooth Devices](Gaming-and-Wireless-Devices.md)** *(Connect/Disconnect, Scan Nearby to Pair, Radio Adapters & Audio Switch)*
4. **[🌈 RGB Lighting Studio](RGB-Lighting-Studio.md)**
5. **[🛡️ Anti-Cheat Safety & Guardrails](Anti-Cheat-Safety.md)** *(Zero-Injection Architecture, Vanguard/EAC Safe Mode & PawnIO Guidance)*

---

### 🧰 System *(Dropdown)*
1. **[⚡ System Profiles & Modes](System-Profiles-and-Modes.md)** *(includes Automation Scenes)*
2. **[🚀 Startup Apps](Startup-Apps.md)**
3. **[📂 Sharing Center](Sharing-Center.md)**
4. **[📦 App Center](App-Center.md)** *(Installed Apps, Updates, Package Managers & Curated Catalog)*
5. **[🗺️ Disk Map](Disk-Map.md)** *(includes Disk Partitioner)*
6. **[✍️ WriteWatch](WriteWatch.md)**
7. **[🧩 Devices & Drivers](Devices-and-Drivers.md)**
8. **[🗂️ File Organizer](File-Organizer.md)**
9. **[🌡️ Thermal & Cooling Lab](Thermal-and-Cooling-Lab.md)**
10. **[🧩 Plugins & Extension SDK](Plugins-and-Extension-SDK.md)**

---

### Developer, Builds & Release Notes
- **[🔨 Building, Signing & Verification](Building-and-Verification.md)** — Prerequisites, `Build-Beta.ps1`, SHA-256 verification, CLI flags & Low-Memory Mode
- **[📋 Release Notes](Release-Notes.md)** — Full changelog for `v2.4.0-beta.2`, `v2.4.0-beta.1`, `v2.3.0-beta.9`, and `v2.2`
- **[🛠️ Modding, Customization & Plugin SDK Guide](Modding-and-Plugin-SDK.md)** — Full `plugin.json` schema, `stdin`/`stdout` JSON protocol, PowerShell / Python / Node / Auto-compiled `.rs` / Cargo `.exe` tutorials, Theme & Layout Profiles

---

## Native Telemetry Architecture Overview

| Data Source | Native Backend | Privilege Required |
| --- | --- | --- |
| **CPU, RAM, GPU, Net (Fast Loop)** | Win32 PDH, `GlobalMemoryStatusEx`, `GetSystemTimes`, `nvml.dll`, `GetIfTable2` | Standard User |
| **CPU Die Temps & Package Power** | PawnIO Kernel Driver (`AMDFamily17.bin` SMN / `IntelMSR.bin` MSR + RAPL) | Admin + PawnIO |
| **Motherboard Fans, PWM & Temps** | PawnIO `LpcIO.bin` (ITE / Nuvoton SuperIO) + USB AIO HID + HWiNFO SM2 / LHM WMI | Admin + PawnIO |
| **Storage SMART & SSD Temps** | Win32 `IOCTL_STORAGE_QUERY_PROPERTY` (14/15/NVMe 0x02), `IOCTL_ATA_PASS_THROUGH`, `MSFT_StorageReliabilityCounter` | Mixed (full SMART/NVMe/ATA requires Admin) |
| **Windows Event Logs & BSODs** | `wevtapi.dll` + `%SystemRoot%\Minidump` / `MEMORY.DMP` parser | Standard User |
| **Live Per-App SSD Writes** | `GetProcessIoCounters` delta sampler + optional `ReadDirectoryChangesW` watcher | Standard User |
| **Credentials & API Tokens** | Windows DPAPI (`CryptProtectData`) | Standard User |
